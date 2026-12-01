//! Run-info helper for kernel adapters (ADR 0011). Run metadata (run id,
//! depth) is the kernel adapter's responsibility — the runtime core has no
//! concept of it — surfaced to cells/hooks under the `dynrt:run` context key
//! (see [`crate::adapters::kernel::keys::CTX_RUN`]).

use std::sync::atomic::{AtomicU64, Ordering};

use crate::domain::{EntityMap, box_reflect};

pub struct RunInfo {
    pub run_id: String,
    pub depth: u32,
}

impl RunInfo {
    /// A fresh run: unique id, depth 0. Adapters driving a DAG underneath one
    /// `NotebookRuntime::run` call track their own depth.
    pub fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        RunInfo {
            run_id: format!("run-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            depth: 0,
        }
    }

    pub fn with_depth(depth: u32) -> Self {
        RunInfo {
            depth,
            ..Self::new()
        }
    }

    pub fn to_entity(&self) -> EntityMap {
        let mut entity = EntityMap::new();
        entity.insert("run_id", box_reflect(self.run_id.clone()));
        entity.insert("depth", box_reflect(self.depth as i64));
        entity
    }
}

impl Default for RunInfo {
    fn default() -> Self {
        Self::new()
    }
}
