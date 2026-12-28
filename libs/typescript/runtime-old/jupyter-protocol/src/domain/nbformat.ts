// jupyter-protocol domain, nbformat side (ADR 0018), port of
// libs/rust/runtime/jupyter-protocol/src/domain/nbformat.rs: the nbformat v4
// notebook document as a pure-JSON tree — [`Notebook`] with well-known-key
// accessors and the [`NotebookCodec`] port.
//
// TS adaptation: the Rust reflect tree collapses to native JSON values — a
// plain object IS the `EntityMap` (see @dyn-rt/reflect's `asMap`), arrays are
// arrays, so no wrapper types are needed anywhere in the tree.

import { asMap, asSequence, scalarNumber } from "@dyn-rt/reflect";

/**
 * The TS `EntityMap`: a plain object with string keys (the reflect `Map` kind).
 * In TS this is just `Record<string, unknown>` — a plain object IS the map.
 */
export type EntityMap = Record<string, unknown>;

/**
 * A JSON array in the pure-JSON tree vocabulary (port of Rust's `JsonSeq`).
 * In TS this is simply `unknown[]`: native arrays already clone element-wise
 * (via `reflectClone`), which is the only reason the Rust `JsonSeq` wrapper
 * exists (a `Vec<Box<dyn Reflect>>` cannot `reflect_clone` without a concrete
 * element type to downcast to). That reason does not apply in TS, so `JsonSeq`
 * is a type alias for the native array.
 */
export type JsonSeq = unknown[];

// ---------------------------------------------------------------------------
// nbformat v4: the notebook document as a pure-JSON tree
// ---------------------------------------------------------------------------

/** Well-known nbformat keys. */
export const nb = {
  CELLS: "cells",
  METADATA: "metadata",
  NBFORMAT: "nbformat",
  NBFORMAT_MINOR: "nbformat_minor",
  // cell keys
  CELL_ID: "id",
  CELL_TYPE: "cell_type",
  SOURCE: "source",
  OUTPUTS: "outputs",
  EXECUTION_COUNT: "execution_count",
  // cell_type values
  CODE: "code",
  MARKDOWN: "markdown",
  RAW: "raw",
} as const;

/**
 * A notebook document: a pure-JSON tree in nbformat v4 shape (maps, arrays,
 * strings, numbers, bools, null only — enforced by construction through
 * [`NotebookCodec.fromJson`]). The server treats the notebook opaquely; it
 * never interprets cells.
 */
export class Notebook {
  private readonly inner: EntityMap;

  private constructor(map: EntityMap) {
    this.inner = map;
  }

  /// Wraps an already-built map (the caller guarantees the nbformat shape;
  /// use `validateNotebook` from the application layer to check).
  static fromMap(map: EntityMap): Notebook {
    return new Notebook(map);
  }

  /** The underlying map. */
  map(): EntityMap {
    return this.inner;
  }

  /** Consumes into the underlying map. */
  intoMap(): EntityMap {
    return this.inner;
  }

  /**
   * `nbformat` (major version, must be 4 when present). Mirrors Rust's
   * `EntityMap::get_i64`: only integer numbers count (serde_json parses
   * non-integers as f64, whose `reflect_scalar_i64` is `None`).
   */
  nbformat(): number | undefined {
    return i64Of(this.inner[nb.NBFORMAT]);
  }

  /** `nbformat_minor`. */
  nbformatMinor(): number | undefined {
    return i64Of(this.inner[nb.NBFORMAT_MINOR]);
  }

  /** The notebook-level `metadata` map, if present and a map. */
  metadata(): EntityMap | undefined {
    return asMap(this.inner[nb.METADATA]);
  }

  /**
   * The `cells` array as cell maps, if present and well-shaped (`undefined`
   * when the key is absent, not an array, or any element is not a map —
   * mirroring the Rust `?` on the per-element downcast).
   */
  cells(): EntityMap[] | undefined {
    const seq = asSequence(this.inner[nb.CELLS]);
    if (seq === undefined) return undefined;
    const out: EntityMap[] = [];
    for (const item of seq) {
      const cell = asMap(item);
      if (cell === undefined) return undefined;
      out.push(cell);
    }
    return out;
  }

  /** Number of cells (0 when the `cells` key is absent or not an array). */
  cellCount(): number {
    return this.cells()?.length ?? 0;
  }

  /** The i-th cell map (`undefined` when out of range). */
  cell(index: number): EntityMap | undefined {
    return this.cells()?.[index];
  }
}

/** Rust `get_i64` semantics over a JSON number: integers only, else `undefined`. */
function i64Of(value: unknown): number | undefined {
  const n = scalarNumber(value);
  if (n === undefined || !Number.isInteger(n)) return undefined;
  return n;
}

// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/**
 * PORT: notebook document <-> JSON text (nbformat `.ipynb` files). The domain
 * type is the pure-JSON tree; the adapter owns the actual JSON representation
 * (see `adapters/nbformat/json.ts`). Throws [`JupyterProtocolError`] on failure
 * (Rust `Result`).
 */
export interface NotebookCodec {
  /** Parses `.ipynb` JSON text into a [`Notebook`] (pure-JSON tree only). */
  fromJson(text: string): Notebook;

  /** Serializes a [`Notebook`] back to `.ipynb` JSON text. */
  toJson(notebook: Notebook): string;
}
