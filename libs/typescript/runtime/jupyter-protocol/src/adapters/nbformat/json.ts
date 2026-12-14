// The JSON adapter for the notebook codec, port of
// libs/rust/runtime/jupyter-protocol/src/adapters/nbformat/serde_json.rs
// (which lives behind the `serde-json` feature there; in TS the adapter simply
// uses the native `JSON` global — no external crate, no feature gate needed).
//
// TS adaptation: the Rust adapter converts between the reflect tree and
// `serde_json::Value` shape-by-shape. In TS the notebook tree IS native JSON,
// so `fromJson` is `JSON.parse` + a plain-object root check and `toJson` is
// `JSON.stringify(map, null, 2)` (the 2-space pretty form, matching Rust's
// `to_string_pretty`). Only JSON-representable shapes can cross the boundary
// by construction.

import { asMap } from "@dyn-rt/reflect";
import { Notebook } from "../../domain/nbformat.ts";
import type { NotebookCodec } from "../../domain/nbformat.ts";
import { JupyterProtocolError } from "../../error.ts";

/** The `JSON`-backed notebook codec. */
export class JsonNotebookCodec implements NotebookCodec {
  fromJson(text: string): Notebook {
    let value: unknown;
    try {
      value = JSON.parse(text);
    } catch (err) {
      throw JupyterProtocolError.codec(`invalid JSON: ${errorMessage(err)}`);
    }
    const map = asMap(value);
    if (map === undefined) {
      throw JupyterProtocolError.codec("notebook JSON root is not an object");
    }
    return Notebook.fromMap(map);
  }

  toJson(notebook: Notebook): string {
    try {
      return JSON.stringify(notebook.map(), null, 2);
    } catch (err) {
      // e.g. a BigInt or a circular structure in the tree
      throw JupyterProtocolError.codec(`serialization failed: ${errorMessage(err)}`);
    }
  }
}

/** The message of a thrown value (Rust `{err}` Display of the serde error). */
function errorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}
