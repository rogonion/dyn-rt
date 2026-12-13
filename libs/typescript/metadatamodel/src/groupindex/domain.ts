// Group-index domain (port of libs/rust/metadatamodel/src/groupindex/domain.rs,
// itself a port of go-metadatamodel/unflattener's index.go, extracted into
// its own subdomain): a node of instances, the collection of a group's
// instances keyed by signature, and the signature generator.

import { stableString } from "@dyn-rt/reflect";
import type { Row } from "../rows/domain.ts";

/**
 * A specific instance of a group element (e.g. "Employee #1") (go's
 * `GroupIndexNode`).
 */
export class GroupIndexNode {
  pathKey: string;
  /** The resolved index of this node in its parent's list. */
  myIndex: number;
  /** Nested group collections, keyed by group suffix. */
  groups: Array<[string, GroupCollection]>;

  constructor(pathKey: string, myIndex: number) {
    this.pathKey = pathKey;
    this.myIndex = myIndex;
    this.groups = [];
  }

  /** Retrieves or creates the child collection for a nested group suffix. */
  getOrCreateGroup(suffix: string): GroupCollection {
    const found = this.groups.find(([s]) => s === suffix);
    if (found !== undefined) return found[1];
    const collection = new GroupCollection();
    this.groups.push([suffix, collection]);
    return collection;
  }
}

/** A "list" of child nodes of one group (go's `GroupCollection`). */
export class GroupCollection {
  /** Counter for the next available index in this list. */
  nextIndex: number;
  /** Instances keyed by signature (insertion-ordered). */
  instances: Array<[string, GroupIndexNode]>;

  constructor() {
    this.nextIndex = 0;
    this.instances = [];
  }

  /**
   * Retrieves or creates the instance for `signature`, returning its index
   * in this list and its node (go's `GetOrCreateInstance`).
   */
  getOrCreateInstance(signature: string, pathKey: string): [number, GroupIndexNode] {
    const found = this.instances.find(([s]) => s === signature);
    if (found !== undefined) {
      return [found[1].myIndex, found[1]];
    }
    const index = this.nextIndex;
    this.nextIndex += 1;
    const node = new GroupIndexNode(pathKey, index);
    this.instances.push([signature, node]);
    return [index, node];
  }
}

/**
 * Generates unique row keys from primary-key columns (go's `Signature`).
 */
export class Signature {
  joinSymbol: string;

  constructor(joinSymbol = "|") {
    this.joinSymbol = joinSymbol;
  }

  static default(): Signature {
    return new Signature("|");
  }

  /**
   * A deterministic key for `row` over the given column KEYS (RowKey
   * strings). Cells are read by key from the row map, rendered with
   * `renderStableString`, and joined with `joinSymbol`; a missing key
   * renders as `nil`.
   */
  generateSignature(row: Row, columns: string[]): string {
    if (columns.length === 0) {
      return "";
    }
    const parts: string[] = [];
    for (const key of columns) {
      if (!Object.prototype.hasOwnProperty.call(row, key)) {
        parts.push("nil");
        continue;
      }
      parts.push(renderStableString(row[key]));
    }
    return parts.join(this.joinSymbol);
  }
}

/**
 * Renders one value as a stable string for signature keys — delegates to
 * the reflect layer's `stableString` (the TS analogue of Rust's
 * `Reflect::reflect_stable_string`: generic recursive renderer; scalars
 * plainly, sequences `[a|b]`, maps `{k:v,...}`, class instances
 * `Name#{field:value,...}`, opaque leaves as their type name).
 */
export function renderStableString(value: unknown): string {
  return stableString(value);
}
