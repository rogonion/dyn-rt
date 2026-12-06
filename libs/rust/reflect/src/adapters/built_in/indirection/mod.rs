//! Indirection adapters: `Box<T>`, `Rc<T>`/`Arc<T>`, `RefCell<T>`, `Mutex<T>`.
//! The shared declarative macros live here (ADR 0005); per-type invocations
//! live in each type's own file.

/// Shared-pointer adapters (`Rc<T>`, `Arc<T>`): clone the pointer (share, not
/// deep copy); mutable inner access only when uniquely owned; no set/delete
/// through a shared pointer.
macro_rules! impl_reflect_shared_ptr {
    ($t:ty) => {
        impl<T: Reflect> Reflect for $t {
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
                Box::new(self.clone())
            }

            fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
                if value.reflect_as_any().type_id() != TypeId::of::<Self>() {
                    return Err(ReflectError::ShapeMismatch {
                        operation: "reflect_apply",
                        target: type_name::<Self>().to_string(),
                        source: value.reflect_type_name().to_string(),
                    });
                }
                *self = value
                    .reflect_as_any()
                    .downcast_ref::<Self>()
                    .expect("type id checked")
                    .clone();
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

        impl<T: Reflect> ReflectIndirection for $t {
            fn reflect_get_inner(
                &self,
                callback: &mut dyn FnMut(Result<&dyn Reflect, ReflectError>),
            ) {
                callback(Ok(&**self))
            }

            fn reflect_inner_ref(&self) -> Option<&dyn Reflect> {
                Some(&**self)
            }

            fn reflect_inner_mut(&mut self) -> Option<&mut dyn Reflect> {
                <$t>::get_mut(self).map(|inner| inner as &mut dyn Reflect)
            }

            fn reflect_get_inner_mut(
                &mut self,
                callback: &mut dyn FnMut(Result<&mut dyn Reflect, ReflectError>),
            ) {
                match <$t>::get_mut(self) {
                    Some(inner) => callback(Ok(inner)),
                    None => callback(Err(ReflectError::InnerBorrowFailed {
                        type_name: type_name::<Self>().to_string(),
                    })),
                }
            }

            fn reflect_set_inner(&mut self, _value: Box<dyn Reflect>) -> Result<(), ReflectError> {
                Err(unsupported("reflect_set_inner", type_name::<Self>()))
            }

            fn reflect_delete_inner(&mut self) -> Result<(), ReflectError> {
                Err(unsupported("reflect_delete_inner", type_name::<Self>()))
            }

            fn reflect_inner_type_info(&self) -> &'static TypeInfo {
                type_info::<T>()
            }
        }
    };
}

/// Pointer-like wrappers are constructible when the inner type is `Default`.
macro_rules! impl_reflect_new_indirection {
    ($t:ty, $ctor:expr) => {
        impl<T: Reflect + Default> ReflectNew for $t {
            fn reflect_new() -> Box<dyn Reflect> {
                Box::new($ctor(T::default()))
            }
        }
    };
}

pub mod r#box;
pub mod mutex;
pub mod ref_cell;
pub mod shared_ptr;
