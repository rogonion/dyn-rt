//! fn-kernel domain, ctx: the shared session [`FnContext`] — a string-keyed
//! store of native reflect values, shareable via `Clone` (Arc inside) across any
//! number of kernel instances. The same methods back the
//! `dynrt://fn-kernel/ctx/*` directives — one implementation, two surfaces
//! (in-program and directive-driven), both read-write.

use std::sync::{Arc, Mutex};

use dyn_rt_reflect::{EntityMap, Reflect};

/// The shared session context: a string-keyed store of native reflect values.
/// `Clone` shares the same store (Arc inside), so all kernel instances built
/// from the same context see the same state.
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
