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

impl Default for NodeId {
    fn default() -> Self {
        NodeId::root()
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

// ---------------------------------------------------------------------------
// RowKey: the row key of a flattened table cell
// ---------------------------------------------------------------------------

/// A row key in a flattened (2D/CSV-like) table: the quoted tree id of the
/// field/group plus the VIEW-only index parts (never stored in the model):
///
/// ```text
/// row_key   := qid view?
/// qid       := "'" depth "." raw_key "'"     // raw_key verbatim; ' escaped as ''
/// view      := ("@" index)? group_seg*       // 0-based header indices
/// group_seg := ("=" | "|") qid "@" index     // innermost group first
/// ```
///
/// e.g. `'1.Name'`, `'1.Skills'@0` (field in separate columns),
/// `'4.latitude'='3.Coords'@0` (field inside a 1-depth group in separate
/// columns), `'4.x'='3.G'@0|='1.Coords'@2` (n-depth group view).
///
/// Only the `qid` parts are model-resident (depth via `group:depth` + the
/// parent-unique key); the `@`/group parts are computed at flatten/view time
/// from the `view:*` props. Escaping is unconditional: `'` → `''` inside every
/// quoted segment, so keys containing quotes or the separator symbols
/// (`@ = | .`) parse unambiguously.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowKey {
    /// The field/group's tree id.
    pub id: NodeId,
    /// Field-in-separate-columns header index (`@i`, 0-based).
    pub field_index: Option<u64>,
    /// Enclosing groups in separate columns, innermost first: `(group id, header index)`.
    pub groups: Vec<(NodeId, u64)>,
}

impl RowKey {
    pub fn new(id: NodeId) -> Self {
        RowKey {
            id,
            field_index: None,
            groups: Vec::new(),
        }
    }

    pub fn with_field_index(id: NodeId, field_index: u64) -> Self {
        RowKey {
            id,
            field_index: Some(field_index),
            groups: Vec::new(),
        }
    }

    /// Parses a row key; `None` when malformed.
    pub fn parse(s: &str) -> Option<RowKey> {
        let bytes = s.as_bytes();
        let mut pos = 0usize;
        let id = parse_qid(s, &mut pos)?;
        let field_index = if bytes.get(pos) == Some(&b'@') {
            pos += 1;
            Some(parse_index(s, &mut pos)?)
        } else {
            None
        };
        let mut groups = Vec::new();
        while let Some(b'=') | Some(b'|') = bytes.get(pos) {
            pos += 1;
            let group_id = parse_qid(s, &mut pos)?;
            if bytes.get(pos) != Some(&b'@') {
                return None;
            }
            pos += 1;
            let index = parse_index(s, &mut pos)?;
            groups.push((group_id, index));
        }
        if pos != bytes.len() {
            return None; // trailing garbage
        }
        Some(RowKey {
            id,
            field_index,
            groups,
        })
    }
}

impl fmt::Display for RowKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", quote_id(&self.id))?;
        if let Some(index) = self.field_index {
            write!(f, "@{index}")?;
        }
        for (i, (group_id, index)) in self.groups.iter().enumerate() {
            let separator = if i == 0 { '=' } else { '|' };
            write!(f, "{separator}{}@{index}", quote_id(group_id))?;
        }
        Ok(())
    }
}

/// Renders a node id as a quoted segment: `'<depth>.<key>'` with `'` → `''`.
fn quote_id(id: &NodeId) -> String {
    format!("'{}.{}'", id.depth, id.key.replace('\'', "''"))
}

/// The char at byte offset `pos`, if any.
fn peek(s: &str, pos: usize) -> Option<char> {
    s.get(pos..).and_then(|rest| rest.chars().next())
}

/// Parses a quoted segment at `pos` (must start with `'`); advances past the
/// closing quote. Unescapes `''` → `'`. Char-based, so non-ASCII keys work.
fn parse_qid(s: &str, pos: &mut usize) -> Option<NodeId> {
    if peek(s, *pos) != Some('\'') {
        return None;
    }
    *pos += 1;
    let mut depth = String::new();
    while let Some(c) = peek(s, *pos) {
        if !c.is_ascii_digit() {
            break;
        }
        depth.push(c);
        *pos += 1;
    }
    if peek(s, *pos) != Some('.') || depth.is_empty() {
        return None;
    }
    *pos += 1;
    let mut key = String::new();
    loop {
        match peek(s, *pos) {
            None => return None, // unterminated quote
            Some('\'') => {
                if peek(s, *pos + 1) == Some('\'') {
                    key.push('\'');
                    *pos += 2;
                } else {
                    *pos += 1;
                    break;
                }
            }
            Some(c) => {
                key.push(c);
                *pos += c.len_utf8();
            }
        }
    }
    if key.is_empty() {
        return None;
    }
    Some(NodeId::new(&key, depth.parse().ok()?))
}

fn parse_index(s: &str, pos: &mut usize) -> Option<u64> {
    let start = *pos;
    while let Some(c) = peek(s, *pos) {
        if !c.is_ascii_digit() {
            break;
        }
        *pos += 1;
    }
    if *pos == start {
        return None;
    }
    s[start..*pos].parse().ok()
}
