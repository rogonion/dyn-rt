//! Reflect application: thin semantic helpers over the domain traits.
//! Imports domain only — one downcast helper pair per [`ReflectKind`].

use crate::domain::{
    Reflect, ReflectEnum, ReflectIndirection, ReflectKind, ReflectMap, ReflectRef, ReflectRefMut,
    ReflectSequence, ReflectStruct,
};
use crate::error::ReflectError;

/// The kind of a reflectable value.
pub fn kind_of(value: &dyn Reflect) -> ReflectKind {
    value.reflect_ref().kind()
}

/// Renders one reflected value as a STABLE string (the default body of
/// [`Reflect::reflect_stable_string`]; adapters may override for a canonical
/// form). Indirections and `Option::Some` payloads are unwrapped;
/// `String` renders as-is, `i64`/`f64`/`bool` via `to_string`;
/// a sequence renders as `[a|b|...]`; a map as `{k:v,...}` in iteration
/// order; a struct as `TypeName#{field:v,...}` in field-declaration order;
/// an enum as `Variant(payload)` (or bare `Variant`); anything else renders
/// as its `reflect_type_name`. Like `reflect_clone`, the recursion over
/// collection/indirection children goes through each child's OWN
/// [`Reflect::reflect_stable_string`], so an adapter override applies at
/// every depth. Stable for a given value — usable for signatures/keys
/// (e.g. groupindex).
pub fn stable_string(value: &dyn Reflect) -> String {
    // unwrap indirections (Box/Rc/Arc/RefCell/Mutex/...) and Option-Some
    // payloads through the child's own method, so overrides apply here too;
    // empty indirections fall through and render as their type name below
    match value.reflect_ref() {
        ReflectRef::Indirection(indirection) => {
            if let Some(inner) = indirection.reflect_inner_ref() {
                return inner.reflect_stable_string();
            }
            // guard-based wrappers (RefCell/Mutex) can't hand out a plain
            // reference — borrow inside the callback and render through the
            // inner value's own method there
            let mut rendered: Option<String> = None;
            indirection.reflect_get_inner(&mut |result| {
                if let Ok(inner) = result {
                    rendered = Some(inner.reflect_stable_string());
                }
            });
            if let Some(rendered) = rendered {
                return rendered;
            }
        }
        ReflectRef::Enum(enumeration) if enumeration.reflect_active_variant() == "Some" => {
            if let Some(payload) = enumeration.reflect_active_variant_payload() {
                return payload.reflect_stable_string();
            }
        }
        _ => {}
    }
    // scalars with a known stable form (specific forms before the generic
    // string form, which several scalar adapters also provide)
    if let Some(b) = value.reflect_scalar_bool() {
        return b.to_string();
    }
    if let Some(i) = value.reflect_scalar_i64() {
        return i.to_string();
    }
    if let Some(f) = value.reflect_scalar_f64() {
        return f.to_string();
    }
    if let Some(s) = value.reflect_scalar_string() {
        return s;
    }
    match value.reflect_ref() {
        ReflectRef::Sequence(sequence) => {
            let parts: Vec<String> = sequence
                .reflect_iter()
                .map(|item| item.reflect_stable_string())
                .collect();
            format!("[{}]", parts.join("|"))
        }
        ReflectRef::Map(map) => {
            let parts: Vec<String> = map
                .reflect_iter()
                .map(|(key, value)| {
                    format!(
                        "{}:{}",
                        key.reflect_stable_string(),
                        value.reflect_stable_string()
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        ReflectRef::Struct(structure) => {
            // field-declaration order (reflect_field_infos) is stable
            let parts: Vec<String> = structure
                .reflect_field_infos()
                .iter()
                .filter_map(|info| {
                    structure
                        .reflect_field(info.name)
                        .map(|field| format!("{}:{}", info.name, field.reflect_stable_string()))
                })
                .collect();
            format!("{}#{{{}}}", value.reflect_type_name(), parts.join(","))
        }
        ReflectRef::Enum(enumeration) => {
            let variant = enumeration.reflect_active_variant();
            match enumeration.reflect_active_variant_payload() {
                Some(payload) => format!("{variant}({})", payload.reflect_stable_string()),
                None => variant.to_string(),
            }
        }
        _ => value.reflect_type_name().to_string(),
    }
}

/// The children of a container value: map values in key order, or sequence
/// elements in order. Scalars, indirections and unknowns have no children
/// here. Used by recursive-descent traversal.
pub fn children(value: &dyn Reflect) -> Vec<&dyn Reflect> {
    match value.reflect_ref() {
        ReflectRef::Map(map) => map.reflect_iter().map(|(_, v)| v).collect(),
        ReflectRef::Sequence(sequence) => sequence.reflect_iter().collect(),
        _ => Vec::new(),
    }
}

/// Downcast to the scalar view, if the value is one.
pub fn as_scalar(value: &dyn Reflect) -> Option<&dyn Reflect> {
    match value.reflect_ref() {
        ReflectRef::Scalar(scalar) => Some(scalar),
        _ => None,
    }
}

/// Downcast to the scalar view mutably, if the value is one.
pub fn as_scalar_mut(value: &mut dyn Reflect) -> Option<&mut dyn Reflect> {
    match value.reflect_ref_mut() {
        ReflectRefMut::Scalar(scalar) => Some(scalar),
        _ => None,
    }
}

/// Downcast to the sequence shape, if the value is one.
pub fn as_sequence(value: &dyn Reflect) -> Option<&dyn ReflectSequence> {
    match value.reflect_ref() {
        ReflectRef::Sequence(sequence) => Some(sequence),
        _ => None,
    }
}

/// Downcast to the sequence shape mutably, if the value is one.
pub fn as_sequence_mut(value: &mut dyn Reflect) -> Option<&mut dyn ReflectSequence> {
    match value.reflect_ref_mut() {
        ReflectRefMut::Sequence(sequence) => Some(sequence),
        _ => None,
    }
}

/// Downcast to the map shape, if the value is one.
pub fn as_map(value: &dyn Reflect) -> Option<&dyn ReflectMap> {
    match value.reflect_ref() {
        ReflectRef::Map(map) => Some(map),
        _ => None,
    }
}

/// Downcast to the map shape mutably, if the value is one.
pub fn as_map_mut(value: &mut dyn Reflect) -> Option<&mut dyn ReflectMap> {
    match value.reflect_ref_mut() {
        ReflectRefMut::Map(map) => Some(map),
        _ => None,
    }
}

/// Downcast to the struct shape, if the value is one.
pub fn as_struct(value: &dyn Reflect) -> Option<&dyn ReflectStruct> {
    match value.reflect_ref() {
        ReflectRef::Struct(struct_) => Some(struct_),
        _ => None,
    }
}

/// Downcast to the struct shape mutably, if the value is one.
pub fn as_struct_mut(value: &mut dyn Reflect) -> Option<&mut dyn ReflectStruct> {
    match value.reflect_ref_mut() {
        ReflectRefMut::Struct(struct_) => Some(struct_),
        _ => None,
    }
}

/// Downcast to the enum shape, if the value is one.
pub fn as_enum(value: &dyn Reflect) -> Option<&dyn ReflectEnum> {
    match value.reflect_ref() {
        ReflectRef::Enum(enumeration) => Some(enumeration),
        _ => None,
    }
}

/// Downcast to the enum shape mutably, if the value is one.
pub fn as_enum_mut(value: &mut dyn Reflect) -> Option<&mut dyn ReflectEnum> {
    match value.reflect_ref_mut() {
        ReflectRefMut::Enum(enumeration) => Some(enumeration),
        _ => None,
    }
}

/// Downcast to the indirection shape, if the value is one.
pub fn as_indirection(value: &dyn Reflect) -> Option<&dyn ReflectIndirection> {
    match value.reflect_ref() {
        ReflectRef::Indirection(indirection) => Some(indirection),
        _ => None,
    }
}

/// Downcast to the indirection shape mutably, if the value is one.
pub fn as_indirection_mut(value: &mut dyn Reflect) -> Option<&mut dyn ReflectIndirection> {
    match value.reflect_ref_mut() {
        ReflectRefMut::Indirection(indirection) => Some(indirection),
        _ => None,
    }
}

/// Downcast to the unknown view, if the value has no shape trait.
pub fn as_unknown(value: &dyn Reflect) -> Option<&dyn Reflect> {
    match value.reflect_ref() {
        ReflectRef::Unknown(unknown) => Some(unknown),
        _ => None,
    }
}

/// Downcast to the unknown view mutably, if the value has no shape trait.
pub fn as_unknown_mut(value: &mut dyn Reflect) -> Option<&mut dyn Reflect> {
    match value.reflect_ref_mut() {
        ReflectRefMut::Unknown(unknown) => Some(unknown),
        _ => None,
    }
}

/// Scoped read of an indirection, callback-free at the call site.
pub fn reflect_with_inner<R>(
    value: &dyn Reflect,
    on_inner: impl FnOnce(&dyn Reflect) -> R,
) -> Result<R, ReflectError> {
    let type_name = value.reflect_type_name().to_string();
    match value.reflect_ref() {
        ReflectRef::Indirection(indirection) => {
            let mut on_inner = Some(on_inner);
            let mut result: Option<Result<R, ReflectError>> = None;
            indirection.reflect_get_inner(&mut |inner| {
                result = Some(match inner {
                    Ok(inner) => Ok(on_inner.take().expect("callback invoked once")(inner)),
                    Err(error) => Err(error),
                });
            });
            result.unwrap_or_else(|| Err(ReflectError::InnerNotProvided { type_name }))
        }
        _ => Err(ReflectError::UnsupportedOperation {
            operation: "reflect_with_inner",
            type_name,
        }),
    }
}

/// Scoped mutable access to an indirection, callback-free at the call site.
pub fn reflect_with_inner_mut<R>(
    value: &mut dyn Reflect,
    on_inner: impl FnOnce(&mut dyn Reflect) -> R,
) -> Result<R, ReflectError> {
    let type_name = value.reflect_type_name().to_string();
    match value.reflect_ref_mut() {
        ReflectRefMut::Indirection(indirection) => {
            let mut on_inner = Some(on_inner);
            let mut result: Option<Result<R, ReflectError>> = None;
            indirection.reflect_get_inner_mut(&mut |inner| {
                result = Some(match inner {
                    Ok(inner) => Ok(on_inner.take().expect("callback invoked once")(inner)),
                    Err(error) => Err(error),
                });
            });
            result.unwrap_or_else(|| Err(ReflectError::InnerNotProvided { type_name }))
        }
        _ => Err(ReflectError::UnsupportedOperation {
            operation: "reflect_with_inner_mut",
            type_name,
        }),
    }
}
