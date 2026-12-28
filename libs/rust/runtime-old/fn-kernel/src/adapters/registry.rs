//! The DEFAULT [`FnRegistry`] adapter (ADR 0024): an in-memory
//! `Mutex<HashMap<String, RegisteredFn>>` registry. In Rust the registered
//! functions are Rust closures — that is what makes this adapter the Rust
//! default; another language's fn-kernel port supplies its own registry behind
//! the same port. Not `Send`/`Sync` (Reflect values are not `Send`) — fine for
//! the single-threaded in-process server.

use std::collections::HashMap;
use std::sync::Mutex;

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use crate::domain::ctx::FnContext;
use crate::domain::kernel::{FnRegistry, RegisteredFn};
use crate::error::FnKernelError;

/// The default in-memory function registry.
#[derive(Default)]
pub struct DefaultFnRegistry {
    fns: Mutex<HashMap<String, RegisteredFn>>,
}

impl DefaultFnRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        DefaultFnRegistry {
            fns: Mutex::new(HashMap::new()),
        }
    }
}

impl FnRegistry for DefaultFnRegistry {
    fn register(&self, name: &str, f: RegisteredFn) -> bool {
        self.fns
            .lock()
            .expect("fns lock")
            .insert(name.to_string(), f)
            .is_some()
    }

    fn remove(&self, name: &str) -> bool {
        self.fns.lock().expect("fns lock").remove(name).is_some()
    }

    fn snapshot(&self) -> Vec<(String, RegisteredFn)> {
        self.fns
            .lock()
            .expect("fns lock")
            .iter()
            .map(|(name, f)| (name.clone(), f.clone()))
            .collect()
    }

    fn call(
        &self,
        name: &str,
        args: &EntityMap,
        ctx: &FnContext,
    ) -> Result<Box<dyn Reflect>, FnKernelError> {
        let f = self
            .fns
            .lock()
            .expect("fns lock")
            .get(name)
            .cloned()
            .ok_or_else(|| FnKernelError::UnknownFn {
                name: name.to_string(),
            })?;
        (f)(args, ctx).map_err(|err| match err {
            FnKernelError::FnFailed { .. } => err,
            other => FnKernelError::FnFailed {
                name: name.to_string(),
                message: other.to_string(),
            },
        })
    }

    fn contains(&self, name: &str) -> bool {
        self.fns.lock().expect("fns lock").contains_key(name)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.fns.lock().expect("fns lock").keys().cloned().collect();
        names.sort();
        names
    }

    fn len(&self) -> usize {
        self.fns.lock().expect("fns lock").len()
    }
}

/// Helper for tests/examples: read an i64 arg.
pub fn arg_i64(args: &EntityMap, key: &str) -> i64 {
    args.get(key)
        .and_then(|v| v.reflect_scalar_i64())
        .unwrap_or(0)
}

/// Helper for tests/examples: a boxed string value.
pub fn str_value(s: &str) -> Box<dyn Reflect> {
    box_reflect(s.to_string())
}
