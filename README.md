# dyn-rt

**dyn-rt** is about _dynamic data shapes and dynamic compute at runtime_.
Instead of compiling against a fixed schema, a program explores and
manipulates the data it already has — a language's own built-in types and
user-defined structs/classes alike — as one uniform, arbitrarily deep tree:
paths find values, reflection reads and clones them, the metadata model
describes them, all on the fly. On top of that shape layer sits compute at
runtime: documents themselves carry instructions (markdown directives in
code cells) that kernels resolve and execute when the document runs, so data
and behavior travel together.

Rust first, with a TypeScript mirror of the same ideas. The repo is a set of
small library crates/packages; each one is documented by its own README.

## Layout

```
libs/<lang>/<module>/          one crate (Rust) / workspace package (TS) per module
libs/<lang>/runtime/<kernel>/  the jupyter-protocol runtime (server, client, kernels)
packages/<lang>/               publishable façades (TS: @dyn-rt/dyn-rt subpath exports)
libs/testdata/                 shared conformance fixtures consumed by BOTH ports
docs/architecture/             ADRs + descriptions
```

Shape layer: `reflect`, `jsonpath`, `manipulation`, `metadatamodel`, `uri`,
`uri-matcher`, `markdown`. Runtime (ADR 0018+): `jupyter-protocol`,
`jupyter-server`, `jupyter-client`, `md-directive`, `md-uri-router-kernel`,
`fn-kernel`, `key-router-kernel`, `manipulation-kernel`, `stack` (TS also has
`js-eval-kernel`). See `docs/architecture/descriptions/runtime.md`.

## Tasks

Run from the repo root through the nushell wrapper (auto-downloads the pinned
nushell into the gitignored `.nushell/` on first run):

```sh
./taskw check                                  # full sweep: rs + ts test/lint/build/fmt-check
./taskw rs test                                # rust workspace
./taskw ts test                                # all TS packages
./taskw libs/rust/uri test                     # one module (any dir with a tasks.nu)
./taskw libs/typescript/runtime/fn-kernel check # module commands: test|lint|build|fmt|fmt-check|check|publish-dry-run|publish
./taskw rs publish                             # all crates in dependency order (facade dyn-rt last)
./taskw ts publish                             # all npm packages in order (facade @dyn-rt/dyn-rt last)
```

Publishing runs from a clean tree with `CARGO_REGISTRY_TOKEN` / `NPM_TOKEN` in
the environment; `publish-dry-run` variants verify packaging without uploading.

Windows: `.\taskw.ps1 <task>`. Host needs only cargo, node + pnpm.

## TypeScript conventions

The TypeScript sources are **erasable-syntax only** (enforced by
`"erasableSyntaxOnly": true` in `tsconfig.base.json`): no `enum`, no
`namespace`, no constructor parameter properties — only syntax Node's type
stripping can erase, so `node file.ts` executes any source file directly.
Relative imports use `.ts` extensions (`"rewriteRelativeImportExtensions"`
rewrites them to `.js` in the emitted `dist` for publishing).

## Status: v2.0.0 released; v3.0.0 (async-first runtime) staged on `async-ports`

Version 2.0.0 is published: the Rust module crates (`dyn-rt-*`) and facade
(`dyn-rt`) on crates.io, and the npm packages (`@dyn-rt/*` + `@dyn-rt/dyn-rt`)
on the npm registry, released via the subdir-prefixed tags
`packages/rust/v2.0.0` and `packages/typescript/v2.0.0`. The runtime is built
around a jupyter-protocol server whose code cells carry metadata as markdown
directives (ADRs 0018–0024). The v1 schema module is gone (superseded by
ADR 0014/0016).

Version 3.0.0 (branch `async-ports`, next publish) makes the runtime
**async-first** (ADR 0025): every port method that can cross a process/network
boundary is async — Rust `async fn` via `#[async_trait(?Send)]`, TS
`Promise<T>` returns with prefix-`await` call sites — so a local adapter and
a future remote/wire adapter (proxy kernel) share one contract. Executor-free
libraries (tokio stays a dev-dependency for tests/examples only), pure
accessors stay sync, and the in-process adapter names changed
(`InProcessTransport` → `LocalTransport`, `compose_in_process_server` →
`compose_local_server` / `composeLocalServer`). All module crates and facades
are versioned 3.0.0.
