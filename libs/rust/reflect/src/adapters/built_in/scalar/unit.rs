//! The unit scalar `()`: no payload; renders like a JSON null ("null").

use std::any::{Any, type_name};

use crate::domain::{Reflect, ReflectKind, ReflectNew, ReflectRef, ReflectRefMut};
use crate::error::ReflectError;

impl_reflect_scalar!(
    () => "unit", i64: |_| None, f64: |_| None, bool: |_| None, string: |_| Some("null".to_string()),
);

impl_reflect_new_scalar!((),);
