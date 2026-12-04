//! `FnRegistry` (ADR 0011 amendment 15): the function registry of the in-program
//! fn backend — slug → [`Handler`]. It is owned by the LOCATOR side
//! ([`FnSource`](crate::source::FnSource)), NOT the kernel: `locate` resolves
//! a slug to its handler and embeds the pointer into the cell
//! (`metadata.dynrt.handler`), so the kernel only ever executes the function
//! pointer the cell carries. Shared via `Rc`, so several sources (and several
//! runtimes, via `FnSource: Clone`) can share ONE registry.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use dyn_rt_notebook_runtime::adapters::runtimes::Handler;

/// The fn backend's adapter-owned error enum, boxed into port `Adapter` variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FnError {
    MissingArg { slug: String, arg: String },
}

impl fmt::Display for FnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FnError::MissingArg { slug, arg } => {
                write!(f, "missing required arg {arg:?} for fn {slug:?}")
            }
        }
    }
}

impl std::error::Error for FnError {}

/// One registered function: its required arg keys + the handler.
pub struct FnEntry {
    pub required_args: Vec<String>,
    pub handler: Rc<dyn Handler>,
}

/// The shared slug → handler registry (interior mutability: registration is a
/// `&self` operation, so an `Rc<FnRegistry>` can be shared and extended in place;
/// the ports are `?Send` single-threaded by design).
pub struct FnRegistry {
    handlers: RefCell<HashMap<String, FnEntry>>,
}

impl FnRegistry {
    pub fn new() -> Self {
        FnRegistry {
            handlers: RefCell::new(HashMap::new()),
        }
    }

    /// Register `handler` under `slug`, requiring `required_args` keys in the
    /// reference's `args`. Re-registering a slug replaces the entry.
    pub fn register(&self, slug: &str, required_args: &[&str], handler: Box<dyn Handler>) {
        self.handlers.borrow_mut().insert(
            slug.to_string(),
            FnEntry {
                required_args: required_args.iter().map(|s| s.to_string()).collect(),
                handler: Rc::from(handler),
            },
        );
    }

    /// The entry for `slug`, if registered: `(required_args, handler)` cloned out.
    pub fn get(&self, slug: &str) -> Option<(Vec<String>, Rc<dyn Handler>)> {
        self.handlers
            .borrow()
            .get(slug)
            .map(|entry| (entry.required_args.clone(), entry.handler.clone()))
    }

    /// Remove `slug` from the registry. Returns whether it was registered.
    pub fn remove(&self, slug: &str) -> bool {
        self.handlers.borrow_mut().remove(slug).is_some()
    }

    /// The registered slugs (insertion order is not guaranteed; sort if needed).
    pub fn slugs(&self) -> Vec<String> {
        self.handlers.borrow().keys().cloned().collect()
    }

    /// Whether `slug` is registered.
    pub fn contains(&self, slug: &str) -> bool {
        self.handlers.borrow().contains_key(slug)
    }

    /// Number of registered slugs.
    pub fn len(&self) -> usize {
        self.handlers.borrow().len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.handlers.borrow().is_empty()
    }
}

impl Default for FnRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for FnRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let slugs: Vec<String> = self.handlers.borrow().keys().cloned().collect();
        f.debug_struct("FnRegistry").field("slugs", &slugs).finish()
    }
}
