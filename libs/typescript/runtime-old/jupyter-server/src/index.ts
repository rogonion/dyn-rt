// dyn-rt jupyter-server module (ADR 0019), port of
// libs/rust/runtime/jupyter-server: the default composed jupyter server.
// Clients (VS Code, JupyterLab, our own test clients) only ever speak the
// jupyter wire protocol from `@dyn-rt/jupyter-protocol`; all dyn-rt
// interpretation happens inside kernels.
//
// Layers, split by subdomain (`{domain|adapters}/server/` — no application
// layer; the use cases are the composite `Server` port's composed helpers):
// - `domain/server/models.ts` — REST/WS model shapes; `domain/server/ports.ts`
//   — the five sync port roles + `ExecutionContext`/`KernelReply`/`KernelChannelBus`.
// - `adapters/server/` — the DEFAULT adapters: contents store, kernel manager
//   (registry + provisioner + channel listeners), session manager, the
//   busy→outputs→idle→reply dispatch, and the composed `DefaultJupyterServer`.

export * as adapters from "./adapters/index.ts";
export * as domain from "./domain/index.ts";
export * from "./error.ts";
export * from "./adapters/server/index.ts";
export * from "./domain/server/index.ts";
