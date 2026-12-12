//! Typed construction + deconstruction of fn-kernel directives (ADR 0002/0003:
//! serde + serde_json are imported ONLY here, behind the `toml` / `yaml` / `json`
//! features, on top of `dyn-rt-md-directive`'s `directive_serde` adapter). Build
//! code cells from typed structs — no string concatenation — and read them
//! back typed:
//!
//! - [`InvokePayload`] — the body of `dynrt://fn-kernel/invoke`; `to_directive` /
//!   `to_fence` / `to_cell` build, `from_directive` / `from_cell` read back.
//! - [`CtxOp`] + [`CtxPayload`] — the `dynrt://fn-kernel/ctx/<op>` bodies.
//! - [`FnCell`] — compose several directives into one code-cell markdown
//!   (the inverse is `Directives::from_code`).
//!
//! ```toml
//! fn_name = "add"
//! [arguments.a]
//! type = "value"
//! value = 20
//! ```
//!
//! is `InvokePayload { fn_name: "add", arguments: { a: Value(20) } }` — the
//! `type` tag is the serde tag of [`ArgumentPayload`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use dyn_rt_md_directive::adapters::directive_serde::{DirectiveCell, DirectiveExt, fence_of};
use dyn_rt_md_directive::application::{Directives, extract};
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_uri::application::parse as parse_uri;
use dyn_rt_uri::domain::{Uri, UriReference};

use crate::domain::invoke::op_path;
use crate::domain::kernel::{CTX_OPS, CTX_URI_PREFIX, INVOKE_URI, InvokeSpec};
use crate::error::FnKernelError;

/// An arbitrary payload value (native scalars / sequences / maps) — the JSON
/// shape, uniform across the toml/json/yaml body formats.
pub type PayloadValue = serde_json::Value;

/// Parses an absolute-URI constant.
fn abs_uri(text: &str) -> Uri {
    match parse_uri(text) {
        Ok(UriReference::Absolute(uri)) => uri,
        _ => panic!("{text} must be an absolute URI"),
    }
}

/// The invoke op's parsed URI (`dynrt://fn-kernel/invoke`).
pub fn invoke_uri() -> Uri {
    abs_uri(INVOKE_URI)
}

/// The ctx op prefix's parsed form is per-op: `ctx_uri(CtxOp::Set)` =
/// `dynrt://fn-kernel/ctx/set`.
pub fn ctx_uri(op: CtxOp) -> Uri {
    abs_uri(&format!("{CTX_URI_PREFIX}{}", op.as_str()))
}

/// The typed body of a `dynrt://fn-kernel/invoke` directive.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct InvokePayload {
    /// The registered function to call.
    pub fn_name: String,
    /// The arguments table (arg name -> typed argument), sorted by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub arguments: BTreeMap<String, ArgumentPayload>,
}

/// One argument of an invoke: a literal `value`, or an `invocation` of another
/// registered fn (with optional nested `arguments`). The `type` field of the
/// snippet body is this enum's serde tag.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ArgumentPayload {
    /// `type = "value"` — a literal carried in the snippet.
    Value {
        /// The literal (any JSON-shaped value).
        value: PayloadValue,
    },
    /// `type = "invocation"` — the native value is produced by calling another
    /// registered fn with the nested `arguments`.
    Invocation {
        /// The registered fn to call for this argument's value.
        fn_name: String,
        /// Nested arguments for that call.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        arguments: BTreeMap<String, ArgumentPayload>,
    },
}

/// The typed body of a `dynrt://fn-kernel/ctx/<op>` directive. `key`/`value` are
/// optional at the shape level; which ops require them is the kernel's rule
/// (`keys`/`reset` take no body at all).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CtxPayload {
    /// The ctx key (`get`/`set`/`delete`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The value (`set` only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<PayloadValue>,
}

/// The five ctx ops, typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CtxOp {
    /// `ctx/get` — read a key.
    Get,
    /// `ctx/set` — write a key.
    Set,
    /// `ctx/delete` — remove a key.
    Delete,
    /// `ctx/keys` — list keys (no body).
    Keys,
    /// `ctx/reset` — clear the whole context (no body).
    Reset,
}

impl CtxOp {
    /// The op name (`get`/`set`/…), matching [`CTX_OPS`].
    pub fn as_str(&self) -> &'static str {
        match self {
            CtxOp::Get => "get",
            CtxOp::Set => "set",
            CtxOp::Delete => "delete",
            CtxOp::Keys => "keys",
            CtxOp::Reset => "reset",
        }
    }

    /// Parses an op name; `None` when not one of [`CTX_OPS`]. (Named
    /// `from_op_name`, not `from_str`, to avoid confusion with
    /// `std::str::FromStr`.)
    pub fn from_op_name(op: &str) -> Option<CtxOp> {
        CTX_OPS
            .iter()
            .find(|name| **name == op)
            .map(|name| match *name {
                "get" => CtxOp::Get,
                "set" => CtxOp::Set,
                "delete" => CtxOp::Delete,
                "keys" => CtxOp::Keys,
                _ => CtxOp::Reset,
            })
    }

    /// The op's URI (`dynrt://fn-kernel/ctx/<op>`).
    pub fn uri(&self) -> Uri {
        ctx_uri(*self)
    }

    /// Builds the ctx directive: `payload = Some(..)` gives a bodied directive,
    /// `None` a pure-URI one (for `keys`/`reset`).
    pub fn to_directive(
        &self,
        payload: Option<&CtxPayload>,
        format: &str,
    ) -> Result<Directive, FnKernelError> {
        let uri = self.uri();
        match payload {
            Some(payload) => Directive::from_typed(uri, format, payload),
            None => Ok(Directive::pure(uri, format)),
        }
        .map_err(|err| FnKernelError::Payload {
            message: err.to_string(),
        })
    }

    /// Deconstructs a directive into (op, optional typed payload). `None` op when
    /// the directive is not a ctx directive of this kernel.
    pub fn from_directive(
        directive: &Directive,
    ) -> Result<(CtxOp, Option<CtxPayload>), FnKernelError> {
        let path = op_path(directive).ok_or_else(|| FnKernelError::Payload {
            message: format!(
                "not a fn-kernel directive: {}",
                directive.uri.to_uri_string()
            ),
        })?;
        let op = path
            .strip_prefix("/ctx/")
            .and_then(CtxOp::from_op_name)
            .ok_or_else(|| FnKernelError::Payload {
                message: format!("unknown ctx op path {path}"),
            })?;
        let payload = match &directive.body {
            None => None,
            Some(raw) if raw.trim().is_empty() => None,
            Some(_) => {
                Some(
                    directive
                        .cast::<CtxPayload>()
                        .map_err(|err| FnKernelError::Payload {
                            message: err.to_string(),
                        })?,
                )
            }
        };
        Ok((op, payload))
    }
}

impl CtxPayload {
    /// `ctx/get` payload: `key`.
    pub fn get(key: &str) -> Self {
        CtxPayload {
            key: Some(key.to_string()),
            value: None,
        }
    }

    /// `ctx/set` payload: `key` + `value`.
    pub fn set<V: Serialize>(key: &str, value: &V) -> Result<Self, FnKernelError> {
        Ok(CtxPayload {
            key: Some(key.to_string()),
            value: Some(
                serde_json::to_value(value).map_err(|err| FnKernelError::Payload {
                    message: err.to_string(),
                })?,
            ),
        })
    }

    /// `ctx/delete` payload: `key`.
    pub fn delete(key: &str) -> Self {
        CtxPayload {
            key: Some(key.to_string()),
            value: None,
        }
    }
}

impl InvokePayload {
    /// An invoke payload calling `fn_name` with no arguments.
    pub fn new(fn_name: &str) -> Self {
        InvokePayload {
            fn_name: fn_name.to_string(),
            arguments: BTreeMap::new(),
        }
    }

    /// Adds a `type = "value"` argument (any serializable literal).
    pub fn arg_value<V: Serialize>(mut self, name: &str, value: &V) -> Result<Self, FnKernelError> {
        let value = serde_json::to_value(value).map_err(|err| FnKernelError::Payload {
            message: err.to_string(),
        })?;
        self.arguments
            .insert(name.to_string(), ArgumentPayload::Value { value });
        Ok(self)
    }

    /// Adds a `type = "invocation"` argument: the value is produced by calling
    /// `fn_name` with `arguments`.
    pub fn arg_invocation(
        mut self,
        name: &str,
        fn_name: &str,
        arguments: BTreeMap<String, ArgumentPayload>,
    ) -> Self {
        self.arguments.insert(
            name.to_string(),
            ArgumentPayload::Invocation {
                fn_name: fn_name.to_string(),
                arguments,
            },
        );
        self
    }

    /// Builds the invoke directive (`dynrt://fn-kernel/invoke`, body serialized
    /// as `format`).
    pub fn to_directive(&self, format: &str) -> Result<Directive, FnKernelError> {
        Directive::from_typed(invoke_uri(), format, self).map_err(|err| FnKernelError::Payload {
            message: err.to_string(),
        })
    }

    /// Renders just the invoke fence (spaced form) as `format`.
    pub fn to_fence(&self, format: &str) -> Result<String, FnKernelError> {
        fence_of(&invoke_uri(), self, format).map_err(|err| FnKernelError::Payload {
            message: err.to_string(),
        })
    }

    /// Deconstructs an invoke directive back into the typed payload. Errors when
    /// the directive is not `dynrt://fn-kernel/invoke`.
    pub fn from_directive(directive: &Directive) -> Result<Self, FnKernelError> {
        let path = op_path(directive).ok_or_else(|| FnKernelError::Payload {
            message: format!(
                "not a fn-kernel directive: {}",
                directive.uri.to_uri_string()
            ),
        })?;
        if path != "/invoke" {
            return Err(FnKernelError::Payload {
                message: format!("not an invoke directive: {path}"),
            });
        }
        directive
            .cast::<InvokePayload>()
            .map_err(|err| FnKernelError::Payload {
                message: err.to_string(),
            })
    }

    /// Reads the first invoke directive out of a code cell's markdown.
    /// `Ok(None)` when the cell has no invoke directive.
    pub fn from_cell(code: &str) -> Result<Option<Self>, FnKernelError> {
        let set = extract(code).map_err(|err| FnKernelError::Payload {
            message: err.to_string(),
        })?;
        Ok(match set.get(INVOKE_URI) {
            Some(directive) => Some(Self::from_directive(directive)?),
            None => None,
        })
    }

    /// Bridges the typed payload to the domain execution input: the raw
    /// `arguments` table as a reflect tree (JSON round-trip), so the domain's
    /// `resolve_invoke` (with `to_native` normalization) does the rest.
    pub fn to_invoke_spec(&self) -> Result<InvokeSpec, FnKernelError> {
        let json =
            serde_json::to_string(&self.arguments).map_err(|err| FnKernelError::Payload {
                message: err.to_string(),
            })?;
        let arguments =
            dyn_rt_reflect::adapters::extensions::deser::from_json_str(&json).map_err(|err| {
                FnKernelError::Payload {
                    message: err.to_string(),
                }
            })?;
        Ok(InvokeSpec {
            fn_name: self.fn_name.clone(),
            arguments,
        })
    }
}

/// Composes fn-kernel directives into one code-cell markdown (the construction
/// side; `Directives::from_code(cell.to_markdown())` is the inverse). Wraps
/// md-directive's [`DirectiveCell`] but keeps the typed directives too.
pub struct FnCell {
    directives: Vec<Directive>,
}

impl FnCell {
    /// An empty cell.
    pub fn new() -> Self {
        FnCell {
            directives: Vec::new(),
        }
    }

    /// Appends a typed invoke directive (body serialized as `format`).
    pub fn invoke(mut self, payload: &InvokePayload, format: &str) -> Result<Self, FnKernelError> {
        self.directives.push(payload.to_directive(format)?);
        Ok(self)
    }

    /// Appends a typed ctx directive (`payload = None` -> pure-URI fence, for
    /// `keys`/`reset`).
    pub fn ctx(
        mut self,
        op: CtxOp,
        payload: Option<&CtxPayload>,
        format: &str,
    ) -> Result<Self, FnKernelError> {
        self.directives.push(op.to_directive(payload, format)?);
        Ok(self)
    }

    /// Appends an already-built directive.
    pub fn directive(mut self, directive: Directive) -> Self {
        self.directives.push(directive);
        self
    }

    /// The composed directives.
    pub fn as_slice(&self) -> &[Directive] {
        &self.directives
    }

    /// Renders the whole code-cell markdown (fences joined by blank lines —
    /// same rendering as `DirectiveCell::to_markdown`).
    pub fn to_markdown(&self) -> String {
        DirectiveCell::from_directives(self.directives.clone()).to_markdown()
    }

    /// Number of directives in the cell.
    pub fn len(&self) -> usize {
        self.directives.len()
    }

    /// Whether the cell has no directives.
    pub fn is_empty(&self) -> bool {
        self.directives.is_empty()
    }
}

impl Default for FnCell {
    fn default() -> Self {
        Self::new()
    }
}

/// Extracts all fn-kernel directives of a cell as typed views, in document
/// order: `(directive, Invoke(payload) | Ctx(op, payload))`.
pub fn typed_directives(
    set: &Directives,
) -> Result<Vec<(Directive, TypedDirective)>, FnKernelError> {
    let mut out = Vec::new();
    for directive in set.as_slice() {
        let Some(path) = op_path(directive) else {
            continue;
        };
        if path == "/invoke" {
            out.push((
                directive.clone(),
                TypedDirective::Invoke(InvokePayload::from_directive(directive)?),
            ));
        } else if path.starts_with("/ctx/") {
            let (op, payload) = CtxOp::from_directive(directive)?;
            out.push((directive.clone(), TypedDirective::Ctx(op, payload)));
        } else {
            return Err(FnKernelError::Payload {
                message: format!("unknown op path {path} under dynrt://fn-kernel/"),
            });
        }
    }
    Ok(out)
}

/// One typed fn-kernel directive view.
#[derive(Clone, Debug, PartialEq)]
pub enum TypedDirective {
    /// An invoke directive with its typed payload.
    Invoke(InvokePayload),
    /// A ctx directive: op + optional typed payload.
    Ctx(CtxOp, Option<CtxPayload>),
}
