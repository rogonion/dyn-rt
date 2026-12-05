//! Database subdomain domain: the columns of one database table collection
//! (port of go-metadatamodel/database's `ColumnFields`).

use dyn_rt_reflect::EntityMap;

/// Columns/fields of a particular `db:table_collection_name` at a specific
/// `db:join_depth`, extracted from a metadata model by
/// [`crate::database::application::get_column_fields`].
///
/// The key of each entry is the field's `address::RowKey` (e.g. `'2.Age'`) —
/// the flattened row key, so database columns line up with flattener rows.
/// The SQL column name stays in the field's `db:column_name` prop.
#[derive(Debug, Clone, Default)]
pub struct ColumnFields {
    /// Read order of the column keys (RowKeys).
    pub read_order: Vec<String>,
    /// The field/group props of each column, keyed by RowKey.
    pub fields: Vec<(String, EntityMap)>,
}

impl ColumnFields {
    pub fn new() -> Self {
        Self::default()
    }

    /// The field/group props of the column with this RowKey.
    pub fn get(&self, row_key: &str) -> Option<&EntityMap> {
        self.fields
            .iter()
            .find(|(key, _)| key == row_key)
            .map(|(_, props)| props)
    }
}
