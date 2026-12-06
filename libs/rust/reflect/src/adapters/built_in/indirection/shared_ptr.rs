//! Shared-pointer adapters (`Rc<T>`, `Arc<T>`): clone the pointer (share,
//! not deep copy). Invocations of the shared macros in `mod.rs`.

use std::any::{Any, TypeId, type_name};
use std::rc::Rc;
use std::sync::Arc;

use crate::adapters::unsupported;
use crate::domain::{
    Reflect, ReflectIndirection, ReflectKind, ReflectNew, ReflectRef, ReflectRefMut, TypeInfo,
    type_info,
};
use crate::error::ReflectError;

impl_reflect_shared_ptr!(Rc<T>);
impl_reflect_shared_ptr!(Arc<T>);

impl_reflect_new_indirection!(Rc<T>, Rc::new);
impl_reflect_new_indirection!(Arc<T>, Arc::new);
