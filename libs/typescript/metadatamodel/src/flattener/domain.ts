// Flattener subdomain domain (port of libs/rust/metadatamodel/src/flattener/domain.rs):
// the conversion tree (go's `RecursiveIndexTree`) — a node per group/field with
// its column position plus child nodes for nested groups.
//
// The positional 2D table types live in the `rows` subdomain (the flattener
// sinks into a row-map `RowTable`; these are its positional form) —
// re-exported here for flattener callers. The column position type lives in
// the `fieldcolumns` subdomain.

import type { FieldColumnPosition } from "../fieldcolumns/index.ts";

export { RowTable } from "../rows/index.ts";
export type { FlattenedRow, FlattenedTable, Row } from "../rows/index.ts";

/**
 * A node of the conversion tree (go's `RecursiveIndexTree`): the column
 * position of a field, plus child nodes for a nested group.
 */
export interface ConversionNode {
  /**
   * The field/group this node reads. For a group node, `pathKey` is the
   * group's template; for a leaf, the field's (possibly separate-column)
   * position.
   */
  position: FieldColumnPosition;
  /** Child nodes when this node is a nested group. */
  children: ConversionNode[];
}
