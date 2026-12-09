# dyn-rt

> Branch note (`jupyter-server`): this branch is a clean slate for the
> jupyter-server runtime — it keeps only the notebook-runtime-independent
> Rust crates (`reflect`, `reflect-derive`, `jsonpath`, `test-support`) plus
> `comrak-markdown`; `schema`, `manipulation`, `metadatamodel`, the facade and
> `libs/schemas` live on `main` and are copied back one at a time. Markdown
> (not the nb format) is extended with dyn-rt directives inside code cells.

dyn-rt is a **dynamic runtime layer over a language's own data types** —
built-in types and user-defined structs/classes alike — explored and
manipulated at any tree depth via JSONPath-style paths, reflection, and
schemas. A metadata-model layer sits on top. There is no built-in JSON value
model: in Rust, JSON values are `serde_json::Value` via reflect's `serde-json`
adapter and dynamic maps are `EntityMap` (ADR 0016, which overrules ADR 0010).

Guided port of the reference implementations in `../go-json`,
`../go-metadatamodel`, `../js-json`, `../js-metadatamodel` — Rust first
(`libs/rust`, `packages/rust`), then a TypeScript mirror (`libs/typescript`,
`packages/typescript`).

Each ecosystem ships ONE package with per-module gating so consumers only
bundle what they use (ADR 0003): the `dyn-rt` crate (cargo features) and the
`@dyn-rt/dyn-rt` npm package (namespace re-exports of pure ESM modules).
See `docs/architecture/ADRs/` for the decisions and
`docs/architecture/descriptions/` for long-form docs (e.g.
[the metadata model and filter query conditions](docs/architecture/descriptions/metadatamodel.md)).

## Modules

| Module             | Rust crate                                  | npm (via `@dyn-rt/dyn-rt`)        | What it does                                                                                                                                                                                                                                 |
| ------------------ | ------------------------------------------- | --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `jsonpath`         | `dyn-rt-jsonpath`                           | `jsonpath`                        | JSONPath parsing/resolution over any reflected tree                                                                                                                                                                                          |
| `reflect`          | `dyn-rt-reflect` (+ `reflect-derive`)       | `reflect`                         | General-purpose runtime reflection over native types (Rust rolls its own; TS uses runtime introspection)                                                                                                                                     |
| `schema`           | `dyn-rt-schema`                             | `schema`                          | Schemas over reflected data: validate + convert                                                                                                                                                                                              |
| `manipulation`     | `dyn-rt-manipulation`                       | `manipulation`                    | `DynObject` entrypoint: get / set / delete / forEach at a JSONPath, deep-equal                                                                                                                                                               |
| `metadatamodel`    | `dyn-rt-metadatamodel`                      | `metadatamodel`                   | The metadata model as an extensible `EntityMap` tree (mandatory `group:depth`, canonical `group:path_key`), with subdomains: core, address, fieldcolumns, database, iter, filter, flattener, unflattener, groupindex, rows                   |
| `notebook-runtime` | `dyn-rt-notebook-runtime` (unpublished yet) | — (TS port planned)               | The execution runtime for nbformat notebooks: one default `DynRtNotebookRuntime` over `SourceService` / `ContentsService` / `KernelDispatcher` ports; adapters incl. `FnBackend` (`dyn-rt-rust-fn`) and `NotebookFileStoreSource` (ADR 0011) |
| `test-support`     | `dyn-rt-test-support` (dev-only)            | `@dyn-rt/test-support` (dev-only) | The data-driven test harness (`TestReport`, `newTestTitle`)                                                                                                                                                                                  |

## Layout

```
libs/       one crate/package per module (ADR 0007): test-support (dev-only),
            jsonpath, reflect, schema, manipulation, metadatamodel, notebook-runtime —
            each with src/{domain, application, adapters} inside
            (metadatamodel: one subdir per subdomain, each domain/application/adapters)
libs/schemas/  language-neutral JSON Schema assets shared by both ports:
            nbformat/v4 (official upstream schema), dynrt/v1 (the dyn-rt notebook
            extension vocabulary: metadata.dynrt, references, descriptors, hooks)
packages/   publishable export entrypoints (one per ecosystem, ADR 0003)
docs/       architecture ADRs + descriptions
misc/       scratch notes
```

This is a library repo — there is no `apps/`; executables/composition roots
live in consuming projects.

## Examples

Runnable per-module examples live in **each module crate's own `README.md`**
(e.g. [`libs/rust/reflect/README.md`](libs/rust/reflect/README.md)) —
organized by layer **domain → adapters → application**, with each section
headed by its `src/` file path (mirroring the tree, the same way `tests/`
mirrors `src/`), a short description of what the file offers, and an executed
example snippet where the file has behavior worth showing.

(The older `docs/examples/` docs are retired — the folder is deleted and every
module's README is its self-contained doc, per ADR 0020.)

Quick taste — TypeScript:

```ts
import { manipulation } from "@dyn-rt/dyn-rt";

const user = { ID: [101], Name: ["Alice"], Address: [{ City: ["Nairobi"] }] };
const obj = manipulation.DynObject.new(user);
obj.get("$.Address[*].City[*]"); // => ["Nairobi"]
obj.set("$.Name[0]", "Alicia"); // => 1
```

Rust:

```rust
use dyn_rt::manipulation::DynObject;
use dyn_rt::reflect::entity_map;

let mut doc = entity_map! { "ID" => vec![101i64] };
let mut obj = DynObject::new(&mut doc);
let found = obj.get("$.ID[0]").unwrap(); // 1 value
```

Runnable Rust tours through the published facade crate:

```sh
cargo run -p dyn-rt --example modules --features metadatamodel   # every module
cargo run -p dyn-rt --example schema_deser --features deser      # json/yaml/toml + convert
```

See [docs/architecture/descriptions/metadatamodel.md](docs/architecture/descriptions/metadatamodel.md)
for a comprehensive nested metadata model (groups, `db:*` column mapping,
cardinality, separate columns) and the full JSON structure of filter
query conditions.

## Commands

Run everything from the repo root directly (no task runner; a nushell-based
task setup is planned later):

```sh
cargo fmt --all                                   # fmt
cargo clippy --workspace --all-targets            # lint (Rust)
pnpm -r lint && pnpm exec prettier --check .      # lint (TS + markdown)
cargo test --workspace && pnpm -r test            # test
cargo build --workspace && pnpm -r build          # build
```

## Third-party licenses

This repository is MIT (see [LICENSE](LICENSE)). Bundled third-party Rust
crates and their licenses:

| Crate  | License      | Used by                  |
| ------ | ------------ | ------------------------ |
| comrak | BSD-2-Clause | `dyn-rt-comrak-markdown` |

BSD-2-Clause requires retaining the copyright notice; comrak's copyright
("Copyright (c) 2017–2025, Comrak contributors") is retained in the crate's
distribution (`cargo vendor` / the registry copy under `~/.cargo`). No
copyleft obligations apply.
