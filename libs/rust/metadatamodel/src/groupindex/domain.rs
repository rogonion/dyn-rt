//! Group-index domain (port of go-metadatamodel/unflattener's index.go,
//! extracted into its own subdomain): a node of instances, the collection
//! of a group's instances keyed by signature, and the signature generator.

use dyn_rt_reflect::{Reflect, ReflectRef};

/// A specific instance of a group element (e.g. "Employee #1") (go's
/// `GroupIndexNode`).
#[derive(Debug, Default)]
pub struct GroupIndexNode {
    pub path_key: String,
    /// The resolved index of this node in its parent's list.
    pub my_index: usize,
    /// Nested group collections, keyed by group suffix.
    pub groups: Vec<(String, GroupCollection)>,
}

impl GroupIndexNode {
    /// Retrieves or creates the child collection for a nested group suffix.
    pub fn get_or_create_group(&mut self, suffix: &str) -> &mut GroupCollection {
        if let Some(position) = self.groups.iter().position(|(s, _)| s == suffix) {
            &mut self.groups[position].1
        } else {
            self.groups
                .push((suffix.to_string(), GroupCollection::default()));
            &mut self.groups.last_mut().unwrap().1
        }
    }
}

/// A "list" of child nodes of one group (go's `GroupCollection`).
#[derive(Debug, Default)]
pub struct GroupCollection {
    /// Counter for the next available index in this list.
    pub next_index: usize,
    /// Instances keyed by signature (insertion-ordered).
    pub instances: Vec<(String, GroupIndexNode)>,
}

impl GroupCollection {
    /// Retrieves or creates the instance for `signature`, returning its node
    /// and its index in this list (go's `GetOrCreateInstance`).
    pub fn get_or_create_instance(
        &mut self,
        signature: &str,
        path_key: &str,
    ) -> (usize, &mut GroupIndexNode) {
        if let Some(position) = self.instances.iter().position(|(s, _)| s == signature) {
            let index = self.instances[position].1.my_index;
            return (index, &mut self.instances[position].1);
        }
        let index = self.next_index;
        self.next_index += 1;
        self.instances.push((
            signature.to_string(),
            GroupIndexNode {
                path_key: path_key.to_string(),
                my_index: index,
                groups: Vec::new(),
            },
        ));
        let last = self.instances.len() - 1;
        (index, &mut self.instances[last].1)
    }
}

/// Generates unique row keys from primary-key columns (go's `Signature`).
#[derive(Debug, Clone)]
pub struct Signature {
    pub join_symbol: char,
}

impl Default for Signature {
    fn default() -> Self {
        Signature { join_symbol: '|' }
    }
}

impl Signature {
    /// A deterministic key for `row` over the given column indexes. Cells are
    /// rendered with [`render_stable_string`] and joined with `join_symbol`.
    pub fn generate_signature(&self, row: &[Box<dyn Reflect>], columns: &[usize]) -> String {
        if columns.is_empty() {
            return String::new();
        }
        let mut parts: Vec<String> = Vec::new();
        for col in columns {
            let Some(cell) = row.get(*col) else {
                parts.push("nil".to_string());
                continue;
            };
            parts.push(render_stable_string(cell.as_ref()));
        }
        parts.join(&self.join_symbol.to_string())
    }
}

/// Renders one reflected value as a stable string for signature keys:
/// indirections and `Option::Some` payloads are unwrapped recursively;
/// `String` renders as-is, `i64`/`f64`/`bool` via `to_string`; a sequence
/// renders as `[a|b|...]`; a map as `{k:v,...}` in iteration order; a struct
/// as `TypeName#{field:v,...}` in field-declaration order; an enum as
/// `Variant(payload)` (or just `Variant`); anything else renders as its
/// `reflect_type_name`.
///
/// NOTE: this is a local stand-in — a future core `Reflect::to_stable_string`
/// method in the reflect crate may replace it (do not edit the reflect crate
/// from here).
pub fn render_stable_string(value: &dyn Reflect) -> String {
    // unwrap indirections (Box/Rc/...) and Option-Some payloads recursively
    let mut current = value;
    loop {
        match current.reflect_ref() {
            ReflectRef::Indirection(indirection) => match indirection.reflect_inner_ref() {
                Some(inner) => current = inner,
                None => break,
            },
            ReflectRef::Enum(enumeration) if enumeration.reflect_active_variant() == "Some" => {
                match enumeration.reflect_active_variant_payload() {
                    Some(payload) => current = payload,
                    None => break,
                }
            }
            _ => break,
        }
    }
    // scalars with a known stable form (check the specific forms before the
    // generic string form, which many scalar adapters also provide)
    if let Some(b) = current.reflect_scalar_bool() {
        return b.to_string();
    }
    if let Some(i) = current.reflect_scalar_i64() {
        return i.to_string();
    }
    if let Some(f) = current.reflect_scalar_f64() {
        return f.to_string();
    }
    if let Some(s) = current.reflect_scalar_string() {
        return s;
    }
    match current.reflect_ref() {
        ReflectRef::Sequence(sequence) => {
            let parts: Vec<String> = (0..sequence.reflect_length())
                .filter_map(|index| sequence.reflect_get(index))
                .map(render_stable_string)
                .collect();
            format!("[{}]", parts.join("|"))
        }
        ReflectRef::Map(map) => {
            let parts: Vec<String> = map
                .reflect_iter()
                .map(|(key, value)| {
                    format!(
                        "{}:{}",
                        render_stable_string(key),
                        render_stable_string(value)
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
                        .map(|value| format!("{}:{}", info.name, render_stable_string(value)))
                })
                .collect();
            format!("{}#{{{}}}", current.reflect_type_name(), parts.join(","))
        }
        ReflectRef::Enum(enumeration) => {
            let variant = enumeration.reflect_active_variant();
            match enumeration.reflect_active_variant_payload() {
                Some(payload) => format!("{variant}({})", render_stable_string(payload)),
                None => variant.to_string(),
            }
        }
        _ => current.reflect_type_name().to_string(),
    }
}
