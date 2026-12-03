# Examples — `path-notebook` (Rust)

Module crate: `dyn-rt-path-notebook` (`libs/rust/path-notebook`, ADR 0013, amended by ADR 0018 amendment 3), in the `dyn-rt` facade as feature `path-notebook` (`dyn_rt::path_notebook`). The module is the standard for **path-keyed references**: a `PathRegistry<EntityMap>` whose values are references (`{scheme: "fn", fn, args}` / `{scheme: "cell", notebook?, cell}`), executed as `execute_request` frames through the jupyter-notebook-runtime server to a kernel. Snippets import the module crate directly; the ports' futures are non-`Send` by design, so examples drive them with the std-only `adapters::block_on::block_on`.

## Register references at paths; run the best match

```rust
use std::rc::Rc;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
// setup: a ComposedServer whose provisioner launches an FnKernelBackend with
// "normalize_price" registered via FnRegistry, an InProgramClient::over_server,
// a connected channel, wrapped in ChannelReferenceExecutor (see
// jupyter-notebook-runtime.md for the full pipeline setup)
let executor = Rc::new(ChannelReferenceExecutor::new(channel, ctx));
use dyn_rt_path::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_path_notebook::{ComposedPathNotebookRuntime, PathNotebookRegistry};
use dyn_rt_reflect::entity_map;

let mut nb = ComposedPathNotebookRuntime::new(executor);
nb.register_ref(
    "book-price",
    "$.store.book[*].price",
    entity_map! { "scheme" => "fn".to_string(), "fn" => "normalize_price".to_string() },
    SetMode::FailIfExists,
).unwrap();
// the EXPLICIT default slot — a root `$` pattern is just the least-specific
// pattern, never an implicit default
nb.set_default(entity_map! { "scheme" => "fn".to_string(), "fn" => "normalize_price".to_string() });

// best pattern match for a concrete path wins; run_at executes it as a frame
let path = parse_path(&RegexPathTokenizer, "$.store.book[0].price");
let out = block_on(nb.run_at(&path, Some(&entity_map! { "value" => 5 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(500));

// no pattern match: NotFound without the flag, the default with include_default
let other = parse_path(&RegexPathTokenizer, "$.cart.total");
assert!(block_on(nb.run_at(&other, Some(&entity_map! { "value" => 2 }), false)).is_err());
let out = block_on(nb.run_at(&other, Some(&entity_map! { "value" => 2 }), true)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));
```

## Cell references into a stored hooks notebook

A `{scheme: "cell", notebook, cell}` reference becomes `content.cell_id` on the
`execute_request`; the server locates the cell in the stored notebook document
(`ContentsService` → `cell_by_id`) and attaches its metadata to the execution
context — so a hooks notebook whose cells carry `metadata.dynrt {fn, args}` is
executed cell-by-cell:

```rust
# // (same setup as above; the server stores hooks.ipynb with cell "hook-1"
# //  carrying metadata.dynrt {fn: "normalize_price", args: {value: 9}})
nb.register_ref(
    "hook",
    "$.hooks.validate",
    entity_map! {
        "scheme" => "cell".to_string(),
        "notebook" => "hooks.ipynb".to_string(),
        "cell" => "hook-1".to_string(),
    },
    SetMode::FailIfExists,
).unwrap();
let path = parse_path(&RegexPathTokenizer, "$.hooks.validate");
let out = block_on(nb.run_at(&path, None, false)).unwrap();
assert_eq!(out.get_i64("value"), Some(900)); // the cell's own args ran
```

## Errors and schemes

`run_at` returns `PathNotebookError`: `NotFound` when nothing matches (and no
default was triggered), `UnsupportedScheme` for unknown `scheme` values,
`ExecutionFailed` when the kernel answers an error reply (the `ename`/`evalue`
are included), `Timeout` when the correlated `execute_reply` misses the
deadline.

`references_at(path)` returns ALL matches in score order — that is the try-all
walk order consumers like schema's `try_all` use. `ComposedPathNotebookRuntime::new`
accepts any `ReferenceExecutor`, so each consumer (schema registries, metadatamodel
hooks, UI event handlers) defines its own execution rules — e.g. pointing at a
different kernel through the server's kernel registry.
