//! The top of the tree: URI-reference = URI / relative-ref (RFC 3986
//! section 4.1), rendered per section 5.3 (component recomposition) — port of
//! libs/rust/uri/src/domain/reference.rs.
//!
//! TS adaptation: the Rust enums/structs become interfaces + a tagged-union
//! type; `Option<T>` fields are `T | null` so `JSON.stringify` matches the
//! serde output in libs/testdata/uri/cases.json (e.g. `{"Absolute": {...}}`,
//! `"query": null`). The `to_uri_string()` methods become the exported
//! `uriToUriString` / `relativeRefToUriString` / `uriReferenceToUriString`
//! functions.

import type { Authority } from "./authority.ts";
import { authorityToUriString } from "./authority.ts";
import type { Path } from "./path.ts";
import { pathToUriString } from "./path.ts";

/** An absolute URI. */
export interface Uri {
  scheme: string;
  authority: Authority | null;
  path: Path;
  query: string | null;
  fragment: string | null;
}

/** A relative reference (section 4.1): relative-part [ "?" query ] [ "#" fragment ]. */
export interface RelativeRef {
  authority: Authority | null;
  path: Path;
  query: string | null;
  fragment: string | null;
}

/** A URI reference (RFC 3986 section 4.1): an absolute URI or a relative reference. */
export type UriReference = { Absolute: Uri } | { Relative: RelativeRef };

/** Renders the absolute URI (section 5.3 recomposition). Port of `Uri::to_uri_string`. */
export function uriToUriString(uri: Uri): string {
  let out = `${uri.scheme}:`;
  if (uri.authority !== null) {
    out += "//";
    out += authorityToUriString(uri.authority);
  }
  out += pathToUriString(uri.path);
  if (uri.query !== null) {
    out += "?";
    out += uri.query;
  }
  if (uri.fragment !== null) {
    out += "#";
    out += uri.fragment;
  }
  return out;
}

/** Renders the relative reference (section 5.3 recomposition). Port of `RelativeRef::to_uri_string`. */
export function relativeRefToUriString(reference: RelativeRef): string {
  let out = "";
  if (reference.authority !== null) {
    out += "//";
    out += authorityToUriString(reference.authority);
  }
  out += pathToUriString(reference.path);
  if (reference.query !== null) {
    out += "?";
    out += reference.query;
  }
  if (reference.fragment !== null) {
    out += "#";
    out += reference.fragment;
  }
  return out;
}

/** Renders the URI reference back to its canonical string form. Port of `UriReference::to_uri_string`. */
export function uriReferenceToUriString(reference: UriReference): string {
  if ("Absolute" in reference) {
    return uriToUriString(reference.Absolute);
  }
  return relativeRefToUriString(reference.Relative);
}
