//! `HashMap<K, V>` map adapter (invocations of the shared macros).

use std::any::{Any, TypeId, type_name};

use crate::adapters::{cloned_t, into_t, unsupported};
use crate::domain::{
    Reflect, ReflectKind, ReflectMap, ReflectNew, ReflectRef, ReflectRefMut, TypeInfo, type_info,
};
use crate::error::ReflectError;

impl_reflect_std_map!(std::collections::HashMap<K, V>, Eq + std::hash::Hash);
impl_reflect_new_std_map!(std::collections::HashMap<K, V>, Eq + std::hash::Hash);
