# ADR 0002 — Hexagonal layering and dependency direction

- Status: accepted
- Date: 2026-11-11

## Context

The reference ports (go-json, js-json, dyn-rt-rs-old-3) mixed parsing,
regexes, and value handling in single packages. We want the Rust port to make
the architecture compiler-enforced rather than convention-enforced, following
`hexagonal-monorepo-showcase`.

## Decision

Layer per bounded context, enforced at crate level:

```
libs/rust/json-domain          std only; Value model, path AST, ports, JsonError
libs/rust/json-application     depends on json-domain only; use cases:
                               parse path, resolve/get/set/delete/for_each, schema ops
libs/rust/json-infra           adapters: serde_json <-> domain Value, regex tokenizer
libs/rust/metadatamodel-*      same three layers, depending on the json layers
```

Rules (mirrored in the root AGENTS.md):

- Third-party crates in domain/application are allowed ONLY when they are
  pure helper libraries that are std-only underneath and run in any program
  and anywhere (e.g. `async-trait` — a desugaring proc-macro, `serde`,
  `regex`). Runtimes, IO and service/connector crates (tokio, DB drivers,
  HTTP clients, …) appear ONLY in `*-infra` crates and `apps/` composition
  roots, behind features (ADR 0003). Amended after the notebook-runtime module: the
  original blanket "serde/regex only in infra" rule was too strict — the
  criterion is what the crate does underneath, not whether it is third-party.
- Ports are traits defined in the domain crate; implementations live outside.
- One base error enum per port per core, `#[non_exhaustive]`, mechanical
  variants only; adapters extend via an `Adapter(Box<dyn Error>)` variant
  (chained through `Error::source()`). Amended from "one closed error enum":
  adapters own their semantic errors and box them into the base enum.
- Core tests are zero-IO: in-memory values only, in-language case tables in
  the module's own `tests/` dir (ADR 0004).

## Consequences

- The path engine and object ops run against the pure domain `Value`, so they
  are testable without serde and reusable by any future adapter.
- Swapping the regex tokenizer or the serde backend is a local change in one
  infra crate behind a port.
