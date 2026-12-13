// Domain types for walking a parsed JSONPath: the cursor tracking which
// recursive-descent group and which segment within the group is current
// (port of libs/rust/manipulation/src/domain.rs, itself go-json's
// `internal.PathSegmentsIndexes`).

import type { RecursiveDescentSegments } from "@dyn-rt/jsonpath";

/** Position while walking a RecursiveDescentSegments. */
export class PathCursor {
  /** Index of the current recursive-descent group (`..`-separated part). */
  recursive: number;
  /** Index of the current segment within the current group. */
  collection: number;
  /** Index of the last recursive-descent group. */
  lastRecursive: number;

  constructor(recursive: number, collection: number, lastRecursive: number) {
    this.recursive = recursive;
    this.collection = collection;
    this.lastRecursive = lastRecursive;
  }

  /** A cursor starting at the first group / first segment. */
  static start(segmentCount: number): PathCursor {
    return new PathCursor(0, 0, Math.max(0, segmentCount - 1));
  }

  /** Whether the cursor sits on the very last segment of the whole path. */
  isTerminal(groups: RecursiveDescentSegments): boolean {
    return this.collection === (groups.groups[this.recursive]?.segments.length ?? 1) - 1 && this.recursive === this.lastRecursive;
  }

  /** Whether the cursor sits on the last segment of its group (next group begins at a `..` boundary). */
  isGroupEnd(groups: RecursiveDescentSegments): boolean {
    return this.collection === (groups.groups[this.recursive]?.segments.length ?? 1) - 1;
  }

  /** Cursor advanced by one segment within the current group. */
  nextInGroup(): PathCursor {
    return new PathCursor(this.recursive, this.collection + 1, this.lastRecursive);
  }

  /** Cursor moved to the first segment of the next recursive-descent group. */
  nextGroup(): PathCursor {
    return new PathCursor(this.recursive + 1, 0, this.lastRecursive);
  }
}
