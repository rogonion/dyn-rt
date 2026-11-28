//! Unknown-kind adapters: types that implement only the base `Reflect` trait
//! and route to `Unknown` — no shape trait forced on them (ADR 0008).

use std::any::{Any, TypeId, type_name};
use std::fmt;
use std::sync::Arc;

use crate::domain::{Reflect, ReflectKind, ReflectRef, ReflectRefMut};
use crate::error::ReflectError;

/// Blanket opaque carrier (ADR 0011): ANY `'static + Send + Sync` value can be
/// held in a reflected tree as `Native` and routes to `Unknown`, without the
/// inner type implementing `Reflect`. The payload is identified by
/// [`Native::type_id`] / `reflect_type_name` (captured at construction — a
/// trait-object reference cannot yield the concrete name) and downcast via
/// [`Native::downcast_ref`]; cloning is a cheap `Arc` clone.
///
/// `reflect_as_any` yields the `Native` wrapper itself (codebase convention);
/// use [`Native::inner`] / [`Native::downcast_ref`] for the payload.
pub struct Native {
    pub payload: Arc<dyn Any + Send + Sync>,
    name: &'static str,
}

impl Native {
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Native {
            payload: Arc::new(value),
            name: type_name::<T>(),
        }
    }

    pub fn from_arc<T: Any + Send + Sync>(value: Arc<T>) -> Self {
        Native {
            payload: value,
            name: type_name::<T>(),
        }
    }

    /// The wrapped payload as `&dyn Any`.
    pub fn inner(&self) -> &dyn Any {
        self.payload.as_ref()
    }

    pub fn type_id(&self) -> TypeId {
        self.payload.as_ref().type_id()
    }

    /// Downcast the payload to `T`, when it is one.
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.payload.as_ref().downcast_ref::<T>()
    }

    /// Whether two `Native`s wrap the same payload allocation.
    pub fn ptr_eq(&self, other: &Native) -> bool {
        Arc::ptr_eq(&self.payload, &other.payload)
    }
}

impl fmt::Debug for Native {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Native({})", self.name)
    }
}

impl Reflect for Native {
    fn reflect_type_name(&self) -> &'static str {
        self.name
    }

    fn reflect_stable_string(&self) -> String {
        crate::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Unknown(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Unknown(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(Native {
            payload: self.payload.clone(),
            name: self.name,
        })
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        // opaque replace semantics: only another Native can be applied
        let source = value
            .reflect_as_any()
            .downcast_ref::<Native>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: "Native".to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        self.payload = source.payload.clone();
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

/// Base-`Reflect`-only impl for an uncovered type: routes to `Unknown`,
/// clones via `Clone`, and rejects `reflect_apply` from other types.
macro_rules! impl_reflect_unknown {
    ($($t:ty => $name:literal),* $(,)?) => {
        $(
            impl Reflect for $t {
                fn reflect_type_name(&self) -> &'static str {
                    $name
                }

                fn reflect_stable_string(&self) -> String {
                    crate::application::stable_string(self)
                }

                fn reflect_ref(&self) -> ReflectRef<'_> {
                    ReflectRef::Unknown(self)
                }

                fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
                    ReflectRefMut::Unknown(self)
                }

                fn reflect_clone(&self) -> Box<dyn Reflect> {
                    Box::new(self.clone())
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
                    ReflectKind::Unknown
                }
            }
        )*
    };
}

// Example of an uncovered-but-representable type:
impl_reflect_unknown!(std::time::Duration => "Duration");
