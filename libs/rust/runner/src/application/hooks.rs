//! Hooks — the collapsed post-handler (ADR 0011). Lives in APPLICATION, not
//! in the ports: the port traits stay pure (`script`/`callable` take only
//! cell + args), and the `Runner` drives the hooks around the kernel call —
//! `begin` once before, `output` per output item (draining the stream when
//! present), `end` once after. Adapters embedding their own walker can use
//! the same types from here.

use crate::domain::{BoxFuture, CallbackError, EntityMap};

/// A hook — one of four forms, selected by whether it accepts an input
/// entity and whether it returns one:
/// - input `Some` → output `Some`: transform
/// - input `Some` → output `None`: sink (void)
/// - input `None` → output `Some`: producer
/// - input `None` → output `None`: pure side effect
pub trait Hook {
    fn call<'a>(
        &'a self,
        input: Option<&'a EntityMap>,
    ) -> BoxFuture<'a, Result<Option<EntityMap>, CallbackError>>;
}

/// Closure adapter for [`Hook`].
pub struct HookFn<F>(pub F);

impl<F> Hook for HookFn<F>
where
    F: for<'a> Fn(Option<&'a EntityMap>) -> BoxFuture<'a, Result<Option<EntityMap>, CallbackError>>,
{
    fn call<'a>(
        &'a self,
        input: Option<&'a EntityMap>,
    ) -> BoxFuture<'a, Result<Option<EntityMap>, CallbackError>> {
        (self.0)(input)
    }
}

/// The hooks passed explicitly to `Runner::run` — an insertion-ordered map
/// of hook key → hook (same ordering rule as `EntityMap`). Reserved keys:
/// `begin` (called once before execution, no input), `output` (called per
/// output item, input = the item), `end` (called once after, no input).
/// Custom keys are allowed and adapter-interpreted.
pub struct Hooks(pub Vec<(String, Box<dyn Hook>)>);

impl Hooks {
    pub const BEGIN: &'static str = "begin";
    pub const OUTPUT: &'static str = "output";
    pub const END: &'static str = "end";

    pub fn new() -> Self {
        Hooks(Vec::new())
    }

    /// Insert `hook` at `key`; a duplicate key replaces in place.
    pub fn insert(&mut self, key: &str, hook: Box<dyn Hook>) {
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some((_, slot)) => *slot = hook,
            None => self.0.push((key.to_string(), hook)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&dyn Hook> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, h)| h.as_ref())
    }
}

impl Default for Hooks {
    fn default() -> Self {
        Hooks::new()
    }
}
