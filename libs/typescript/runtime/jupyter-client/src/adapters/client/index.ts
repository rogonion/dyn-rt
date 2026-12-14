// jupyter-client adapters, client subdomain (ADR 0019/0024): the DEFAULT
// adapters. `inprocess.ts` drives a `DefaultJupyterServer` directly;
// `default_client.ts` is the composed `DefaultJupyterClient` (the default
// `Client` impl over any `ClientTransport`).

export * from "./default_client.ts";
export * from "./inprocess.ts";
