//! Application layer: the `Runner` and the reference walker (ADR 0011 §4).
//!
//! The walker is pure composition over the three ports and nothing else —
//! deliberately dumb: `locate → execute → post`. Each streamed output item
//! is handed to the `PostHandler` AS IT ARRIVES (never buffered) together
//! with the resolved cell, the kernel descriptor, and [`Ports`] access to
//! the other two ports; the handler's returned result entity is collected
//! into the run's `artifacts`. No action vocabulary, no recursion, no
//! budgets in core — DAG/graph execution is PostHandler policy.

use dyn_rt_reflect::{Reflect, as_sequence_mut};

use crate::domain::{
    BoxFuture, EntityMap, Kernel, Locator, Ports, PostHandler, RunResult, RunnerError, box_reflect,
};

/// The runner: three ports, one method.
pub struct Runner<L: Locator, K: Kernel, P: PostHandler> {
    pub locator: L,
    pub kernel: K,
    pub post: P,
}

impl<L: Locator, K: Kernel, P: PostHandler> Runner<L, K, P> {
    pub fn new(locator: L, kernel: K, post: P) -> Self {
        Runner {
            locator,
            kernel,
            post,
        }
    }

    /// The one-method composition (the conformance reference walker):
    /// locate → execute → post each streamed item → collect results.
    pub fn run<'a>(
        &'a self,
        reference: &'a EntityMap,
        args: &'a EntityMap,
    ) -> BoxFuture<'a, Result<RunResult, RunnerError>> {
        Box::pin(async move {
            // 1. locate
            let cell = self.locator.locate(reference).await?;
            // 2. execute (the kernel resolves the concrete kernel itself)
            let execution = self.kernel.execute(&cell, args).await?;
            let descriptor = execution.descriptor;
            let mut stream = execution.stream;

            let ports = Ports {
                locator: &self.locator,
                kernel: &self.kernel,
            };

            let mut result = RunResult::new(reference.clone(), descriptor.clone());

            // 3. post each item as it arrives; collect its result entity
            while let Some(item) = stream.next().await {
                let handled = self.post.handle(&ports, &cell, &descriptor, &item).await?;
                push_to(&mut result.0, "artifacts", box_reflect(handled));
            }

            // 4. return the run result
            Ok(result)
        })
    }
}

/// Append `value` to the sequence entity at `key` of `map`.
fn push_to(map: &mut EntityMap, key: &str, value: Box<dyn Reflect>) {
    if let Some(slot) = map.get_mut(key) {
        if let Some(seq) = as_sequence_mut(slot) {
            let _ = seq.reflect_push(value);
        }
    }
}
