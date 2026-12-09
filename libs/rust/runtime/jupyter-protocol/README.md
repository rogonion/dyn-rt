# dyn-rt-jupyter-protocol

Jupyter wire protocol 5.4 types + the nbformat notebook document — the agnostic
protocol layer of the runtime (ADR 0018). A kernel receives only `code` +
`cell_id` + flags over the wire, never cell metadata, so for dyn-rt the code
string is the metadata carrier (markdown directives); the `.ipynb` itself stays
pure JSON.

Features:

- wire types: `Channel`, `Header`, `Envelope`, `Message`, the `msg::*` type
  constants, the `exec::*` execute_request content keys, `ExecuteRequest`
- message builders/parsers: `new_header`, `reply_envelope`, `execute_request`,
  `kernel_info_request`, `parse_execute_request`, `new_msg_id`
- nbformat: `Notebook` as a pure-JSON `EntityMap` tree + the `NotebookCodec`
  port + `validate_notebook`; `SerdeJsonNotebookCodec` adapter (feature
  `serde-json`)
- signing port: `Signer` with `UnsignedSigner` default

Use cases: the shared vocabulary between jupyter-server, jupyter-client, and
every kernel (md-uri-router-kernel, rust-fn-kernel, …) — messages are built,
parsed, and routed through these types only.

## Contents

- **domain**
  - [`src/domain/server.rs`](#srcdomainserverrs) — wire types + `msg`/`exec` consts + `Signer` port
  - [`src/domain/nbformat.rs`](#srcdomainnbformatrs) — `Notebook` + `nb` consts + `NotebookCodec` port
- **application**
  - [`src/application/server.rs`](#srcapplicationserverrs) — message builders/parsers
  - [`src/application/nbformat.rs`](#srcapplicationnbformatrs) — `validate_notebook`
- **adapters**
  - [`src/adapters/nbformat/serde_json.rs`](#srcadaptersnbformatserde_jsonrs) — `SerdeJsonNotebookCodec` (feature `serde-json`)
- [`src/error.rs`](#srcerrorrs) — `JupyterProtocolError`

## `src/domain/server.rs`

The JMP 5.4 wire shapes.

### `Channel`, `Header`, `Envelope`, `Message`

What they represent: a message = `Message { envelope: Envelope, channel:
Channel }`; `Envelope { header, parent_header, metadata: EntityMap, content:
Box<dyn Reflect>, buffers }`; `Header { msg_id, session, username, date,
msg_type, version }`. Purpose: the wire envelope every client/server/kernel
exchanges.

#### example(s)

```rust
use dyn_rt_jupyter_protocol::application::{execute_request, parse_execute_request};
use dyn_rt_jupyter_protocol::domain::{Channel, msg};
use dyn_rt_reflect::{EntityMap, Reflect};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://echo/run\nx\n{F}\n");
let m = execute_request(&code, "cell-1", "sess", "tester");
assert_eq!(m.channel, Channel::Shell);
assert_eq!(m.envelope.header.msg_type, msg::EXECUTE_REQUEST);
let content = m.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
let exec = parse_execute_request(content).unwrap();
assert_eq!(exec.code, code);
assert_eq!(exec.cell_id.as_deref(), Some("cell-1"));
```

### `msg::*` / `exec::*` constants

What they are: the message-type strings (`msg::EXECUTE_REQUEST`, `STREAM`,
`ERROR`, `SHUTDOWN_REQUEST`, …) and the execute_request content keys
(`exec::CODE`, `exec::CELL_ID`, `exec::SILENT`, …). Purpose: typed string
constants instead of literals.

### `Signer` (port) + `ExecuteRequest`

What they are: the signing port for envelopes (HMAC over the wire), and the
parsed execute_request content shape (`code`, `cell_id`, `silent`,
`store_history`, `user_expressions`, `allow_stdin`, `stop_on_error`).

#### usage

Implement `Signer` for a real HMAC signer; the default `UnsignedSigner` (in
`application/server.rs`) leaves envelopes unsigned — fine for in-process.

## `src/domain/nbformat.rs`

The notebook document as a pure-JSON tree.

### `Notebook` + `nb::*` constants

What they represent: `Notebook` wraps an `EntityMap` (`from_map`/`map`/
`into_map`) with accessors (`cells()`, `metadata()`, `nbformat()`); the `nb::*`
constants are the nbformat keys (`cells`, `cell_type`, `id`, `source`, `code`,
`markdown`, `outputs`, …). Purpose: read/write `.ipynb` structure without
extending the format — any standard jupyter client can render these notebooks.

#### example(s)

```rust
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, nb};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let nb_json = r#"{
  "cells": [{"cell_type": "code", "id": "c1", "metadata": {}, "outputs": [],
             "source": ["__F__toml dynrt://echo/run\n", "x\n", "__F__\n"], "execution_count": null}],
  "metadata": {"kernelspec": {"name": "dynrt", "display_name": "dyn-rt", "language": "markdown"}},
  "nbformat": 4, "nbformat_minor": 5
}"#
.replace("__F__", F);

let codec = SerdeJsonNotebookCodec;
let notebook = codec.from_json(&nb_json).unwrap();
let cells = notebook.cells().unwrap();
assert_eq!(cells.len(), 1);
assert_eq!(cells[0].get_str(nb::CELL_ID), Some("c1"));
assert_eq!(cells[0].get_str(nb::CELL_TYPE), Some(nb::CODE));
let json = codec.to_json(&notebook).unwrap();
let back = codec.from_json(&json).unwrap();
assert_eq!(back.cells().unwrap().len(), 1);
```

### `NotebookCodec` (port)

What it is: `from_json`/`to_json` between `.ipynb` text and the `Notebook`
tree. Purpose: swap codecs (serde_json adapter by default) behind one port.

## `src/application/server.rs`

### `new_msg_id`, `system_date_iso8601`, `new_header`, `reply_envelope`

What they are: envelope plumbing — fresh msg ids, ISO dates, header
construction, and reply envelopes that inherit the parent header.

### `execute_request` / `kernel_info_request` / `parse_execute_request`

What they are: the message builders (`execute_request(code, cell_id, session,
username) -> Message`) and the content parser
(`parse_execute_request(&EntityMap) -> Result<ExecuteRequest, _>`).

#### example(s)

See the `Message` example above.

### `UnsignedSigner`

What it is: the no-op `Signer`. See the `Signer` port above.

## `src/application/nbformat.rs`

### `validate_notebook`

What it is: `validate_notebook(&Notebook) -> Result<(), JupyterProtocolError>`
— structural nbformat checks (cells array, required cell fields, nbformat
numbers).

#### example(s)

```rust
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::application::nbformat::validate_notebook;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;

let nb = SerdeJsonNotebookCodec.from_json(r#"{"cells": [], "metadata": {}, "nbformat": 4, "nbformat_minor": 5}"#).unwrap();
assert!(validate_notebook(&nb).is_ok());
```

## `src/adapters/nbformat/serde_json.rs` (feature `serde-json`)

### `SerdeJsonNotebookCodec`

What it is: the default `NotebookCodec` — serde_json imported only here
(ADR 0002/0003). See the `Notebook` example above.

## `src/error.rs`

`JupyterProtocolError` — the module's closed `#[non_exhaustive]` error enum.
Variants, with when each occurs:

- `Codec { message }` — (de)serializing a notebook or envelope to/from its wire form failed
- `InvalidNotebook { message }` — the notebook is not a valid nbformat v4 tree
- `InvalidEnvelope { message }` — the envelope is missing a required field or has a bad shape
- `UnknownMessageType { msg_type }` — a `msg_type` outside the known vocabulary was dispatched
- `Adapter(…)` — an underlying adapter failed

#### example(s)

```rust
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;

let res = SerdeJsonNotebookCodec.from_json("{ not json");
assert!(res.is_err());
```

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
