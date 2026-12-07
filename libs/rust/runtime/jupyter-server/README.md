# dyn-rt-jupyter-server

The default composed jupyter server (ADR 0019). Clients (VS Code, JupyterLab, our
own test clients) only ever speak the jupyter wire protocol from
`dyn-rt-jupyter-protocol` (5.4); all dyn-rt interpretation happens inside
kernels — today the `dyn-rt-md-router-kernel` crate, which parses code-cell markdown
directives.

- **Ports** (`domain/server/ports.rs`, sync + std-only): `KernelBackend`,
  `KernelProvisioner`, `KernelManager`, `ContentsService`, `SessionManager`,
  plus `ExecutionContext`, `KernelReply`, `KernelChannelBus` (std mpsc pair).
  Models (`domain/server/models.rs`): `KernelSpec`, `KernelModel`, `KernelInfo`,
  `SessionModel`, `ContentModel`, `Checkpoint`, …
- **Default implementations** (`application/server/`): `InMemoryContentsService`
  (dumb notebook store — never interprets cells), `DefaultKernelManager`
  (registry + provisioner + channel listeners + busy→outputs→idle→reply
  dispatch), `DefaultSessionManager` (binds a notebook path to a kernel via its
  kernelspec), and `dispatch` envelope helpers.
- **Composed server** (`adapters/server/inprocess.rs`): `InProcessServer` wiring
  the three together. A ZMQ/WS adapter later exposes the same operations over the
  wire without touching the domain.

## Layout (ADR 0007/0009)

```
src/domain/server/{models,ports}.rs
src/application/server/{contents,dispatch,kernel_manager,sessions}.rs
src/adapters/server/inprocess.rs
src/error.rs                  ServerError (#[non_exhaustive])
tests/                        mirrors src/ per layer; fixtures in libs/testdata/nbformat/
```

## Example flow (tested in tests/adapters/server.rs)

```rust
use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
// provisioner that launches a kernel for "dynrt" ...
let server = InProcessServer::new(provisioner);
// save a notebook via contents, create a session (kernelspec -> kernel),
// connect a channel, send execute_request, receive busy/stream/idle + reply:
let bus = server.connect(&kernel_id)?;
bus.incoming_tx.send(execute_request)?;
// server.kernels.poll_inbox -> dispatch -> bus.outgoing_rx sees the broadcasts
```
