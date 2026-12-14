// Unflattener subdomain domain (port of
// libs/rust/metadatamodel/src/unflattener/domain.rs): the group index tree
// (the model→tree bridge over fieldcolumns) and the single-cell cardinality
// mode. The reusable instance/signature machinery itself lives in the
// `groupindex` subdomain and is re-exported here.

import type { GroupColumnIndexes } from "../fieldcolumns/index.ts";

export { GroupCollection, GroupIndexNode, Signature } from "../groupindex/index.ts";

/**
 * What to do when a `single`-cardinality field's cell holds more than one
 * value (the unflattener respects cardinality: a single value is unwrapped
 * from the cell array).
 *
 * (Rust's `enum SingleCellMode` becomes a const object + string-literal
 * union; `Error` is the default, like Rust's `#[default]`.)
 */
export const SingleCellMode = {
  /** Error out (strict cardinality). */
  Error: "Error",
  /** Take the first value and discard the rest. */
  TakeFirst: "TakeFirst",
} as const;
export type SingleCellMode = (typeof SingleCellMode)[keyof typeof SingleCellMode];

/** The default single-cell mode (`SingleCellMode.Error`, like Rust's
 * `#[default]`). */
export function defaultSingleCellMode(): SingleCellMode {
  return SingleCellMode.Error;
}

/**
 * A node of the group index tree (go's `RecursiveGroupIndexTree`): which
 * columns belong to a group plus its nested group nodes. The runtime instance
 * structures (`GroupIndexNode`, `GroupCollection`, `Signature`) live in the
 * `groupindex` subdomain.
 */
export interface GroupIndexTree {
  /** The group's schema path key. */
  pathKey: string;
  /** The field-name suffix of this group within its parent (empty at root). */
  suffix: string;
  /** Which columns (unskipped current read-order indexes) belong to this group. */
  columnIndexes: GroupColumnIndexes;
  /** Nested group nodes. */
  children: GroupIndexTree[];
}
