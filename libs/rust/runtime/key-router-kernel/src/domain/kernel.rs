//! key-router-kernel domain, kernel subdomain (ADR 0018/0019/0023/0024): the op
//! URIs the middleware answers to, the hashable lookup key, the
//! resolved-directive model, and the composite [`KeyRouterKernel`] port (what it
//! means to BE a key-router-kernel). A routed code cell carries a lookup
//! directive:
//!
//! ```toml
//! # fenced as: ```toml dynrt://key-router-kernel/lookup
//! type = "jsonpath"        # optional lookup processor; default "hashmap"
//! key = "$.refs.add"       # ANY hashable reflect value (string, number, bool, …)
//! ```
//!
//! The `key` is resolved against the shared [`crate::domain::processor::LookupRegistry`]
//! using the named [`crate::domain::processor::LookupProcessor`]; the matched
//! entry's [`ResolvedDirective`] is injected into the cell as a new un-stamped
//! fence, and the cell goes back to the `dynrt` router.

use async_trait::async_trait;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use dyn_rt_comrak_markdown::domain::MarkdownParser;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, exec, msg};
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_md_uri_router_kernel::KERNEL_SPEC_NAME;
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_uri::domain::UriReference;

use crate::domain::lookup::{find_lookup_directive, inject_directive, is_lookup, resolve_lookup};
use crate::domain::processor::LookupRegistry;
use crate::error::KeyRouterError;

/// The authority all of this kernel's op URIs live under.
pub const KERNEL_AUTHORITY: &str = "key-router-kernel";

/// The lookup op: `dynrt://key-router-kernel/lookup`.
pub const LOOKUP_URI: &str = "dynrt://key-router-kernel/lookup";

/// The default lookup processor type: exact hashmap full-comparison lookup.
pub const HASHMAP_PROCESSOR: &str = "hashmap";

/// The jsonpath lookup processor type: canonicalized path patterns with
/// lineage/score matching.
pub const JSONPATH_PROCESSOR: &str = "jsonpath";

/// The type (typeid) lookup processor type: keys are canonical type keys (see
/// [`type_key_of`]); exact match. Lets rules key on the TYPE of the value at a
/// path instead of the path itself.
pub const TYPE_PROCESSOR: &str = "type";

/// The canonical type key of a reflect value: the exact type name for scalars,
/// structs, enums and indirections (e.g. `"i64"`, `"string"`, a struct's
/// type name), and the kind name `"map"` / `"sequence"` for dynamic
/// containers (so rules can target "any map" / "any sequence").
pub fn type_key_of(value: &dyn Reflect) -> String {
    match value.reflect_ref().kind() {
        dyn_rt_reflect::ReflectKind::Map => "map".to_string(),
        dyn_rt_reflect::ReflectKind::Sequence => "sequence".to_string(),
        _ => value.reflect_type_name().to_string(),
    }
}

/// Object-safe key trait: a reflect value that is also natively `Hash + Eq`.
/// `Hash`/`PartialEq` are not dyn-compatible, so the trait carries object-safe
/// `key_hash`/`key_eq` shims (forwarding to the value's own impls) plus
/// `key_clone`.
pub trait ReflectKey: Reflect {
    fn key_hash(&self, state: &mut dyn Hasher);
    fn key_eq(&self, other: &dyn ReflectKey) -> bool;
    fn key_clone(&self) -> Box<dyn ReflectKey>;
}

/// Forwards a `&mut dyn Hasher` as a `Hasher` so a concrete `Hash` impl can be
/// driven through the trait object (identical hash to native `Hash::hash`).
struct HasherShim<'a>(&'a mut dyn Hasher);

impl Hasher for HasherShim<'_> {
    fn finish(&self) -> u64 {
        self.0.finish()
    }

    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes)
    }
}

impl<T: Reflect + Hash + Eq + 'static> ReflectKey for T {
    fn key_hash(&self, state: &mut dyn Hasher) {
        Hash::hash(self, &mut HasherShim(state));
    }

    fn key_eq(&self, other: &dyn ReflectKey) -> bool {
        other
            .reflect_as_any()
            .downcast_ref::<T>()
            .is_some_and(|other| self == other)
    }

    fn key_clone(&self) -> Box<dyn ReflectKey> {
        let cloned = self.reflect_clone();
        let concrete = *cloned.reflect_into_any().downcast::<T>().expect("same T");
        Box::new(concrete)
    }
}

/// A hashable lookup key: any reflect value that is also `Hash + Eq` (numbers,
/// booleans, strings, …) — compared and hashed by the VALUE's own native
/// `Hash`/`Eq`, i.e. real hashmap rules (`42 != "42"`, since `i64 != String`).
pub struct LookupKey(pub Box<dyn ReflectKey>);

impl Clone for LookupKey {
    fn clone(&self) -> Self {
        LookupKey(self.0.key_clone())
    }
}

impl std::fmt::Debug for LookupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LookupKey({})", self.stable_string())
    }
}

impl LookupKey {
    pub fn new(value: impl ReflectKey + 'static) -> Self {
        LookupKey(Box::new(value))
    }

    /// Wraps a parsed (wire) value as a key, normalized to a native scalar.
    /// Only Eq+Hash scalars qualify (bool / i64 / string); floats are rejected
    /// (f64 is not Eq/Hash, so it cannot follow hashmap rules), and so are
    /// sequences/maps/structs. Scalar extraction is variant-exact for the wire
    /// enums (toml::Value & co.), so the order below discriminates correctly;
    /// native i64 also reports f64/string, which is why i64 is checked first.
    pub fn from_reflect(value: Box<dyn Reflect>) -> Result<Self, KeyRouterError> {
        let type_name = value.reflect_type_name();
        if let Some(b) = value.reflect_scalar_bool() {
            return Ok(LookupKey::new(b));
        }
        if let Some(i) = value.reflect_scalar_i64() {
            return Ok(LookupKey::new(i));
        }
        if value.reflect_scalar_f64().is_some() {
            return Err(KeyRouterError::Registry {
                message: format!(
                    "lookup key type '{type_name}' is a float; floats are not Eq/Hash and cannot be hashmap keys"
                ),
            });
        }
        if let Some(s) = value.reflect_scalar_string() {
            return Ok(LookupKey::new(s));
        }
        Err(KeyRouterError::Registry {
            message: format!(
                "lookup key type '{type_name}' is not hashable (only Eq+Hash scalar keys: bool/i64/string)"
            ),
        })
    }

    /// A display form of the key (its stable string rendering) for errors.
    pub fn stable_string(&self) -> String {
        self.0.reflect_stable_string()
    }
}

impl Hash for LookupKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.key_hash(state);
    }
}

impl PartialEq for LookupKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.key_eq(&*other.0)
    }
}

impl Eq for LookupKey {}

/// The directive a registered key points at: injected into the cell (as a new
/// un-stamped fence) when a lookup matches the key. Stored as parts (not a
/// fence string) so injection builds a clean AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDirective {
    /// The code-block format token (body content type), e.g. `toml`.
    pub format: String,
    /// The absolute-URI tag of the resolved directive, e.g.
    /// `dynrt://fn-kernel/invoke`.
    pub uri: String,
    /// The fenced body (may be empty for a pure-URI directive).
    pub body: String,
}

impl ResolvedDirective {
    pub fn new(format: &str, uri: &str, body: &str) -> Self {
        ResolvedDirective {
            format: format.to_string(),
            uri: uri.to_string(),
            body: body.to_string(),
        }
    }

    /// The fence info string: `<format> <uri>`.
    pub fn info(&self) -> String {
        format!("{} {}", self.format, self.uri)
    }

    /// Builds the [`Directive`] this resolved entry injects as (pure-URI when
    /// the body is empty).
    pub fn to_directive(&self) -> Result<Directive, KeyRouterError> {
        let uri = match dyn_rt_uri::application::parse(&self.uri) {
            Ok(UriReference::Absolute(uri)) => uri,
            _ => {
                return Err(KeyRouterError::Payload {
                    message: format!("resolved directive uri is not absolute: {}", self.uri),
                });
            }
        };
        let body = if self.body.trim().is_empty() {
            None
        } else {
            Some(self.body.clone())
        };
        Ok(Directive {
            uri,
            format: self.format.clone(),
            body,
        })
    }

    /// Renders this resolved entry as a fenced block (spaced form).
    pub fn to_fence(&self) -> Result<String, KeyRouterError> {
        Ok(self.to_directive()?.to_fence())
    }
}

/// PORT (composite, ADR 0024): what it means to BE a key-router-kernel — a
/// MIDDLEWARE [`KernelBackend`] (ADR 0022: it resolves + injects + re-routes,
/// it never executes) bundling the [`LookupRegistry`] role port and the
/// [`KernelRouter`] back-channel, with the whole resolve flow as the default
/// `resolve_cell` method. The default adapter is
/// [`crate::adapters::kernel::DefaultKeyRouterKernel`].
#[async_trait(?Send)]
pub trait KeyRouterKernel: KernelBackend {
    /// The shared lookup registry.
    fn registry(&self) -> &Arc<dyn LookupRegistry>;

    /// The shared router slot (wired by the provisioner via `wire_router`):
    /// resolved cells are sent back to the `dynrt` router through it.
    fn router_slot(&self) -> &Arc<Mutex<Option<Arc<dyn KernelRouter>>>>;

    /// The markdown parser used to re-render the cell after injection.
    fn parser(&self) -> &dyn MarkdownParser;

    /// The resolve flow (default method): find the lookup directive, resolve its
    /// `key` via the registry + named processor, inject the resolved
    /// directive as a new un-stamped fence, re-render, and route the whole
    /// message back to `dynrt`. Resolution failures come back as an in-band
    /// `error` broadcast + `status: "error"` reply (like a leaf would produce).
    async fn resolve_cell(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let content = request
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| ServerError::InvalidRequest {
                message: "execute_request content is not a map".to_string(),
            })?;
        let exec = parse_execute_request(content)?;

        let result: Result<KernelReply, KeyRouterError> = (async {
            let set = extract(&exec.code)?;
            let lookup =
                find_lookup_directive(&set).ok_or_else(|| KeyRouterError::LookupParse {
                    message: "no dynrt://key-router-kernel/lookup directive in cell".to_string(),
                })?;
            if !is_lookup(lookup) {
                return Err(KeyRouterError::LookupParse {
                    message: format!(
                        "unknown op path {} under dynrt://{}/",
                        lookup.uri.path.to_uri_string(),
                        KERNEL_AUTHORITY
                    ),
                });
            }
            let resolved = resolve_lookup(lookup, self.registry().as_ref())?;

            // inject the resolved directive after the lookup fence and re-render
            let arena = dyn_rt_comrak_markdown::domain::Arena::new();
            let root =
                dyn_rt_comrak_markdown::application::parse(self.parser(), &arena, &exec.code)
                    .map_err(|err| KeyRouterError::Markdown {
                        message: err.to_string(),
                    })?;
            inject_directive(&arena, root, lookup, &resolved)?;
            let new_code = dyn_rt_comrak_markdown::application::render(self.parser(), &arena, root)
                .map_err(|err| KeyRouterError::Markdown {
                    message: err.to_string(),
                })?;

            // forward the original message with the new code back to the router
            let mut forwarded = request.clone();
            if let Some(map) = forwarded
                .envelope
                .content
                .reflect_as_any()
                .downcast_ref::<EntityMap>()
            {
                let mut new_content = map.clone();
                new_content.insert(exec::CODE, box_reflect(new_code));
                forwarded.envelope.content = box_reflect(new_content);
            }
            let router = self
                .router_slot()
                .lock()
                .expect("router lock")
                .clone()
                .ok_or(KeyRouterError::NoRouter)?;
            router
                .route(KERNEL_SPEC_NAME, forwarded, ctx)
                .await
                .map_err(|err| KeyRouterError::Adapter(err.to_string().into()))
        })
        .await;

        match result {
            Ok(reply) => Ok(reply),
            Err(err) => {
                // in-band error outcome, like a leaf would produce
                let mut broadcasts = Vec::new();
                if !exec.silent {
                    broadcasts.push(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::ERROR,
                            box_reflect(entity_map! {
                                "ename" => "KeyRouterError".to_string(),
                                "evalue" => err.to_string(),
                                "traceback" => Vec::<String>::new(),
                            }),
                        ),
                        channel: Channel::Iopub,
                    });
                }
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::EXECUTE_REPLY,
                            box_reflect(entity_map! {
                                "status" => "error".to_string(),
                                "user_expressions" => EntityMap::new(),
                            }),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts,
                })
            }
        }
    }
}
