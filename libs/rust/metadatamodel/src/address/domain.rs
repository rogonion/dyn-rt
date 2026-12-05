//! Node ids — the short unique identification of a field/group: `<depth>.<key>`
//! (e.g. `1.Name`, `1.Details`, `2.Bio`), combining the mandatory
//! `group:depth` with the key that is unique within the parent's
//! `group:fields` object. The root's id is [`ROOT_ID`] (`0.$`).
//!
//! This is the alternative to the long canonical `group:path_key` template for
//! automated tasks (generated SQL, cursor walks, ...): ids are short, and
//! [`super::application`] finds/walks nodes by them.

use std::fmt;

/// The root node's id: `0.$`.
pub const ROOT_ID: &str = "0.$";

/// A field/group node id: `<depth>.<key>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeId {
    pub depth: i64,
    pub key: String,
}

impl NodeId {
    pub fn new(key: &str, depth: i64) -> Self {
        NodeId {
            depth,
            key: key.to_string(),
        }
    }

    /// The root node's id.
    pub fn root() -> Self {
        NodeId::new("$", 0)
    }

    /// Parses `<depth>.<key>` — splits at the FIRST dot, so the key may itself
    /// contain dots (e.g. `2.First.Name` → depth 2, key `First.Name`).
    pub fn parse(id: &str) -> Option<NodeId> {
        let (depth, key) = id.split_once('.')?;
        let depth = depth.parse().ok()?;
        if key.is_empty() {
            return None;
        }
        Some(NodeId::new(key, depth))
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.depth, self.key)
    }
}

/// The id of the field/group named `key` at `depth`.
pub fn field_id(key: &str, depth: i64) -> String {
    NodeId::new(key, depth).to_string()
}
