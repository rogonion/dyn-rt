# Examples — `path-notebook` (Rust)

Module crate: `dyn-rt-path-notebook` (`libs/rust/path-notebook`, ADR 0013), in the `dyn-rt` facade as feature `path-notebook` (`dyn_rt::path_notebook`). The module is the standard for **path-keyed locator references**: a `PathRegistry<EntityMap>` whose values are references (`{scheme, …props, locators?, kernels?}`), executed through a `NotebookRuntime` (ADR 0011). Every snippet below was executed against the current code; the ports' futures are non-`Send` by design, so examples drive them with the std-only `adapters::block_on::block_on`.

## The moving parts

| Piece                                                       | Role                                                                                                                                           |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| reference                                                   | an open `EntityMap`: `scheme` + scheme props (`fn`, `args`, `cell`, …) + OPTIONAL ordered hint arrays `locators` / `kernels` (port `id()`s)    |
| `PathNotebookRegistry`                                      | the PORT (domain): `registry()` + `runtime()` + default use cases `references_at` / `reference_at` / `run_at` — no application layer           |
| `CellRefLocator` (`cell-ref`)                               | serves `cell` (inline cell at the `cell` prop) and delegates `fn` (slug or inline handler); stamps the hints into the cell                     |
| `PolyglotLocator` / `PolyglotKernelDispatcher` (`polyglot`) | route on the hint arrays, then scheme (`descriptor().schemes`), then a default; stamp the resolved ids at `metadata.dynrt.locator` / `.kernel` |
| `ComposedPathNotebookRuntime`                               | the ready-made wiring: registry + `ComposedNotebookRuntime`; `with_fn_kernel` = `cell-ref` locator + polyglot dispatcher over an `FnKernel`    |

A **default is explicit, never a `$` pattern**: `set_default(reference)` sets the default slot; `run_at(path, args, include_default)` triggers it only when no pattern matches. A root-level `$` / `$[*]` entry is just the least specific pattern (ADR 0012).

## Register references at paths and query them

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::notebook_runtime::adapters::runtimes::{FnKernel, fn_ref, handler};
use dyn_rt::notebook_runtime::entity_map;
use dyn_rt::path::{SetMode, parse};
use dyn_rt::path_notebook::{ComposedPathNotebookRuntime, PathNotebookRegistry};

let kernel = FnKernel::new().register(
    "normalize",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let mut nb = ComposedPathNotebookRuntime::with_fn_kernel(kernel);
nb.register_ref("book-price", "$.store.book[*].price", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.register_ref("price-anywhere", "$..price", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.set_default(fn_ref("normalize", entity_map! {})); // the EXPLICIT default slot

// references_at: ALL pattern matches, best score first (wildcard beats descent);
// the default slot is NOT among them
let concrete = parse("$.store.book[0].price");
let names: Vec<String> = nb.references_at(&concrete).iter().map(|(entry, _)| entry.name.clone()).collect();
assert_eq!(names, vec!["book-price", "price-anywhere"]);
assert_eq!(nb.reference_at(&concrete).unwrap().name, "book-price");
```

## `run_at`: execute the best match, args embedded

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::notebook_runtime::adapters::runtimes::{FnKernel, fn_ref, handler};
use dyn_rt::notebook_runtime::entity_map;
use dyn_rt::path::{SetMode, parse};
use dyn_rt::path_notebook::{ComposedPathNotebookRuntime, PathNotebookRegistry};

let kernel = FnKernel::new().register(
    "normalize",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let mut nb = ComposedPathNotebookRuntime::with_fn_kernel(kernel);
nb.register_ref("book-price", "$.store.book[*].price", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.set_default(fn_ref("normalize", entity_map! {}));

// best pattern match runs; args are embedded at cell.metadata.dynrt.args
let out = block_on(nb.run_at(&parse("$.store.book[2].price"), Some(&entity_map! { "value" => 5i64 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(500));

// a path with NO pattern match: the explicit default runs only when asked...
let other = parse("$.cart.total");
let out = block_on(nb.run_at(&other, Some(&entity_map! { "value" => 2i64 }), true)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));
// ...otherwise it is an explicit NotFound (no implicit default from `$`)
let err = block_on(nb.run_at(&other, None, false)).unwrap_err();
assert!(err.to_string().contains("locator: reference not found: $.cart.total"));
```

## Inline handler references (in-program only)

`fn_inline(handler, args)` embeds the function itself in the reference; the `FnKernel` gives it precedence over a registry slug. Never JSON-representable — these references cannot cross a wire boundary.

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::notebook_runtime::adapters::runtimes::{FnKernel, fn_inline, handler};
use dyn_rt::notebook_runtime::entity_map;
use dyn_rt::path::{SetMode, parse};
use dyn_rt::path_notebook::{ComposedPathNotebookRuntime, PathNotebookRegistry};

let mut nb = ComposedPathNotebookRuntime::with_fn_kernel(FnKernel::new());
nb.register_ref(
    "inline",
    "$.inline.x",
    fn_inline(handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("n").unwrap_or(0) + 1 })), entity_map! {}),
    SetMode::FailIfExists,
)
.unwrap();
let out = block_on(nb.run_at(&parse("$.inline.x"), Some(&entity_map! { "n" => 41i64 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(42));
```

## Polyglot routing: hint arrays pick the sub-ports

Register several locators/dispatchers on the polyglot pair; a reference's `locators` hint picks the locator, the cell's `kernels` hint (stamped from the reference) picks the dispatcher at `prepare`, and the resolved ids are stamped on the cell:

```rust
use std::rc::Rc;

use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::notebook_runtime::adapters::keys::REF_KERNELS;
use dyn_rt::notebook_runtime::adapters::runtimes::{FnKernel, fn_ref, handler};
use dyn_rt::notebook_runtime::domain::KernelDispatcher;
use dyn_rt::notebook_runtime::{NotebookRuntime, box_reflect, entity_map, kernel_id_of};
use dyn_rt::path::{SetMode, parse};
use dyn_rt::path_notebook::{
    CELL_REF_ID, CellRefLocator, ComposedPathNotebookRuntime, PathNotebookRegistry, PolyglotKernelDispatcher,
    PolyglotLocator,
};

let main_kernel = FnKernel::new().register(
    "add",
    &["a", "b"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })),
);
let alt_kernel = FnKernel::new().register(
    "mul",
    &["a", "b"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) * args.get_i64("b").unwrap_or(0) })),
);
let locator = PolyglotLocator::new().register(CellRefLocator::new()).with_default(CELL_REF_ID);
let dispatcher = PolyglotKernelDispatcher::new()
    .register(main_kernel) // id "fn"
    .register_shared("fn-alt", Rc::new(alt_kernel)) // same kernel type, different id
    .with_default("fn");
let mut nb = ComposedPathNotebookRuntime::new(locator, dispatcher);

// a reference whose kernels hint names fn-alt routes there
let mut reference = fn_ref("mul", entity_map! { "a" => 3i64, "b" => 4i64 });
reference.insert(REF_KERNELS, box_reflect(vec!["fn-alt".to_string()]));
nb.register_ref("math.mul", "$.math.mul", reference.clone(), SetMode::FailIfExists).unwrap();

// prepare is the cheap check: it resolves and records the kernel id, no execution
let prepared = block_on(nb.runtime().prepare(&reference)).unwrap();
assert_eq!(kernel_id_of(&prepared.cell), Some("fn-alt")); // metadata.dynrt.kernel

let out = block_on(nb.run_at(&parse("$.math.mul"), None, false)).unwrap();
assert_eq!(out.get_i64("value"), Some(12));
```

An unknown `metadata.dynrt.kernel` hint is an explicit `NotFound` (never a silent fallback); unknown entries in the `kernels` hint ARRAY are skipped — hints are ordered preferences, the default serves last.

## Custom ports in a path-notebook

`ComposedPathNotebookRuntime::new(locator, dispatcher)` accepts ANY `Locator` + `KernelDispatcher` — implement the ports as in [jupyter-notebook-runtime.md](jupyter-notebook-runtime.md) (custom store, custom executor, host capabilities via `Context`), register their references at paths, and the same `references_at` / `run_at` use cases work unchanged. Each consumer (schema validator/converter registries, metadatamodel hooks, UI event handlers) defines its own rules for its path-notebook — e.g. mixing callable fns and remotely-fetched script cells — by choosing its own locators/dispatchers.
