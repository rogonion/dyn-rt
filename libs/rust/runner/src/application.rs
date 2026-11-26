//! Application layer: the `Runner` — the reference walker (ADR 0011 §4).
//!
//! The walker is a pure middleman over the three ports: `locate → execute →
//! posthandle`. Each streamed output item is handed to the `PostHandler` AS
//! IT ARRIVES (never buffered); the run's outcome is simply `Ok(())` or the
//! first error. The walker tracks nothing — no results, no artifacts, no
//! budgets; collection and DAG/graph continuation are adapter policy (the
//! handler wires whatever ports it needs into itself at construction).

use crate::domain::{BoxFuture, EntityMap, Kernel, Locator, PostHandler, RunnerError};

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

    /// The one-method composition: locate → execute → post each streamed
    /// item. Returns `Ok(())` when the whole stream was handled.
    pub fn run<'a>(
        &'a self,
        reference: &'a EntityMap,
        args: &'a EntityMap,
    ) -> BoxFuture<'a, Result<(), RunnerError>> {
        Box::pin(async move {
            // 1. locate
            let cell = self.locator.locate(reference).await?;
            // 2. execute (the kernel resolves the concrete kernel itself)
            let execution = self.kernel.execute(&cell, args).await?;
            let mut stream = execution.stream;
            // 3. post each item as it arrives
            while let Some(item) = stream.next().await {
                self.post.handle(&item).await?;
            }
            Ok(())
        })
    }
}
