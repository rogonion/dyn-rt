# dyn-rt-jupyter-protocol

The Jupyter wire protocol as dyn-rt's runtime substrate (ADR 0018) — blind to
dyn-rt markdown directives, which are interpreted later by the jupyter-server
md-router-kernel over `dyn-rt-comrak-markdown`.

- **Wire types** (`domain`): `Channel` (shell/iopub/stdin/control/heartbeat),
  `Header`, `Envelope` (`header` / `parent_header` / `metadata` / `content` /
  `buffers`), `Message`, and the `msg` type vocabulary at protocol **5.4**.
  `metadata` and `content` are `EntityMap` / `Box<dyn Reflect>` — no JSON type
  in the domain (ADR 0016); JSON (de)serialization is the adapter's job.
- **nbformat v4 notebook** (`domain::Notebook`): a pure-JSON `EntityMap` tree
  (maps, sequences, strings, numbers, bools, null only — enforced by
  construction). The `NotebookCodec` port (`from_json` / `to_json`) is
  implemented by the serde_json adapter behind the `serde-json` feature.
  The server stores and passes notebook documents opaquely; it never
  interprets cells.
- **Kernel input** (`application::parse_execute_request`): since protocol 5.4
  an `execute_request` carries exactly `code`, `cell_id`, and the execution
  flags (`silent`, `store_history`, `allow_stdin`, `stop_on_error`,
  `user_expressions`) — the code string is the only metadata carrier.

## Layout (ADR 0007/0009)

Each layer is split by subdomain — `{domain|application|adapters}/{nbformat|server}`:

```
src/domain/nbformat.rs                  Notebook (pure-JSON EntityMap tree), JsonSeq, NotebookCodec port
src/domain/server.rs                    Channel/Header/Envelope/Message, msg vocabulary, ExecuteRequest, EnvelopeSigner
src/application/nbformat.rs             validate_notebook
src/application/server.rs               parse_execute_request, envelope helpers, UnsignedSigner
src/adapters/nbformat/serde_json.rs     NotebookCodec over serde_json (feature serde-json)
src/error.rs                            JupyterProtocolError (#[non_exhaustive])
tests/                                  mirrors src/ per layer + subdomain; fixtures in libs/testdata/nbformat/
```

## Example

```rust
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, validate_notebook};
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, msg};

let codec = SerdeJsonNotebookCodec;
let text = std::fs::read_to_string("libs/testdata/nbformat/kitchen-sink.ipynb").unwrap();
let notebook = codec.from_json(&text).unwrap();
validate_notebook(&notebook).unwrap();
let back = codec.to_json(&notebook).unwrap();

// what a kernel actually receives for a code cell:
let content = dyn_rt_reflect::entity_map! {
    "code" => "# run\n".to_string(),
    "cell_id" => "code-0002".to_string(),
};
let request = parse_execute_request(&content).unwrap();
assert_eq!(request.code, "# run\n");
assert_eq!(request.cell_id.as_deref(), Some("code-0002"));
assert!(request.store_history); // protocol default
```

Shared fixtures live in `libs/testdata/nbformat/` (used identically by the
TypeScript port for conformance).
