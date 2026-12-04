# dyn-rt-rust-fn

The dyn-rt **rust-fn** backend crate (ADR 0011 amendments 12/15): the in-program RUST fn execution as its own crate, over notebook-runtime's ports. notebook-runtime stays pure coordination (`retrieve → dispatch → execute/report`); this crate provides only the fn port implementations:

- `FnRegistry` (`registry`) — the shared slug → handler registry (`Rc`-shared; registration is a `&self` operation).
- `FnSource` (`source`) — OWNS the fn registry. Resolves `{scheme:"fn", fn, args}` references into callable cells: a slug is looked up in the registry (unknown slug → `SourceError::NotFound`) and the function POINTER is embedded at `metadata.dynrt.handler`; required args ride along at `metadata.dynrt.required_args`. `FnSource: Clone` clones share the registry.
- `FnKernel` (`kernel`) — pure execution: calls the pointer the cell carries (`metadata.dynrt.handler`; a cell without one is `NotFound`), checks required args at execute time (after `run_with_args` merged args), streams handler `outputs` via `execute_events`. Owns no registry.
- `FnBackend` (`runtime`) — the convenience bundle (`into_runtime()` → the shared `ComposedNotebookRuntime`); `register(...)` delegates to the source, `with_capability(...)` to the kernel.

Register the ports into the shared default runtime (`ComposedNotebookRuntime::with(fn_source, fn_kernel)` or `register_source`/`register_kernel`; `SharedSource`/`SharedDispatcher` share one instance across runtimes). The `Handler`/`fn_ref`/`fn_inline` cell-contract vocabulary lives in notebook-runtime and is re-exported here.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
