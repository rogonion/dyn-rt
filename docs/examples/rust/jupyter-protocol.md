# Examples — `jupyter-protocol` (Rust)

Module crate: `dyn-rt-jupyter-protocol` (`libs/rust/runtime/jupyter-protocol`).
The Jupyter Messaging Protocol 5.4 wire types (channel / header / envelope /
message, the `msg` vocabulary) and the nbformat v4 notebook as a pure-JSON
`EntityMap` tree with a `NotebookCodec` port (the serde_json adapter lives
behind the `serde-json` feature). A kernel receives only `code` + `cell_id` +
execution flags — that is the whole point of ADR 0018: for dyn-rt the code
string is the metadata carrier.

Every snippet below was executed against the current code.

## Build an `execute_request`, parse it back

```rust
use dyn_rt_jupyter_protocol::application::{execute_request, parse_execute_request};
use dyn_rt_jupyter_protocol::domain::{Channel, msg, exec};
use dyn_rt_reflect::{EntityMap, Reflect};

let request = execute_request("# hello\n", "code-0001", "client-session", "tester");
assert_eq!(request.channel, Channel::Shell);
assert_eq!(request.envelope.header.msg_type, msg::EXECUTE_REQUEST);

let content = request
    .envelope
    .content
    .reflect_as_any()
    .downcast_ref::<EntityMap>()
    .unwrap();
let parsed = parse_execute_request(content).unwrap();
assert_eq!(parsed.code, "# hello\n");
assert_eq!(parsed.cell_id.as_deref(), Some("code-0001"));
assert!(!parsed.silent);
assert_eq!(content.get_str(exec::CODE), Some("# hello\n"));
```

## Replies carry the request as parent header

```rust
use dyn_rt_jupyter_protocol::application::{execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_reflect::{box_reflect, entity_map};

let request = execute_request("1 + 1", "code-0002", "s", "u");
let reply = Message {
    envelope: reply_envelope(
        &request.envelope,
        msg::EXECUTE_REPLY,
        box_reflect(entity_map! {
            "status" => "ok".to_string(),
            "execution_count" => 1i64,
            "user_expressions" => EntityMap::new(),
        }),
    ),
    channel: Channel::Shell,
};
let parent = reply.envelope.parent_header.as_ref().unwrap();
assert_eq!(parent.msg_id, request.envelope.header.msg_id);
```

## nbformat: parse a `.ipynb` and walk its cells

(Requires the `serde-json` feature.)

```rust
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, nb};

let codec = SerdeJsonNotebookCodec;
let text = std::fs::read_to_string(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../testdata/nbformat/kitchen-sink.ipynb"
))
.unwrap();
let notebook = codec.from_json(&text).unwrap();
assert_eq!(notebook.nbformat(), Some(4));
for cell in notebook.cells().unwrap() {
    println!("{} {}", cell.get_str(nb::CELL_TYPE).unwrap_or("?"), cell.get_str(nb::CELL_ID).unwrap_or("?"));
}
// and back to JSON — round-trips
let json = codec.to_json(&notebook).unwrap();
assert!(json.contains("\"nbformat\": 4") || json.contains("\"nbformat\":4"));
```
