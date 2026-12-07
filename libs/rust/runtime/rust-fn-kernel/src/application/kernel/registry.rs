//! The standalone function registry (ADR 0018/0019): an independent object
//! holding `name -> fn(EntityMap args) -> Result<Box<dyn Reflect>>`, shareable
//! via `Arc` across any number of `RustFnKernel` instances (and manageable
//! in-program via `register` / `remove` / `merge`). The kernel itself only
//! reads (`call` / `names`) at execution time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dyn_rt_reflect::{EntityMap, Reflect};

use crate::error::RustFnError;

/// A registered function: takes the resolved arguments (arg name -> native
/// reflect value) and returns a native reflect value.
pub type RegisteredFn = Arc<dyn Fn(&EntityMap) -> Result<Box<dyn Reflect>, RustFnError>>;

/// The shared function registry. Not `Send`/`Sync` (Reflect values are not
/// `Send`) — fine for the single-threaded in-process server.
#[derive(Default)]
pub struct FnRegistry {
    fns: Mutex<HashMap<String, RegisteredFn>>,
}

impl FnRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        FnRegistry {
            fns: Mutex::new(HashMap::new()),
        }
    }

    /// Registers `f` under `name`, replacing any existing entry. Returns true
    /// when an entry was replaced.
    pub fn register(
        &self,
        name: &str,
        f: impl Fn(&EntityMap) -> Result<Box<dyn Reflect>, RustFnError> + 'static,
    ) -> bool {
        self.fns
            .lock()
            .expect("fns lock")
            .insert(name.to_string(), Arc::new(f))
            .is_some()
    }

    /// Removes the function registered under `name`. Returns true when an
    /// entry existed.
    pub fn remove(&self, name: &str) -> bool {
        self.fns.lock().expect("fns lock").remove(name).is_some()
    }

    /// Merges `other` into this registry (other's entries win on name
    /// clashes). Returns the number of entries added/replaced.
    pub fn merge(&self, other: &FnRegistry) -> usize {
        let other_fns = other.fns.lock().expect("fns lock");
        let mut fns = self.fns.lock().expect("fns lock");
        let mut count = 0;
        for (name, f) in other_fns.iter() {
            fns.insert(name.clone(), f.clone());
            count += 1;
        }
        count
    }

    /// Calls the function registered under `name` with `args`.
    pub fn call(&self, name: &str, args: &EntityMap) -> Result<Box<dyn Reflect>, RustFnError> {
        let f = self
            .fns
            .lock()
            .expect("fns lock")
            .get(name)
            .cloned()
            .ok_or_else(|| RustFnError::UnknownFn {
                name: name.to_string(),
            })?;
        (f)(args).map_err(|err| match err {
            RustFnError::FnFailed { .. } => err,
            other => RustFnError::FnFailed {
                name: name.to_string(),
                message: other.to_string(),
            },
        })
    }

    /// Whether a function is registered under `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.fns.lock().expect("fns lock").contains_key(name)
    }

    /// The registered names (sorted for determinism).
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.fns.lock().expect("fns lock").keys().cloned().collect();
        names.sort();
        names
    }

    /// The number of registered functions.
    pub fn len(&self) -> usize {
        self.fns.lock().expect("fns lock").len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
