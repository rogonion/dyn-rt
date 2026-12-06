# dyn-rt-jupyter-client

The general-purpose client face of the jupyter protocol (ADR 0019). A vanilla
client (VS Code, JupyterLab) and our own `JupyterClient` speak the same wire
protocol from `dyn-rt-jupyter-protocol`; the client crate adds the high-level
workflow on top.

- **Port** (`domain/client/ports.rs`): `ClientTransport` — sessions, contents,
  kernels (the REST-ish surface) plus `connect`/`send`/`dispatch`/
  `dispatch_pending` (the channel surface).
- **Client** (`application/client/client.rs`): `JupyterClient<T: ClientTransport>`
  with `open_session`, `get_contents`/`save_contents`, `kernel_specs`,
  `kernel_info`, `execute(code, cell_id)` → `ExecuteOutcome { reply, outputs }`,
  `interrupt`, `shutdown`, `close_session`. All messages are built by
  jupyter-protocol's `execute_request`/`kernel_info_request` builders.
- **Adapters** (`adapters/client/inprocess.rs`): `InProcessTransport` drives a
  `dyn-rt-jupyter-server` `InProcessServer` directly; a wire (WS/REST/ZMQ)
  adapter implements the same port later.

## Layout (ADR 0007/0009)

```
src/domain/client/ports.rs        ClientTransport port
src/application/client/client.rs  JupyterClient + ExecuteOutcome
src/adapters/client/inprocess.rs  InProcessTransport
src/error.rs                      ClientError (#[non_exhaustive])
tests/                            mirrors src/ per layer
```

## Example (tested in tests/application/client.rs)

```rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;

let client = JupyterClient::new(InProcessTransport::new(server), "sess", "user");
let session = client.open_session("demo.ipynb", None)?;      // kernelspec -> kernel
let info = client.kernel_info(&session.kernel.id)?;           // kernel_info_request/reply
let outcome = client.execute(&session.kernel.id, "# run\n", "cell-1", &session.id)?;
// outcome.outputs = [iopub status:busy, ...outputs..., iopub status:idle]
// outcome.reply   = shell execute_reply (parent_header = the request)
```
