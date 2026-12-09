//! rust-fn-kernel domain, kernel subdomain (ADR 0018/0019): the op URIs the
//! kernel answers to and the invoke model. A routed code cell carries fenced
//! blocks tagged with absolute URIs under this kernel's authority:
//!
//! - `dynrt://rust-fn-kernel/invoke` — payload (toml primary, json/yaml
//!   secondary) with `fn_name` + an `arguments` table:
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
//! - `dynrt://rust-fn-kernel/ctx/{get,set,delete,keys,reset}` — CRUD over the
//!   shared session `FnContext`; payload is a table with `key` (and `value`
//!   for set).
//!
//! The wire format is text by necessity; once parsed, arguments, ctx values
//! and results are native reflect values (`Box<dyn Reflect>`).

use dyn_rt_reflect::Reflect;

/// The authority all of this kernel's op URIs live under.
pub const KERNEL_AUTHORITY: &str = "rust-fn-kernel";

/// The invoke op: `dynrt://rust-fn-kernel/invoke`.
pub const INVOKE_URI: &str = "dynrt://rust-fn-kernel/invoke";

/// The ctx op prefix: `dynrt://rust-fn-kernel/ctx/<op>`.
pub const CTX_URI_PREFIX: &str = "dynrt://rust-fn-kernel/ctx/";

/// The ctx ops: get / set / delete / keys / reset.
pub const CTX_OPS: [&str; 5] = ["get", "set", "delete", "keys", "reset"];

/// The argument table's `type = "value"` — a literal carried in the snippet.
pub const ARG_TYPE_VALUE: &str = "value";

/// The argument table's `type = "invocation"` — the native value is produced
/// by calling another registered fn (`fn_name` + nested `arguments`).
pub const ARG_TYPE_INVOCATION: &str = "invocation";

/// A parsed invoke payload: which registered function to call and the raw
/// `arguments` table (resolution happens in the application layer).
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
