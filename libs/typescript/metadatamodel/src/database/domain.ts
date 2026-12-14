// Database subdomain domain: the columns of one database table collection
// (port of libs/rust/metadatamodel/src/database/domain.rs, itself a port of
// go-metadatamodel/database's `ColumnFields`).
//
// TS adaptation: Rust's `Vec<(String, EntityMap)>` stays an array of
// `[rowKey, props]` tuples (the read order is held separately in `readOrder`,
// and `get` does the same linear search as the Rust original).

import type { EntityMap } from "../core/domain.ts";

/**
 * Columns/fields of a particular `db:table_collection_name` at a specific
 * `db:join_depth`, extracted from a metadata model by `getColumnFields`.
 *
 * The key of each entry is the field's `address::RowKey` (e.g. `'2.Age'`) —
 * the flattened row key, so database columns line up with flattener rows.
 * The SQL column name stays in the field's `db:column_name` prop.
 */
export class ColumnFields {
  /** Read order of the column keys (RowKeys). */
  readOrder: string[];
  /** The field/group props of each column, keyed by RowKey. */
  fields: Array<[string, EntityMap]>;

  constructor() {
    this.readOrder = [];
    this.fields = [];
  }

  static new(): ColumnFields {
    return new ColumnFields();
  }

  /** The field/group props of the column with this RowKey. */
  get(rowKey: string): EntityMap | undefined {
    return this.fields.find(([key]) => key === rowKey)?.[1];
  }
}
