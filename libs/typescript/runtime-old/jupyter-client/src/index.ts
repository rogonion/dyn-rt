// dyn-rt jupyter-client module (ADR 0019/0024), port of
// libs/rust/runtime/jupyter-client: the general-purpose client face of the
// jupyter protocol. The default `Client` implementation is the adapter
// `adapters/client/default_client.ts` ([`DefaultJupyterClient`]): high-level
// session / contents / kernel calls and `execute` over a channel, with all
// wire messages built from `@dyn-rt/jupyter-protocol` and all server access
// behind the [`ClientTransport`] port — `adapters/client/inprocess.ts`
// drives `@dyn-rt/jupyter-server` in-process today, a wire adapter later.
// The use cases are the composite `Client` port's default methods (the
// `clientXxx` free functions in `domain/client/ports.ts`).

export * as adapters from "./adapters/index.ts";
export * as domain from "./domain/index.ts";
export * from "./error.ts";
export * from "./adapters/client/index.ts";
export * from "./domain/index.ts";
