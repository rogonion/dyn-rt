//! `RefCell<T>` guarded-indirection adapter.

use std::any::{Any, TypeId, type_name};
use std::cell::RefCell;

use crate::adapters::{cloned_t, into_t, unsupported};
use crate::domain::{
    Reflect, ReflectIndirection, ReflectKind, ReflectNew, ReflectRef, ReflectRefMut, TypeInfo,
    type_info,
};
use crate::error::ReflectError;

impl<T: Reflect> Reflect for RefCell<T> {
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
        let inner = self
            .try_borrow()
            .expect("reflect_clone on RefCell requires no active borrow");
        Box::new(RefCell::new(cloned_t::<T>(&*inner)))
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        if value.reflect_as_any().type_id() != TypeId::of::<Self>() {
            return Err(ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<Self>().to_string(),
                source: value.reflect_type_name().to_string(),
            });
        }
        let source = value
            .reflect_as_any()
            .downcast_ref::<RefCell<T>>()
            .expect("type id checked");
        let borrowed = source
            .try_borrow()
            .map_err(|_| ReflectError::InnerBorrowFailed {
                type_name: type_name::<Self>().to_string(),
            })?;
        let cloned = cloned_t::<T>(&*borrowed);
        drop(borrowed);
        *self = RefCell::new(cloned);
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

impl<T: Reflect> ReflectIndirection for RefCell<T> {
    fn reflect_get_inner(&self, callback: &mut dyn FnMut(Result<&dyn Reflect, ReflectError>)) {
        match self.try_borrow() {
            Ok(inner) => callback(Ok(&*inner)),
            Err(_) => callback(Err(ReflectError::InnerBorrowFailed {
                type_name: type_name::<Self>().to_string(),
            })),
        }
    }

    fn reflect_get_inner_mut(
        &mut self,
        callback: &mut dyn FnMut(Result<&mut dyn Reflect, ReflectError>),
    ) {
        match self.try_borrow_mut() {
            Ok(mut inner) => callback(Ok(&mut *inner)),
            Err(_) => callback(Err(ReflectError::InnerBorrowFailed {
                type_name: type_name::<Self>().to_string(),
            })),
        }
    }

    fn reflect_set_inner(&mut self, value: Box<dyn Reflect>) -> Result<(), ReflectError> {
        let value = into_t::<T>(value)?;
        match self.try_borrow_mut() {
            Ok(mut inner) => {
                *inner = value;
                Ok(())
            }
            Err(_) => Err(ReflectError::InnerBorrowFailed {
                type_name: type_name::<Self>().to_string(),
            }),
        }
    }

    fn reflect_delete_inner(&mut self) -> Result<(), ReflectError> {
        Err(unsupported("reflect_delete_inner", type_name::<Self>()))
    }

    fn reflect_inner_type_info(&self) -> &'static TypeInfo {
        type_info::<T>()
    }
}

impl<T: Reflect + Default> ReflectNew for RefCell<T> {
    fn reflect_new() -> Box<dyn Reflect> {
        Box::new(RefCell::new(T::default()))
    }
}
