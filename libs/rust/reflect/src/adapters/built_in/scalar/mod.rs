//! Scalar adapters: the primitive types + unit. The declarative macros are
//! the sanctioned deduplication here (ADR 0005); invocations live in the
//! per-type files. All listed types are `Clone`.

macro_rules! impl_reflect_scalar {
    ($($t:ty => $name:literal, i64: $i64:expr, f64: $f64:expr, bool: $bool:expr, string: $string:expr),* $(,)?) => {
        $(
            impl Reflect for $t {
                fn reflect_type_name(&self) -> &'static str {
                    $name
                }

                fn reflect_stable_string(&self) -> String {
                    crate::application::stable_string(self)
                }

                fn reflect_ref(&self) -> ReflectRef<'_> {
                    ReflectRef::Scalar(self)
                }

                fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
                    ReflectRefMut::Scalar(self)
                }

                fn reflect_clone(&self) -> Box<dyn Reflect> {
                    Box::new(self.clone())
                }

                fn reflect_zero(&self) -> Option<Box<dyn Reflect>> {
                    Some(Box::new(<$t as Default>::default()))
                }

                fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
                    let source = value.reflect_as_any().downcast_ref::<$t>().ok_or_else(|| {
                        ReflectError::ShapeMismatch {
                            operation: "reflect_apply",
                            target: type_name::<$t>().to_string(),
                            source: value.reflect_type_name().to_string(),
                        }
                    })?;
                    *self = source.clone();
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
                    ReflectKind::Scalar
                }

                fn reflect_scalar_i64(&self) -> Option<i64> {
                    let f: fn(&$t) -> Option<i64> = $i64;
                    f(self)
                }

                fn reflect_scalar_f64(&self) -> Option<f64> {
                    let f: fn(&$t) -> Option<f64> = $f64;
                    f(self)
                }

                fn reflect_scalar_bool(&self) -> Option<bool> {
                    let f: fn(&$t) -> Option<bool> = $bool;
                    f(self)
                }

                fn reflect_scalar_string(&self) -> Option<String> {
                    let f: fn(&$t) -> Option<String> = $string;
                    f(self)
                }
            }
        )*
    };
}
/// Scalars are constructible via their `Default` (zero value).
macro_rules! impl_reflect_new_scalar {
    ($($t:ty),* $(,)?) => {
        $(
            impl ReflectNew for $t {
                fn reflect_new() -> Box<dyn Reflect> {
                    Box::new(<$t>::default())
                }
            }
        )*
    };
}

pub mod primitives;
pub mod unit;
