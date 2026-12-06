//! `Box` adapters: the transparent `Box<dyn Reflect>` trait-object slot and
//! the generic `Box<T>` indirection.

use std::any::{Any, TypeId, type_name};

use crate::adapters::{cloned_t, into_t, unsupported};
use crate::domain::{
    Reflect, ReflectIndirection, ReflectKind, ReflectNew, ReflectRef, ReflectRefMut, TypeInfo,
    type_info,
};
use crate::error::ReflectError;

/// A boxed trait object delegates to the inner value (ADR 0011: entity maps
/// A boxed trait object delegates to the inner value (ADR 0011: entity maps
/// hold `Box<dyn Reflect>` values). Kind routes through the inner value;
/// the type-level `reflect_kind` cannot know the inner type, so it reports
/// `Unknown`.
///
/// Transparency split: `reflect_as_any`/`reflect_as_any_mut` delegate to the
/// inner value, so `downcast_ref::<T>()` reaches through the box. But
/// `reflect_clone` RE-WRAPS (the clone's concrete type is `Box<dyn Reflect>`
/// itself, holding the inner value's own clone) and `reflect_into_any`
/// returns the box, so the clone/into-any invariant "a clone has the same
/// concrete type as the original" holds for the box too — otherwise
/// `cloned_t::<Box<dyn Reflect>>` (used by `Vec<Box<dyn Reflect>>`,
/// `HashMap<K, Box<dyn Reflect>>`, `Box<Box<dyn Reflect>>`, …) would panic.
impl Reflect for Box<dyn Reflect> {
    fn reflect_type_name(&self) -> &'static str {
        (**self).reflect_type_name()
    }

    fn reflect_stable_string(&self) -> String {
        // delegate (like every other method here): stable_string()'s Unknown
        // fallback renders the type name, which would hide the inner value's
        // own reflect_stable_string override on (re-wrapped) boxed values
        (**self).reflect_stable_string()
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        (**self).reflect_ref()
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        (**self).reflect_ref_mut()
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        // re-wrap: the clone keeps the box layer, so its concrete type is
        // Box<dyn Reflect> and cloned_t can downcast to it
        Box::new((**self).reflect_clone())
    }

    fn reflect_zero(&self) -> Option<Box<dyn Reflect>> {
        (**self).reflect_zero()
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        (**self).reflect_apply(value)
    }

    fn reflect_scalar_i64(&self) -> Option<i64> {
        (**self).reflect_scalar_i64()
    }

    fn reflect_scalar_f64(&self) -> Option<f64> {
        (**self).reflect_scalar_f64()
    }

    fn reflect_scalar_bool(&self) -> Option<bool> {
        (**self).reflect_scalar_bool()
    }

    fn reflect_scalar_string(&self) -> Option<String> {
        (**self).reflect_scalar_string()
    }

    fn reflect_as_any(&self) -> &dyn Any {
        (**self).reflect_as_any()
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn Any {
        (**self).reflect_as_any_mut()
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn Any> {
        // opaque: the Any carries the Box<dyn Reflect> itself (matching the
        // re-wrapping reflect_clone), not the inner value
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Unknown
    }
}

impl<T: Reflect> Reflect for Box<T> {
    fn reflect_type_name(&self) -> &'static str {
        type_name::<Self>()
    }

    fn reflect_stable_string(&self) -> String {
        crate::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Indirection(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Indirection(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(Box::new(cloned_t::<T>(&**self)))
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        if value.reflect_as_any().type_id() != TypeId::of::<Self>() {
            return Err(ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<Self>().to_string(),
                source: value.reflect_type_name().to_string(),
            });
        }
        **self = cloned_t::<T>(
            value
                .reflect_as_any()
                .downcast_ref::<Box<T>>()
                .expect("type id checked"),
        );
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
        ReflectKind::Indirection
    }
}

impl<T: Reflect> ReflectIndirection for Box<T> {
    fn reflect_get_inner(&self, callback: &mut dyn FnMut(Result<&dyn Reflect, ReflectError>)) {
        callback(Ok(&**self))
    }

    fn reflect_get_inner_mut(
        &mut self,
        callback: &mut dyn FnMut(Result<&mut dyn Reflect, ReflectError>),
    ) {
        callback(Ok(&mut **self))
    }

    fn reflect_inner_ref(&self) -> Option<&dyn Reflect> {
        Some(&**self)
    }

    fn reflect_inner_mut(&mut self) -> Option<&mut dyn Reflect> {
        Some(&mut **self)
    }

    fn reflect_set_inner(&mut self, value: Box<dyn Reflect>) -> Result<(), ReflectError> {
        **self = into_t::<T>(value)?;
        Ok(())
    }

    fn reflect_delete_inner(&mut self) -> Result<(), ReflectError> {
        Err(unsupported("reflect_delete_inner", type_name::<Self>()))
    }

    fn reflect_inner_type_info(&self) -> &'static TypeInfo {
        type_info::<T>()
    }
}

impl_reflect_new_indirection!(Box<T>, Box::new);
