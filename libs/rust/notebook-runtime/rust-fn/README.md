# dyn-rt-rust-fn

The dyn-rt **rust-fn** backend crate (ADR 0011 amendments 12/15/19): the in-program RUST fn execution as its own crate, over notebook-runtime's ports. notebook-runtime stays pure coordination (`retrieve → dispatch → execute/report`) with its default registries; this crate provides ONLY LEAF port adapters — no registry, no router, no runtime of its own:

- `FnRegistry` (`registry`) — the shared slug → handler registry (`Rc`-shared; registration is a `&self` operation).
- `FnSource` (`source`) — a `SourceService` (leaf). OWNS the fn registry. Resolves `{scheme:"fn", fn, args}` references into callable cells: a slug is looked up in the registry (unknown slug → `SourceError::NotFound`) and the function POINTER is embedded at `metadata.dynrt.handler`; required args ride along at `metadata.dynrt.required_args`. `FnSource: Clone` clones share the registry.
- `FnKernel` (`kernel`) — a `Kernel` (leaf executor, amendment 19). Pure execution: calls the pointer the cell carries (`metadata.dynrt.handler`; a cell without one is `NotFound`), checks required args at execute time (after `run_with_args` merged args), streams handler `outputs` via `execute_events`. Owns no registry.
- `FnBackend` (`backend`) — the convenience bundle (`into_runtime()` → the shared `DynRtNotebookRuntime` with the fn source registered as BOTH default source and default contents, and the fn kernel as default kernel); `register(...)` delegates to the source, `with_capability(...)` to the kernel.
- `FnSource` as a `ContentsService` (`contents`, ADR 0011 amendment 18) — the slug registry is content: `save({fn: slug}, cell)` registers the cell-carried handler (`metadata.dynrt.handler` + `required_args`), `delete({fn: slug})` unregisters, `list()` enumerates `{fn: slug}` references, `retrieve` proxies to the `SourceService` impl. `FnRegistry` gained `remove(slug)` / `slugs()` for this.

Register the leaf ports into the shared default runtime's registries (`DynRtNotebookRuntime::with(fn_source, fn_kernel)` or `with_contents(fn_source, source_clone, fn_kernel)`, or `register_source`/`register_contents`/`register_kernel`; `SharedSource`/`SharedKernel` share one instance across registries). The `Handler`/`fn_ref`/`fn_inline` cell-contract vocabulary lives in notebook-runtime and is re-exported here.

## Example — the one default runtime coordinates

rust-fn ships only the leaf adapters; the ONE default `DynRtNotebookRuntime` does the `retrieve → dispatch → execute` coordination. (`FnBackend::into_runtime()` is the shortcut for exactly this wiring.)

```rust
use std::rc::Rc;
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{DynRtNotebookRuntime, fn_ref, handler};
use dyn_rt_notebook_runtime::{NotebookRuntime, entity_map};
use dyn_rt_rust_fn::{FnKernel, FnSource};

// wrap each leaf port in an Rc ONCE: all three registries register Rc handles,
// so registration clones are O(1) handle bumps — never deep clones — and you
// keep a usable handle to the port afterwards
let source = Rc::new(FnSource::new().register("add", &["a", "b"], handler(|_ctx, args| {
    Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
})));
let runtime = DynRtNotebookRuntime::new();
runtime.sources().register_default(source.clone()); // Rc<FnSource> -> Rc<dyn SourceService>
runtime.contents_registry().register_default(source.clone()); // same instance also as contents
runtime.kernels().register_default(Rc::new(FnKernel::new()));
// (DynRtNotebookRuntime::with_contents(…) / FnBackend::into_runtime() are the
//  consuming shortcuts for the same wiring)

let result = block_on(runtime.run(&fn_ref("add", entity_map! { "a" => 1i64, "b" => 2i64 }))).unwrap();
assert_eq!(result.get_i64("value"), Some(3));

// the runtime holds only handle clones, so the kept Rc still registers into the
// SAME shared registry — a function can be added AFTER the source is in the runtime:
source.registry().register("mul", &["a", "b"], handler(|_ctx, args| {
    Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) * args.get_i64("b").unwrap_or(0) })
}));
let result = block_on(runtime.run(&fn_ref("mul", entity_map! { "a" => 3i64, "b" => 4i64 }))).unwrap();
assert_eq!(result.get_i64("value"), Some(12));
// (equivalently through the contents port: runtime.contents().save({fn: "sub"}, cell)
//  registers the cell-carried handler; delete({fn: …}) unregisters; list() enumerates)
```

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
