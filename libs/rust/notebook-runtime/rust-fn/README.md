# dyn-rt-rust-fn

The dyn-rt **rust-fn** backend crate (ADR 0011 amendment 12): the in-program Rust fn execution as its own crate, over notebook-runtime's ports. notebook-runtime stays pure coordination (`locate → dispatch → execute/report`); this crate provides only the fn port implementations:

- `FnLocator` — resolves `{scheme:"fn", fn, args}` references into callable cells.
- `FnKernel` — the `KernelDispatcher` serving the `callable` kind from an fn slug registry; streams handler `outputs` via `execute_events`.
- `FnRuntime` — the convenience bundle (`into_runtime()` → the shared `ComposedNotebookRuntime`).

Register them into the shared default runtime (`ComposedNotebookRuntime::with(fn_locator, fn_kernel)` or `register_locator`/`register_kernel`); the `Handler`/`fn_ref`/`fn_inline` cell-contract vocabulary lives in notebook-runtime and is re-exported here.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
