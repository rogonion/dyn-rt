//! The path, in one of its grammar forms (RFC 3986 section 3.3, and
//! path-noscheme for relative references, section 4.1) — port of
//! libs/rust/uri/src/domain/path.rs. Segments keep their raw text
//! (pct-encoded intact).
//!
//! TS adaptation: the Rust enum becomes a tagged-union type whose JSON
//! serialization matches the serde derive exactly: tuple variants serialize
//! as `{"Abempty": [...]}` etc., and the unit variant `Empty` serializes as
//! the plain string `"Empty"` — so the TS union includes the literal
//! `"Empty"`.

/** The path, in one of its grammar forms. */
export type Path = { Abempty: string[] } | { Absolute: string[] } | { Rootless: string[] } | { Noscheme: string[] } | "Empty";

/** Renders the path per its form (section 3.3 / 5.3). Port of `Path::to_uri_string`. */
export function pathToUriString(path: Path): string {
  if (path === "Empty") {
    return "";
  }
  if ("Abempty" in path) {
    // path-abempty = *( "/" segment )
    return path.Abempty.map((segment) => `/${segment}`).join("");
  }
  if ("Absolute" in path) {
    // path-absolute = "/" [ segment-nz *( "/" segment ) ] — segments never
    // contain "/", so the joined form needs the leading "/".
    const joined = path.Absolute.join("/");
    return joined.startsWith("/") ? joined : `/${joined}`;
  }
  if ("Rootless" in path) {
    return path.Rootless.join("/");
  }
  return path.Noscheme.join("/");
}
