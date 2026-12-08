# dyn-rt-md-directive-old (quarantined predecessor of `dyn-rt-md-directive`)

The generic **dyn-rt markdown-directive machinery** (ADR 0018/0019), shared by the runtime kernels (md-router-kernel, rust-fn-kernel, reference-router-kernel, …). The Jupyter protocol passes a kernel only `code` + `cell_id` + flags — never cell metadata — so for dyn-rt **the code string is the metadata carrier**: code cells are markdown, and a fenced block whose info string carries a URI-like tag is a _directive_. The nbformat (`.ipynb`) is never extended, so any standard jupyter client can drive these notebooks unchanged.

This crate knows **nothing about any specific kernel's directive** — each kernel defines its own payload shape (e.g. md-router-kernel's `DirectiveKernelRequest`); md-directives only provides the machinery: the tag grammar, extraction into a stateful manager, and serde (de)serialization of payloads into typed shapes.

## Directive syntax

````text
```toml dynrt.md-router-kernel.config?op=run
name = "rust-fn"
```

```json?dynrt=jsonpath-reference-provider.lookup
{"key": "$.refs.add"}
```
````

- The info string tags a fence: spaced ` ```toml dynrt.<key> ` or url-like ` ```toml?dynrt=<key> `.
- The **code-block type token is REQUIRED** and free-form — it is the directive's backing language / data-interchange format (`toml`/`json`/`yaml` usual, but `rust`, `nuon`, … are equally valid) and doubles as a search dimension (`by_format("toml")`). A bare ` ```dynrt.x ` fence with no type token is _not_ a directive.
- The key after the marker is URI-like: dots belong to the **domain** (`md-router-kernel.config`), slashes introduce the **path** (`rust-fn-kernel.invoke/run`), `?` starts the **query** (search params `?op=run&mode=debug`).
- Plain fences are ordinary code. `<!--dynrt-directive-->` HTML comments are optional annotations; the info-string tags are the true determiners.

## Layers

- `src/domain.rs` — `DirectiveKey` (domain/path/query, parse + canonical re-render), `Directive` (`key` + `format` + `value`, `to_fence` / `to_fence_url`), `DirectiveQuery` (composable structured query), `parse_code_info`.
- `src/application.rs` — comrak `PostProcessor` extraction (`extract_directives`, `with_parsed_directives`) and the stateful **`DirectiveManager`**: parse once, query many — `get(domain)`, `by_domain_prefix`, `by_path`, `by_query`, `by_format`, `search(&DirectiveQuery)`, `iter()`; HOFs (`filter`/`map`/`reduce`/`find`/`count`/`next`) come from `Iterator`. `Directive::as_reflect()` parses the payload as its declared format via reflect's deser helpers (features `toml`/`yaml`/`json`).
- `src/adapters/directive_serde.rs` — serde (de)serialization of payloads into typed shapes (format crates imported only here, behind features, ADR 0002/0003): `DirectiveExt::cast::<T>()` (payload → typed struct; `as` is a keyword, so `cast`), `Directive::from_typed(key, format, &instance)`, `to_payload` / `from_payload`, `fence_of` / `fence_url_of`, `extract_first::<T>(&manager, domain)`, and the **`DirectiveCell`** builder (`add` / `add_raw` / `to_markdown`) that composes directives into a whole code-cell markdown. Round-trip: `DirectiveCell → to_markdown → DirectiveManager::from_code → directive.cast::<T>()`.

## Example

```rust
use dyn_rt_md_directives::adapters::directive_serde::{DirectiveCell, DirectiveExt};
use dyn_rt_md_directives::application::DirectiveManager;
use dyn_rt_md_directives::domain::DirectiveKey;

// build a code cell out of typed directives
let cell = DirectiveCell::new()
    .add(DirectiveKey::parse("md-router-kernel.config").unwrap(), "toml", &my_config)?
    .add_raw(DirectiveKey::parse("rust-fn-kernel.invoke").unwrap(), "toml", "fn_name = \"compute\"\n");
let markdown = cell.to_markdown();

// parse it back and query
let manager = DirectiveManager::from_code(&markdown)?;
let config: MyConfig = manager.get("md-router-kernel.config").unwrap().cast()?;
let toml_only: Vec<_> = manager.by_format("toml").collect();
```

## Features

- `toml` (default), `json`, `yaml` — payload formats for the serde adapter and `as_reflect()`. The info-string format token itself is not locked to this list.
