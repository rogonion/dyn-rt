//! Typed builders for manipulation cells: a `ManipCell` is a fn-kernel
//! [`FnCell`] pre-filled with `manipulation.*` invoke directives — construct
//! and deconstruct manipulation cells without string concatenation
//! (toml/json/yaml via the `toml`/`yaml`/`json` features; serde + serde_json
//! are imported ONLY in this file — ADR 0002/0003).

use std::collections::BTreeMap;

use dyn_rt_fn_kernel::adapters::directives::{ArgumentPayload, FnCell, InvokePayload};
use dyn_rt_fn_kernel::domain::kernel::FnRegistry;
use dyn_rt_fn_kernel::error::FnKernelError;
use dyn_rt_md_directive::domain::Directive;
use serde::Serialize;

use crate::domain::{FN_DELETE, FN_DOC_GET, FN_DOC_RESET, FN_DOC_SET, FN_GET, FN_SET};

/// A code cell carrying `manipulation.*` invoke directives, built op by op.
pub struct ManipCell {
    inner: FnCell,
}

impl Default for ManipCell {
    fn default() -> Self {
        Self::new()
    }
}

impl ManipCell {
    pub fn new() -> Self {
        ManipCell {
            inner: FnCell::new(),
        }
    }

    /// `manipulation.get { path }`.
    pub fn get(mut self, path: &str, format: &str) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_GET).arg_value("path", &path)?;
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// `manipulation.set { path, value }` with a literal `value`.
    pub fn set<V: Serialize>(
        mut self,
        path: &str,
        value: &V,
        format: &str,
    ) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_SET)
            .arg_value("path", &path)?
            .arg_value("value", value)?;
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// `manipulation.set { path, value }` where `value` is produced by calling
    /// the registered fn `fn_name` with `arguments` (`type = "invocation"`) —
    /// how native Rust values reach the document.
    pub fn set_invocation(
        mut self,
        path: &str,
        fn_name: &str,
        arguments: BTreeMap<String, ArgumentPayload>,
        format: &str,
    ) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_SET)
            .arg_value("path", &path)?
            .arg_invocation("value", fn_name, arguments);
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// `manipulation.delete { path }`.
    pub fn delete(mut self, path: &str, format: &str) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_DELETE).arg_value("path", &path)?;
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// `manipulation.doc.get`.
    pub fn doc_get(mut self, format: &str) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_DOC_GET);
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// `manipulation.doc.set { value }` with a literal value.
    pub fn doc_set<V: Serialize>(mut self, value: &V, format: &str) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_DOC_SET).arg_value("value", value)?;
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// `manipulation.doc.set` where `value` is produced by calling the
    /// registered fn `fn_name` with `arguments` (`type = "invocation"`) — how a
    /// native source (never stringified) becomes the current document.
    pub fn doc_set_invocation(
        mut self,
        fn_name: &str,
        arguments: BTreeMap<String, ArgumentPayload>,
        format: &str,
    ) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_DOC_SET).arg_invocation("value", fn_name, arguments);
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// `manipulation.doc.reset`.
    pub fn doc_reset(mut self, format: &str) -> Result<Self, FnKernelError> {
        let payload = InvokePayload::new(FN_DOC_RESET);
        self.inner = self.inner.invoke(&payload, format)?;
        Ok(self)
    }

    /// Appends an already-built invoke directive (e.g. a raw `InvokePayload`).
    pub fn directive(mut self, directive: Directive) -> Self {
        self.inner = self.inner.directive(directive);
        self
    }

    /// The directives in this cell.
    pub fn as_slice(&self) -> &[Directive] {
        self.inner.as_slice()
    }

    /// Renders the cell back to markdown source.
    pub fn to_markdown(&self) -> String {
        self.inner.to_markdown()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

/// Deconstructs a directive back into a manipulation invoke payload — errors
/// when the directive is not a `manipulation.*` invoke.
pub fn manip_payload_of(directive: &Directive) -> Result<(String, InvokePayload), FnKernelError> {
    let payload = InvokePayload::from_directive(directive)?;
    if !crate::domain::ALL_MANIPULATION_FNS.contains(&payload.fn_name.as_str()) {
        return Err(FnKernelError::Payload {
            message: format!("fn '{}' is not a manipulation.* fn", payload.fn_name),
        });
    }
    Ok((payload.fn_name.clone(), payload))
}

/// Whether a fn name is one of the registered manipulation fns.
pub fn is_manipulation_fn(registry: &dyn FnRegistry, name: &str) -> bool {
    crate::domain::ALL_MANIPULATION_FNS.contains(&name) && registry.contains(name)
}
