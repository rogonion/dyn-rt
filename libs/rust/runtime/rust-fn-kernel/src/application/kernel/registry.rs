//! The standalone function registry + the shared session context (ADR
//! 0018/0019): independent objects holding
//! `name -> fn(args, ctx) -> Result<Box<dyn Reflect>>` and the ctx store,
//! shareable via `Arc` across any number of `RustFnKernel` instances (and
//! manageable in-program via `register` / `remove` / `merge` and the ctx
//! methods). The kernel only reads at execution time; ctx mutations happen
//! through the ctx directives or from inside fns (read-write).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use crate::error::RustFnError;

/// A registered function: takes the resolved arguments (arg name -> native
/// reflect value) plus the shared session context, and returns a native
/// reflect value. Read-write on `ctx`.
pub type RegisteredFn =
    Arc<dyn Fn(&EntityMap, &FnContext) -> Result<Box<dyn Reflect>, RustFnError>>;

/// The shared session context: a string-keyed store of native reflect values.
/// `Clone` shares the same store (Arc inside), so all kernel instances built
/// from the same context see the same state. The same methods back the
/// `dynrt://rust-fn-kernel/ctx/*` directives — one implementation, two
/// surfaces.
#[derive(Clone, Default)]
pub struct FnContext {
    store: Arc<Mutex<EntityMap>>,
}

impl FnContext {
    /// An empty context.
    pub fn new() -> Self {
        FnContext {
            store: Arc::new(Mutex::new(EntityMap::new())),
        }
    }

    /// The value stored under `key`, cloned.
    pub fn get(&self, key: &str) -> Option<Box<dyn Reflect>> {
        self.store
            .lock()
            .expect("ctx lock")
            .get(key)
            .map(|v| v.reflect_clone())
    }

    /// Stores `value` under `key`, replacing any existing entry.
    pub fn set(&self, key: &str, value: Box<dyn Reflect>) {
        self.store.lock().expect("ctx lock").insert(key, value);
    }

    /// Removes `key`. Returns true when an entry existed.
    pub fn delete(&self, key: &str) -> bool {
        self.store.lock().expect("ctx lock").remove(key).is_some()
    }

    /// All keys, sorted.
    pub fn keys(&self) -> Vec<String> {
        let store = self.store.lock().expect("ctx lock");
        let mut keys: Vec<String> = store.iter().map(|(k, _)| k.to_string()).collect();
        keys.sort();
        keys
    }

    /// Clears the whole context.
    pub fn reset(&self) {
        *self.store.lock().expect("ctx lock") = EntityMap::new();
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.store.lock().expect("ctx lock").len()
    }

    /// Whether the context is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl std::fmt::Debug for FnContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let store = self.store.lock().expect("ctx lock");
        f.debug_map()
            .entries(store.iter().map(|(k, v)| (k, v.reflect_stable_string())))
            .finish()
    }
}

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
        f: impl Fn(&EntityMap, &FnContext) -> Result<Box<dyn Reflect>, RustFnError> + 'static,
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

    /// Calls the function registered under `name` with `args` and the shared
    /// `ctx`.
    pub fn call(
        &self,
        name: &str,
        args: &EntityMap,
        ctx: &FnContext,
    ) -> Result<Box<dyn Reflect>, RustFnError> {
        let f = self
            .fns
            .lock()
            .expect("fns lock")
            .get(name)
            .cloned()
            .ok_or_else(|| RustFnError::UnknownFn {
                name: name.to_string(),
            })?;
        (f)(args, ctx).map_err(|err| match err {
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

    /// The registered names (sorted).
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.fns.lock().expect("fns lock").keys().cloned().collect();
        names.sort();
        names
    }

    /// Number of registered functions.
    pub fn len(&self) -> usize {
        self.fns.lock().expect("fns lock").len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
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
