// dyn-rt md-directive module (ADR 0018/0019, rewritten), port of
// libs/rust/runtime/md-directive: the generic markdown-directive machinery,
// scheme-agnostic. A code cell is markdown; a fenced block whose info string
// is `<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>`
// (url-like) is a **directive**:
//
// - the URI (parsed by @dyn-rt/uri, RFC 3986) is the request line — scheme +
//   authority + path address the target, `?query` carries params; any scheme
//   works, this module declares none of its own;
// - the format token (code-block type) is the body's content type and is
//   REQUIRED — that is what marks the fence as a directive rather than plain
//   code;
// - the fenced literal is the optional body (`undefined` = pure-URI directive).
//
// - `domain` — the `Directive` interface + `directive()` factory,
//   `parseCodeInfo`, `DirectiveQuery`.
// - `application` — markdown `PostProcessor` extraction and the iterator-first
//   `Directives` collection: `iter()`/`search()`/`by_*` all return lazy
//   generators (iterator helpers `map`/`filter`/`reduce`/`find`/… apply
//   directly).
// - `adapters.serde` — payload (de)serialization of bodies into typed shapes
//   (`cast<T>()`, `directiveFromTyped`, `directivePure`, `DirectiveCell`
//   builder). Each consumer defines its OWN directive shape; this module only
//   provides the machinery.

export * from "./error.ts";
export * from "./domain.ts";
export * from "./application.ts";
export * as adapters from "./adapters/index.ts";

// re-exported so consumers construct directive URIs (uriBuilder) from one place
export * as uri from "@dyn-rt/uri";
