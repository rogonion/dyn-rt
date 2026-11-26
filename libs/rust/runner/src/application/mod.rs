//! Application layer: the `Runner` — the reference dispatcher — and `hooks`
//! (ADR 0011 §4).
//!
//! The runner is a pure middleman over the two ports: `locate → dispatch on
//! the resolved cell's execution kind → call the matching model method on the
//! kernel`. Post-processing hooks ([`Hooks`]) are driven HERE, around the
//! model call: `begin` once before, `output` per output item (draining the
//! script stream when an output hook is present, collecting returned
//! entities), `end` once after. No loop policy, no tracking in core —
//! notebook-kind kernel adapters own directive following/grants/budgets,
//! invocation-kind callers interpret results themselves.

pub mod hooks;

pub use hooks::{Hook, HookFn, Hooks};

use crate::domain::{BoxFuture, EntityMap, ExecutionKind, Kernel, Locator, RunOutput, RunnerError};

/// The runner: two ports, one method.
pub struct Runner<L: Locator, K: Kernel> {
    pub locator: L,
    pub kernel: K,
}

impl<L: Locator, K: Kernel> Runner<L, K> {
    pub fn new(locator: L, kernel: K) -> Self {
        Runner { locator, kernel }
    }

    /// The one-method composition: locate → dispatch → call the model,
    /// driving the caller's `hooks` around the call.
    pub fn run<'a>(
        &'a self,
        reference: &'a EntityMap,
        args: &'a EntityMap,
        hooks: Option<&'a Hooks>,
    ) -> BoxFuture<'a, Result<RunOutput, RunnerError>> {
        Box::pin(async move {
            // 1. locate
            let cell = self.locator.locate(reference).await?;
            // 2. begin hook (once, no input)
            if let Some(hooks) = hooks {
                if let Some(hook) = hooks.get(Hooks::BEGIN) {
                    hook.call(None).await?;
                }
            }
            // 3. dispatch on the cell's execution kind; the kernel locates
            //    the concrete kernel for the signature inside the call
            let output = match ExecutionKind::of(&cell) {
                ExecutionKind::Script => {
                    let mut execution = self.kernel.script(&cell, args).await?;
                    let mut hook_results = Vec::new();
                    // with an output hook the runner drains the stream, driving
                    // the hook per item; without one the caller drains it
                    if let Some(hooks) = hooks {
                        if let Some(hook) = hooks.get(Hooks::OUTPUT) {
                            while let Some(item) = execution.stream.next().await {
                                if let Some(result) = hook.call(Some(&item)).await? {
                                    hook_results.push(result);
                                }
                            }
                        }
                    }
                    RunOutput::Stream(execution, hook_results)
                }
                ExecutionKind::Callable => {
                    let mut result = self.kernel.callable(&cell, args).await?;
                    if let Some(hooks) = hooks {
                        if let Some(hook) = hooks.get(Hooks::OUTPUT) {
                            if let Some(transformed) = hook.call(Some(&result)).await? {
                                result = transformed;
                            }
                        }
                    }
                    RunOutput::Result(result)
                }
            };
            // 4. end hook (once, no input)
            if let Some(hooks) = hooks {
                if let Some(hook) = hooks.get(Hooks::END) {
                    hook.call(None).await?;
                }
            }
            Ok(output)
        })
    }
}
