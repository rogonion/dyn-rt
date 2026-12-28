//! fn-kernel domain, kernel subdomain (ADR 0018/0019/0024): the op URIs the
//! kernel answers to, the invoke model, and the ports — [`FnRegistry`] (the
//! shared function registry role) and the composite [`FnKernel`] port that
//! bundles it with the session [`FnContext`] and the kernel engine
//! (`KernelBackend`), supplying the whole execute flow as a default method.
//!
//! The crate is language-neutral at the DIRECTIVE level: a routed code cell
//! carries fenced blocks tagged with absolute URIs under this kernel's
//! authority — the same grammar and testdata a TypeScript fn-kernel port
//! shares:
//!
//! - `dynrt://fn-kernel/invoke` — payload (toml primary, json/yaml secondary)
//!   with `fn_name` + an `arguments` table:
//!   ```toml
//!   fn_name = "add"
//!   [arguments.a]
//!   type = "value"
//!   value = 2
//!   [arguments.b]
//!   type = "invocation"     # produce the native value by calling another fn
//!   fn_name = "double"
//!   [arguments.b.arguments.x]
//!   type = "value"
//!   value = 21
//!   ```
//! - `dynrt://fn-kernel/ctx/{get,set,delete,keys,reset}` — CRUD over the
//!   shared session `FnContext`; payload is a table with `key` (and `value`
//!   for set).
//!
//! The wire format is text by necessity; once parsed, arguments, ctx values
//! and results are native reflect values (`Box<dyn Reflect>`). What "native"
//! means is the adapter's business: in Rust, `RegisteredFn` is a Rust
//! closure; a TypeScript port's default registry holds JS functions behind the
//! same port.

use async_trait::async_trait;
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::parse_execute_request;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect};

use crate::domain::ctx::FnContext;
use crate::domain::invoke::{
    ctx_op, error_msg, execute_result_msg, is_invoke_path, op_path, parse_invoke, resolve_invoke,
    to_native,
};
use crate::error::FnKernelError;

/// The authority all of this kernel's op URIs live under.
pub const KERNEL_AUTHORITY: &str = "fn-kernel";

/// The invoke op: `dynrt://fn-kernel/invoke`.
pub const INVOKE_URI: &str = "dynrt://fn-kernel/invoke";

/// The ctx op prefix: `dynrt://fn-kernel/ctx/<op>`.
pub const CTX_URI_PREFIX: &str = "dynrt://fn-kernel/ctx/";

/// The ctx ops: get / set / delete / keys / reset.
pub const CTX_OPS: [&str; 5] = ["get", "set", "delete", "keys", "reset"];

/// The argument table's `type = "value"` — a literal carried in the snippet.
pub const ARG_TYPE_VALUE: &str = "value";

/// The argument table's `type = "invocation"` — the native value is produced
/// by calling another registered fn (`fn_name` + nested `arguments`).
pub const ARG_TYPE_INVOCATION: &str = "invocation";

/// A parsed invoke payload: which registered function to call and the raw
/// `arguments` table (resolution happens in the execute flow).
pub struct InvokeSpec {
    /// The registered function name (`fn_name`).
    pub fn_name: String,
    /// The raw `arguments` table (arg name -> {type, value/fn_name,
    /// arguments}), as a reflect tree.
    pub arguments: Box<dyn Reflect>,
}

impl std::fmt::Debug for InvokeSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InvokeSpec")
            .field("fn_name", &self.fn_name)
            .field("arguments", &self.arguments.reflect_stable_string())
            .finish()
    }
}

impl Clone for InvokeSpec {
    fn clone(&self) -> Self {
        InvokeSpec {
            fn_name: self.fn_name.clone(),
            arguments: self.arguments.reflect_clone(),
        }
    }
}

/// A registered function: takes the resolved arguments (arg name -> native
/// reflect value) plus the shared session context, and returns a native
/// reflect value. Read-write on `ctx`.
pub type RegisteredFn =
    Arc<dyn Fn(&EntityMap, &FnContext) -> Result<Box<dyn Reflect>, FnKernelError>>;

/// PORT: the shared function registry — `name -> RegisteredFn`. Override-able:
/// the kernel holds an `Arc<dyn FnRegistry>` and exposes it, so a different
/// backing store (in-memory is the default `DefaultFnRegistry`; a remote fn
/// service is another) plugs in without touching the kernel. Not
/// `Send`/`Sync` (Reflect values are not `Send`) — fine for the single-threaded
/// in-process server.
pub trait FnRegistry {
    /// Registers `f` under `name`, replacing any existing entry. Returns true
    /// when an entry was replaced.
    fn register(&self, name: &str, f: RegisteredFn) -> bool;

    /// Removes the function registered under `name`. Returns true when an
    /// entry existed.
    fn remove(&self, name: &str) -> bool;

    /// All entries as (name, fn) pairs — lets [`FnRegistry::merge`] work across
    /// different registry implementations.
    fn snapshot(&self) -> Vec<(String, RegisteredFn)>;

    /// Merges `other` into this registry (other's entries win on name
    /// clashes). Returns the number of entries added/replaced.
    fn merge(&self, other: &dyn FnRegistry) -> usize {
        let entries = other.snapshot();
        let count = entries.len();
        for (name, f) in entries {
            self.register(&name, f);
        }
        count
    }

    /// Calls the function registered under `name` with `args` and the shared
    /// `ctx`.
    fn call(
        &self,
        name: &str,
        args: &EntityMap,
        ctx: &FnContext,
    ) -> Result<Box<dyn Reflect>, FnKernelError>;

    /// Whether a function is registered under `name`.
    fn contains(&self, name: &str) -> bool;

    /// The registered names (sorted).
    fn names(&self) -> Vec<String>;

    /// Number of registered functions.
    fn len(&self) -> usize;

    /// Whether the registry is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Convenience: register a closure on any registry (object-safe — wraps it in
/// the `Arc` the port stores). `registry.register_fn(..)` does not exist as a
/// trait method because a generic method would make [`FnRegistry`] not
/// dyn-compatible.
pub fn register_fn(
    registry: &dyn FnRegistry,
    name: &str,
    f: impl Fn(&EntityMap, &FnContext) -> Result<Box<dyn Reflect>, FnKernelError> + 'static,
) -> bool {
    registry.register(name, Arc::new(f))
}

/// PORT (composite, ADR 0024): what it means to BE a fn-kernel — an ENDPOINT
/// (leaf) [`KernelBackend`] (ADR 0022: it executes, it never routes) that
/// processes every directive addressed to `dynrt://fn-kernel/*` in a routed
/// code cell: `/invoke` calls a registered fn, `/ctx/<op>` mutates/reads the
/// shared session context. The role port ([`FnRegistry`]) and the context
/// stay separate; this port bundles them with `KernelBackend` and supplies
/// the execute flow as a default method. The default adapter is
/// [`crate::adapters::kernel::DefaultFnKernel`].
#[async_trait(?Send)]
pub trait FnKernel: KernelBackend {
    /// The shared function registry.
    fn registry(&self) -> &Arc<dyn FnRegistry>;

    /// The shared session context (read-write; also mutated via ctx directives).
    fn ctx(&self) -> &FnContext;

    /// Runs one ctx op (`get`/`set`/`delete`/`keys`/`reset`) from its directive
    /// payload, returning the value to broadcast.
    fn run_ctx_op(
        &self,
        op: &str,
        directive: &Directive,
    ) -> Result<Box<dyn Reflect>, FnKernelError> {
        let payload = directive
            .body_reflect()
            .map_err(|err| FnKernelError::CtxError {
                message: err.to_string(),
            })?;
        let table = match &payload {
            Some(tree) => as_map(tree.as_ref()).ok_or_else(|| FnKernelError::CtxError {
                message: "ctx payload is not a table".to_string(),
            })?,
            None => {
                // keys / reset need no payload; get/set/delete need `key`
                return self.run_ctx_op_fields(op, None, None);
            }
        };
        let key = table
            .reflect_get(&box_reflect("key".to_string()))
            .and_then(|v| v.reflect_scalar_string());
        let value = table
            .reflect_get(&box_reflect("value".to_string()))
            .map(|v| to_native(v));
        self.run_ctx_op_fields(op, key, value)
    }

    /// The ctx op over already-extracted fields.
    fn run_ctx_op_fields(
        &self,
        op: &str,
        key: Option<String>,
        value: Option<Box<dyn Reflect>>,
    ) -> Result<Box<dyn Reflect>, FnKernelError> {
        let ctx = self.ctx();
        match op {
            "get" => {
                let key = key.ok_or_else(|| FnKernelError::CtxError {
                    message: "ctx/get lacks a string key".to_string(),
                })?;
                ctx.get(&key).ok_or_else(|| FnKernelError::CtxError {
                    message: format!("ctx has no key '{key}'"),
                })
            }
            "set" => {
                let key = key.ok_or_else(|| FnKernelError::CtxError {
                    message: "ctx/set lacks a string key".to_string(),
                })?;
                let value = value.ok_or_else(|| FnKernelError::CtxError {
                    message: format!("ctx/set for '{key}' lacks a value"),
                })?;
                ctx.set(&key, value.reflect_clone());
                Ok(value)
            }
            "delete" => {
                let key = key.ok_or_else(|| FnKernelError::CtxError {
                    message: "ctx/delete lacks a string key".to_string(),
                })?;
                let removed = ctx.delete(&key);
                Ok(box_reflect(removed))
            }
            "keys" => {
                let keys = ctx.keys();
                Ok(box_reflect(keys))
            }
            "reset" => {
                ctx.reset();
                Ok(box_reflect("reset".to_string()))
            }
            other => Err(FnKernelError::CtxError {
                message: format!("unknown ctx op '{other}'"),
            }),
        }
    }

    /// The execute flow (default method): process EVERY directive addressed to
    /// this kernel in document order (a cell can ctx/set then invoke in one
    /// execution), stopping at the first error (stop_on_error semantics). Each
    /// op emits an `execute_result` (or in-band `error`) iopub broadcast
    /// unless `silent`. `execution_count` is the adapter's bookkeeping value
    /// embedded in broadcasts and the reply.
    fn execute_cell(
        &mut self,
        request: &dyn_rt_jupyter_protocol::domain::Message,
        _ctx: &ExecutionContext,
        execution_count: i64,
    ) -> Result<KernelReply, ServerError> {
        use dyn_rt_jupyter_protocol::application::reply_envelope;
        use dyn_rt_jupyter_protocol::domain::{Channel, msg};
        use dyn_rt_reflect::{box_reflect as br, entity_map};

        let content = request
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| ServerError::InvalidRequest {
                message: "execute_request content is not a map".to_string(),
            })?;
        let exec = parse_execute_request(content)?;

        let set = extract(&exec.code).map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })?;

        let count = execution_count;
        let mut broadcasts = Vec::new();
        let mut status = "ok".to_string();
        let mut handled = 0usize;
        for directive in set.as_slice() {
            let Some(path) = op_path(directive) else {
                continue; // not addressed to us
            };
            let result: Result<Box<dyn Reflect>, FnKernelError> = if is_invoke_path(&path) {
                (|| {
                    let spec = parse_invoke(directive)?;
                    let (fn_name, args) =
                        resolve_invoke(&spec, self.registry().as_ref(), self.ctx())?;
                    self.registry().call(&fn_name, &args, self.ctx())
                })()
            } else if let Some(op) = ctx_op(&path) {
                self.run_ctx_op(op, directive)
            } else {
                Err(FnKernelError::InvokeParse {
                    message: format!("unknown op path {path} under dynrt://{KERNEL_AUTHORITY}/"),
                })
            };
            handled += 1;
            match result {
                Ok(value) => {
                    if !exec.silent {
                        broadcasts.push(execute_result_msg(request, count, &value));
                    }
                }
                Err(err) => {
                    status = "error".to_string();
                    if !exec.silent {
                        broadcasts.push(error_msg(request, &err));
                    }
                    break;
                }
            }
        }
        if handled == 0 {
            status = "error".to_string();
            let err = FnKernelError::InvokeParse {
                message: format!("no dynrt://{KERNEL_AUTHORITY}/* directive in cell"),
            };
            if !exec.silent {
                broadcasts.push(error_msg(request, &err));
            }
        }

        let reply = dyn_rt_jupyter_protocol::domain::Message {
            envelope: reply_envelope(
                &request.envelope,
                msg::EXECUTE_REPLY,
                br(entity_map! {
                    "status" => status.clone(),
                    "execution_count" => count,
                    "user_expressions" => EntityMap::new(),
                }),
            ),
            channel: Channel::Shell,
        };
        Ok(KernelReply {
            reply: Some(reply),
            broadcasts,
        })
    }
}

// Forwarding impl over Arc: a shared `Arc<dyn FnRegistry>` is itself a full
// registry (composition roots hold it behind one handle — ADR 0024).

impl<T: FnRegistry + ?Sized> FnRegistry for Arc<T> {
    fn register(&self, name: &str, f: RegisteredFn) -> bool {
        (**self).register(name, f)
    }

    fn remove(&self, name: &str) -> bool {
        (**self).remove(name)
    }

    fn snapshot(&self) -> Vec<(String, RegisteredFn)> {
        (**self).snapshot()
    }

    fn call(
        &self,
        name: &str,
        args: &EntityMap,
        ctx: &FnContext,
    ) -> Result<Box<dyn Reflect>, FnKernelError> {
        (**self).call(name, args, ctx)
    }

    fn contains(&self, name: &str) -> bool {
        (**self).contains(name)
    }

    fn names(&self) -> Vec<String> {
        (**self).names()
    }

    fn len(&self) -> usize {
        (**self).len()
    }
}
