# ADR 0021 — Directives are URI-tagged code fences; the `dynrt://` scheme is one URI among many

## Status

Accepted (implemented in `libs/rust/uri`, `libs/rust/uri-matcher`,
`libs/rust/runtime/md-directive`, branch `jupyter-server`).

## Context

ADR 0019's first `md-router-kernel` generation tagged directives with dot-tags
(`dynrt.rust-fn-kernel.invoke`) in code-fence info strings and HTML comments
(`<!-- dynrt:... -->`). That syntax conflated "who handles this" with "what
this is": the tag was a magic string, escaping was ad hoc, and there was no
place to put structured addressing (query/fragment) or to match patterns
against. Meanwhile the codebase had just grown a full RFC 3986 URI module, and
URIs already have the exact semantics directives need: scheme = vocabulary,
authority = handler domain, path = op, query/fragment = data.

## Decision

1. **A directive is a fenced code block whose info string is
   `<format> <absolute-URI>`** (spaced) or `<format>?<absolute-URI>`
   (url-like). The URI is the request line; the format token is the body's
   content type and is REQUIRED (a directive always has a backing language /
   data-interchange format — toml primary, json/yaml behind features); the
   fenced literal is the optional body (a pure-URI directive has none).
   HTML-comment wrappers are gone entirely.
2. **`dyn-rt-uri`** (`libs/rust/uri`) implements RFC 3986: parse/build a `Uri`
   tree (scheme, authority incl. userinfo/host/port with IPv4/IPv6 literals,
   path, query, fragment) and back, with percent-encode/decode. It is fully
   generic — `dynrt://`, `mailto:`, `https://`, `tel:` are all just URIs.
3. **`dyn-rt-uri-matcher`** (`libs/rust/uri-matcher`) matches a pattern URI
   against concrete URIs: `*`/`**` wildcards in scheme/authority/path
   segments; query and fragment are exact-match data, deliberately NOT
   wildcardable (a requirement in query/fragment belongs in the path).
4. **`dyn-rt-md-directive`** (`libs/rust/runtime/md-directive`) is the generic
   machinery, knowing nothing about `dynrt`: `extract(code) -> Directives`
   (a `Vec<Directive>` with iterator + higher-order `filter`/`map`/`reduce`/
   `find` and a composable `DirectiveQuery` — including code-block format as a
   query dimension), construction of directive code cells, and
   serde-based payload (de)serialization per format token into typed shapes
   (`as<T>()`-style conversion on a directive). Payload formats are gated
   behind cargo features (`toml` default, `json`, `yaml`).
5. Kernels declare the URIs they answer to. The dyn-rt vocabulary uses the
   `dynrt://` scheme (`dynrt://rust-fn-kernel/invoke`,
   `dynrt://jsonpath-router-kernel/lookup`, …), but any absolute URI is a
   valid directive tag — routing decides what to do with it (ADR 0022).

## Consequences

- Directives are self-describing and greppable; escaping is URI-standard
  (percent-encoding), not bespoke.
- The same markdown cell can carry directives for different handlers, and
  pattern matching (`dynrt://rust-fn-kernel/**`) is done by the router against
  the parsed URI, never by string munging.
- The old dot-tag syntax (`md-directive-old`, `md-router-kernel-old`) is
  deleted; tests/fixtures for it are gone too.
