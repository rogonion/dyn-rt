//! Application layer: the `Runner` — the reference dispatcher (ADR 0011 §4).
//!
//! The runner is a pure middleman over the two ports: `locate → dispatch on
//! the resolved cell's execution kind → call the matching model method on
//! the kernel, passing the caller's hooks straight through. No loop, no
//! tracking, no post-handler port in core — loop policy lives in notebook-kind
//! kernel adapters, result interpretation in the caller.

use crate::domain::{
    BoxFuture, EntityMap, ExecutionKind, Hooks, Kernel, Locator, RunOutput, RunnerError,
};

/// The runner: two ports, one method.
pub struct Runner<L: Locator, K: Kernel> {
    pub locator: L,
    pub kernel: K,
}

impl<L: Locator, K: Kernel> Runner<L, K> {
    pub fn new(locator: L, kernel: K) -> Self {
        Runner { locator, kernel }
    }

    /// The one-method composition: locate → dispatch → call the model.
    /// `hooks` are passed explicitly to the kernel's model method (the
    /// collapsed post-handler: begin/output/end).
    pub fn run<'a>(
        &'a self,
        reference: &'a EntityMap,
        args: &'a EntityMap,
        hooks: Option<&'a Hooks>,
    ) -> BoxFuture<'a, Result<RunOutput, RunnerError>> {
        Box::pin(async move {
            // 1. locate
            let cell = self.locator.locate(reference).await?;
            // 2. dispatch on the cell's execution kind; the kernel locates
            //    the concrete kernel for the signature inside the call
            match ExecutionKind::of(&cell) {
                ExecutionKind::Script => Ok(RunOutput::Stream(
                    self.kernel.script(&cell, args, hooks).await?,
                )),
                ExecutionKind::Callable => Ok(RunOutput::Result(
                    self.kernel.callable(&cell, args, hooks).await?,
                )),
            }
        })
    }
}
