//! Runtime compositions and the callable-cell contract vocabulary: `composed`
//! is the DEFAULT runtime provider adapter (the registry runtime, ADR 0011
//! amendment 11); `shared` shares ONE kernel (`Rc`) across several runtimes;
//! `testkit` is the in-memory mock. The `Handler` trait +
//! `handler`/`fn_ref`/`fn_inline` helpers below are the callable-cell contract
//! (`dynrt.fn` / `dynrt.handler` are part of the extended nbformat vocabulary, so
//! they stay here); the fn locator/kernel/runtime live in the `dyn-rt-rust-fn` crate
//! (ADR 0011 amendment 12).

pub mod composed;
pub mod shared;
pub mod testkit;

pub use composed::ComposedNotebookRuntime;
pub use shared::SharedDispatcher;

use std::any::Any;
use std::fmt;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::error::ReflectError;
use dyn_rt_reflect::{Reflect, ReflectKind, ReflectRef, ReflectRefMut};

use crate::adapters::keys::{REF_ARGS, REF_FN, REF_SCHEME};
use crate::domain::{Context, EntityMap, KernelDispatcherError};
use crate::entity_map;

/// A callable handler — the CONSTANT function signature every in-program
/// function (callable cell) must have: `(ctx, args) → result entity`. Shared
/// by the fn runtime's registry and the testkit.
#[async_trait(?Send)]
pub trait Handler {
    async fn call(
        &self,
        ctx: &dyn Context,
        args: &EntityMap,
    ) -> Result<EntityMap, KernelDispatcherError>;
}

/// An INLINE handler payload: a reference can carry the function itself
/// (`{scheme:"fn", fn: <InlineHandler>, …}`) instead of a registry slug.
/// Held in an `Rc` so the cell (and its clones in `prepare`) can be cloned.
/// Routes to `ReflectKind::Unknown`; never JSON-representable — inline
/// handler references are in-program only and cannot cross the wire.
pub struct InlineHandler(pub Rc<dyn Handler>);

impl fmt::Debug for InlineHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("InlineHandler(..)")
    }
}

impl Reflect for InlineHandler {
    fn reflect_type_name(&self) -> &'static str {
        "dynrt:inline-handler"
    }

    fn reflect_stable_string(&self) -> String {
        dyn_rt_reflect::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Unknown(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Unknown(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(InlineHandler(self.0.clone()))
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<InlineHandler>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: "InlineHandler".to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        self.0 = source.0.clone();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Unknown
    }
}

/// Build a wire-safe fn reference: `{scheme:"fn", fn:"slug", args}` — the slug
/// is looked up in the kernel's fn registry at execute time.
pub fn fn_ref(slug: &str, args: EntityMap) -> EntityMap {
    entity_map! {
        REF_SCHEME => "fn".to_string(),
        REF_FN => slug.to_string(),
        REF_ARGS => args,
    }
}

/// Build an in-program fn reference carrying the handler itself:
/// `{scheme:"fn", fn: <InlineHandler>, args}` — no registry entry needed.
pub fn fn_inline(handler: Box<dyn Handler>, args: EntityMap) -> EntityMap {
    entity_map! {
        REF_SCHEME => "fn".to_string(),
        REF_FN => crate::domain::box_reflect(InlineHandler(Rc::from(handler))),
        REF_ARGS => args,
    }
}

/// Wrap a synchronous closure as a boxed [`Handler`].
pub fn handler<F>(f: F) -> Box<dyn Handler>
where
    F: Fn(&dyn Context, &EntityMap) -> Result<EntityMap, KernelDispatcherError> + 'static,
{
    struct FnHandler<F>(F);
    #[async_trait(?Send)]
    impl<F> Handler for FnHandler<F>
    where
        F: Fn(&dyn Context, &EntityMap) -> Result<EntityMap, KernelDispatcherError>,
    {
        async fn call(
            &self,
            ctx: &dyn Context,
            args: &EntityMap,
        ) -> Result<EntityMap, KernelDispatcherError> {
            (self.0)(ctx, args)
        }
    }
    Box::new(FnHandler(f))
}
