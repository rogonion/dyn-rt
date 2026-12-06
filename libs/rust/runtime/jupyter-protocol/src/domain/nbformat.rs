//! jupyter-protocol domain, nbformat side (ADR 0018): the nbformat v4 notebook
//! document as a pure-JSON `EntityMap` tree — [`Notebook`] with well-known-key
//! accessors, [`JsonSeq`] for arrays (element-wise cloneable, unlike
//! `Vec<Box<dyn Reflect>>`) — and the [`NotebookCodec`] port (from_json /
//! to_json; the serde_json adapter implements it behind `serde-json`).

use std::any::type_name;
use std::fmt;

use dyn_rt_reflect::{
    EntityMap, Reflect, ReflectError, ReflectKind, ReflectRef, ReflectRefMut, ReflectSequence,
    TypeInfo, type_info,
};

use crate::error::JupyterProtocolError;
// ---------------------------------------------------------------------------
// nbformat v4: the notebook document as a pure-JSON EntityMap tree
// ---------------------------------------------------------------------------

/// Well-known nbformat keys.
pub mod nb {
    pub const CELLS: &str = "cells";
    pub const METADATA: &str = "metadata";
    pub const NBFORMAT: &str = "nbformat";
    pub const NBFORMAT_MINOR: &str = "nbformat_minor";
    // cell keys
    pub const CELL_ID: &str = "id";
    pub const CELL_TYPE: &str = "cell_type";
    pub const SOURCE: &str = "source";
    pub const OUTPUTS: &str = "outputs";
    pub const EXECUTION_COUNT: &str = "execution_count";
    // cell_type values
    pub const CODE: &str = "code";
    pub const MARKDOWN: &str = "markdown";
    pub const RAW: &str = "raw";
}

/// A notebook document: a pure-JSON `EntityMap` tree in nbformat v4 shape
/// (maps, sequences, strings, numbers, bools, null only — enforced by
/// construction through [`NotebookCodec::from_json`]). The server treats the
/// notebook opaquely; it never interprets cells.
#[derive(Debug, Clone)]
pub struct Notebook {
    map: EntityMap,
}

impl Notebook {
    /// Wraps an already-built map (the caller guarantees the nbformat shape;
    /// use [`crate::application::validate_notebook`] to check).
    pub fn from_map(map: EntityMap) -> Self {
        Notebook { map }
    }

    /// The underlying map.
    pub fn map(&self) -> &EntityMap {
        &self.map
    }

    /// Consumes into the underlying map.
    pub fn into_map(self) -> EntityMap {
        self.map
    }

    /// `nbformat` (major version, must be 4 when present).
    pub fn nbformat(&self) -> Option<i64> {
        self.map.get_i64(nb::NBFORMAT)
    }

    /// `nbformat_minor`.
    pub fn nbformat_minor(&self) -> Option<i64> {
        self.map.get_i64(nb::NBFORMAT_MINOR)
    }

    /// The notebook-level `metadata` map, if present.
    pub fn metadata(&self) -> Option<&EntityMap> {
        self.map
            .get(nb::METADATA)
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>())
    }

    /// The `cells` sequence as cell maps, if present and well-shaped.
    pub fn cells(&self) -> Option<Vec<&EntityMap>> {
        let cells = self.map.get(nb::CELLS)?;
        let seq = dyn_rt_reflect::as_sequence(cells)?;
        let mut out = Vec::with_capacity(seq.reflect_length());
        for item in seq.reflect_iter() {
            out.push(item.reflect_as_any().downcast_ref::<EntityMap>()?);
        }
        Some(out)
    }

    /// Number of cells (0 when the `cells` key is absent or not a sequence).
    pub fn cell_count(&self) -> usize {
        self.cells().map(|c| c.len()).unwrap_or(0)
    }

    /// The i-th cell map.
    pub fn cell(&self, index: usize) -> Option<&EntityMap> {
        self.cells().and_then(|c| c.get(index).copied())
    }
}

/// A JSON array as a reflect sequence of boxed values — part of the pure-JSON
/// tree vocabulary next to [`EntityMap`]. Unlike `Vec<Box<dyn Reflect>>`
/// (whose `reflect_clone` would need a concrete element type to downcast to),
/// `JsonSeq` clones element-wise, so pure-JSON trees are always cloneable.
#[derive(Default)]
pub struct JsonSeq(pub Vec<Box<dyn Reflect>>);

impl JsonSeq {
    /// An empty array.
    pub fn new() -> Self {
        JsonSeq(Vec::new())
    }

    /// Appends an element.
    pub fn push(&mut self, value: Box<dyn Reflect>) {
        self.0.push(value);
    }

    /// The element at `index`.
    pub fn get(&self, index: usize) -> Option<&dyn Reflect> {
        self.0.get(index).map(|v| v.as_ref())
    }

    /// Number of elements.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the array is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Iterates the elements.
    pub fn iter(&self) -> impl Iterator<Item = &dyn Reflect> {
        self.0.iter().map(|v| v.as_ref())
    }

    /// Consumes into the element vec.
    pub fn into_vec(self) -> Vec<Box<dyn Reflect>> {
        self.0
    }
}

impl Clone for JsonSeq {
    fn clone(&self) -> Self {
        JsonSeq(self.0.iter().map(|v| v.reflect_clone()).collect())
    }
}

impl fmt::Debug for JsonSeq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|v| v.reflect_type_name()))
            .finish()
    }
}

impl Reflect for JsonSeq {
    fn reflect_type_name(&self) -> &'static str {
        "dyn_rt_jupyter_protocol::JsonSeq"
    }

    fn reflect_stable_string(&self) -> String {
        dyn_rt_reflect::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Sequence(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Sequence(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(self.clone())
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<JsonSeq>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<JsonSeq>().to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        self.0 = source.0.iter().map(|v| v.reflect_clone()).collect();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Sequence
    }
}

impl ReflectSequence for JsonSeq {
    fn reflect_get(&self, index: usize) -> Option<&dyn Reflect> {
        self.get(index)
    }

    fn reflect_length(&self) -> usize {
        self.len()
    }

    fn reflect_set_index(
        &mut self,
        index: usize,
        value: Box<dyn Reflect>,
    ) -> Result<(), ReflectError> {
        match self.0.get_mut(index) {
            Some(slot) => {
                *slot = value;
                Ok(())
            }
            None => Err(ReflectError::IndexOutOfBounds {
                index,
                length: self.0.len(),
                type_name: type_name::<JsonSeq>().to_string(),
            }),
        }
    }

    fn reflect_push(&mut self, value: Box<dyn Reflect>) -> Result<(), ReflectError> {
        self.push(value);
        Ok(())
    }

    fn reflect_delete_index(&mut self, index: usize) -> Result<(), ReflectError> {
        if index >= self.0.len() {
            return Err(ReflectError::IndexOutOfBounds {
                index,
                length: self.0.len(),
                type_name: type_name::<JsonSeq>().to_string(),
            });
        }
        self.0.remove(index);
        Ok(())
    }

    fn reflect_iter<'a>(&'a self) -> Box<dyn Iterator<Item = &'a dyn Reflect> + 'a> {
        Box::new(self.iter())
    }

    fn reflect_element_type_info(&self) -> &'static TypeInfo {
        type_info::<Box<dyn Reflect>>()
    }
}
// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/// PORT: notebook document <-> JSON text (nbformat `.ipynb` files). The domain
/// type is the pure-JSON `EntityMap` tree; the adapter owns the actual JSON
/// representation (serde_json behind the `serde-json` feature).
pub trait NotebookCodec {
    /// Parses `.ipynb` JSON text into a [`Notebook`] (pure-JSON tree only).
    // `from_*` on &self is deliberate: this is a codec instance method, not a
    // From-style constructor (user-named API).
    #[allow(clippy::wrong_self_convention)]
    fn from_json(&self, text: &str) -> Result<Notebook, JupyterProtocolError>;

    /// Serializes a [`Notebook`] back to `.ipynb` JSON text.
    fn to_json(&self, notebook: &Notebook) -> Result<String, JupyterProtocolError>;
}
