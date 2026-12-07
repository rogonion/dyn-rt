//! rust-fn-kernel domain, kernel subdomain (ADR 0018/0019): the invoke model.
//! A routed code cell carries a fenced block tagged
//! ```` ```toml dynrt.rust-fn-kernel.invoke ```` whose payload names the
//! registered function and its arguments:
//!
//! ```toml
//! fn_name = "add"
//!
//! [arguments.a]
//! type = "value"
//! value = 2
//!
//! [arguments.b]
//! type = "invocation"   # produce the native value by calling another fn
//! fn_name = "double"
//!
//! [arguments.b.arguments.x]
//! type = "value"
//! value = 21
//! ```
//!
//! The wire format is text by necessity; once parsed, arguments and results
//! are native reflect values (`Box<dyn Reflect>`).

use dyn_rt_reflect::Reflect;

/// The instruction directive key of the invoke snippet:
/// ```` ```toml dynrt.rust-fn-kernel.invoke ````.
pub const INVOKE_KEY: &str = "rust-fn-kernel.invoke";

/// The argument table's `type = "value"` — a literal carried in the snippet.
pub const ARG_TYPE_VALUE: &str = "value";

/// The argument table's `type = "invocation"` — the native value is produced
/// by calling another registered fn (`fn_name` + nested `arguments`).
pub const ARG_TYPE_INVOCATION: &str = "invocation";

/// A parsed invoke snippet: which registered function to call and the raw
/// arguments table (resolution happens in the application layer).
pub struct InvokeSpec {
    /// The registered function name (`fn_name`).
    pub fn_name: String,
    /// The raw `arguments` table (a map of arg name -> {type, value/fn_name,
    /// arguments}), as a reflect tree.
    pub arguments: Box<dyn dyn_rt_reflect::Reflect>,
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
