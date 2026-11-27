# dyn-rt-notebook-runtime

The dyn-rt **notebook-runtime module** (ADR 0011): the execution runtime for nbformat v4 notebooks over the dynamic layer. A `NotebookRuntime` composes two ports — `Locator` (the notebook store: strict nbformat v4 schema validation at the file boundary, open in memory) and `Kernel` (the executor, and implicitly its own registry) — and executes exactly ONE cell per `run` call: `locate → kernel.prepare(cell) → kernel.execute(cell, ctx)`.

Cells are the execution unit; script cells carry source text for a foreign runtime, callable cells use the notebook-metadata extension (`metadata.dynrt`: `contract`/`fn`/`args`) for same-program execution. The kernel-provided `Context` carries host capabilities, lineage (`dynrt:*` keys) and hooks (`dynrt:hooks`), all adapter-driven; DAG continuation, budgets and streaming are adapter policy underneath the single `execute`. Entities are open, insertion-ordered maps of `Box<dyn Reflect>` (values can be anything reflect-able, including `Native`-wrapped payloads).

Layout: `src/domain/` (entity map, port traits, wire-contract keys, extensible base errors), `src/application/` (`NotebookRuntime`, `execute_cell`), `src/adapters/` organized by port — `locators/` (file-store, fn), `kernels/` (fn), `contexts/` (map, overlay), `runtimes/` (testkit mock, `FnRuntime` bundle) — plus flat helpers (`nbformat`, `hooks`, `keys`, `kind`, `run`, `block_on`).

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
