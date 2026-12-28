# ADR 0024 — Composite `Server` / `Client` ports; default implementations are adapters named `Default*`

## Status

Accepted (implemented in `libs/rust/runtime/*`: jupyter-server,
jupyter-client, md-uri-router-kernel, fn-kernel, key-router-kernel, and the
stack composition root `dyn-rt-stack`, branch `jupyter-server`).

> Amended by ADR 0025 (async-first ports): the work methods on these ports are
> async, and the in-process adapter names changed — `InProcessTransport` →
> `LocalTransport` (Rust) / `LocalTransport` (TS `local.ts`), and
> `compose_in_process_server` → `compose_local_server` (Rust) /
> `composeLocalServer` (TS). The historical names below refer to the pre-0025
> tree, preserved in git history.

## Context

ADR 0019 modeled the jupyter server as five separate role ports
(`KernelProvisioner`, `KernelManager`, `SessionManager`, `ContentsService`,
`KernelBackend`) with concrete default implementations in the application
layer, and the client as a `ClientTransport` port with a concrete
`JupyterClient<T>`. Two gaps: (1) "what it means to BE a server/client" existed
only as concrete structs, so a second server (ZMQ/WS) or client (wire) would
re-implement the composition instead of implementing a port; (2) the default
implementations sat in `application/`, blurring "use case" from "default
adapter".

## Decision

1. **Composite ports (supertraits — the role ports are NOT merged)**:
   - jupyter-server `domain/server/ports.rs` gains
     `trait Server: KernelProvisioner + KernelManager + SessionManager + ContentsService`
     with composed default methods: `open_notebook_session(path, kernel_name)`
     (contents → session flow), `handle(kernel_id, msg, ctx)` (dispatch +
     busy/idle + broadcasts), `connect(kernel_id)`.
     `KernelManager` gains `dispatch(kernel_id, msg, ctx)` as a port method
     (moved up from the default adapter).
   - jupyter-client `domain/client/ports.rs` gains
     `trait Client: ClientTransport` with required `session()` / `username()`
     (envelope identity) and default methods `ctx`, `open_session`,
     `kernel_info`, `execute(...) -> ExecuteOutcome`. `ExecuteOutcome` moves to
     the domain.
     Each role port remains separately implementable and testable; the composite
     only bundles them, so any new server/client is one `impl Server/Client for X {}`
     away from the full composed behavior.
2. **Default implementations are adapters named `Default*`**:
   - jupyter-server's `application/server/*` (contents store, kernel manager,
     session manager, dispatch) move to `adapters/server/*`; the composed
     in-process server is renamed `InProcessServer` → **`DefaultJupyterServer`**
     and implements all five role ports (delegating) plus `Server`.
   - jupyter-client's `JupyterClient<T>` is renamed **`DefaultJupyterClient<T>`**:
     it implements `ClientTransport` (delegating to its inner transport) and
     `Client`, keeping thin inherent wrappers for the high-level ops so existing
     call sites are unchanged. The in-process transport stays
     `adapters/client/inprocess.rs` (`InProcessTransport`).
   - The same convention applies to the kernels: each kernel crate defines its
     OWN composite port ("what it takes to be a uri/fn/key kernel") that users can
     override, rather than one umbrella port. First kernel done:
     md-uri-router-kernel's `domain/kernel.rs` gains
     `trait UriRouterKernel: KernelBackend` (bundling the `KernelRouter` +
     `UriKernelRegistry` role ports, with the routing flow as the default
     `route_cell` method); the proxy moves from `application/` to
     `adapters/kernel/default.rs` as **`DefaultMdUriRouterKernel`**, and the
     registry to `adapters/kernel/pattern_registry.rs`
     (`PatternUriKernelRegistry`).
   - Second kernel done: `rust-fn-kernel` is renamed **`fn-kernel`**
     (`dyn-rt-fn-kernel`, directive authority `dynrt://fn-kernel/*`, kernelspec
     `fn` — language-neutral, shared testdata) and gains
     `trait FnKernel: KernelBackend` (bundling the `FnRegistry` role port with
     the session `FnContext`, execute flow as the default `execute_cell`
     method); the proxy becomes `adapters/kernel/default.rs`
     (**`DefaultFnKernel`**) and the in-memory closure registry
     `adapters/registry.rs` (**`DefaultFnRegistry`**).
   - Third kernel done: `key-router-kernel` gains
     `trait KeyRouterKernel: KernelBackend` (bundling the `LookupRegistry`
     role port + the `KernelRouter` back-channel slot, resolve flow as the
     default `resolve_cell` method); the middleware becomes
     `adapters/kernel/default.rs` (**`DefaultKeyRouterKernel`**), the registry
     `adapters/registry.rs` (`KeyRegistry` core + **`DefaultLookupRegistry`**
     handle), the built-in processors `adapters/processors.rs`, and typed
     directive builders live in `adapters/directives.rs` (same pattern as
     fn-kernel).
3. Tests drive the ports generically (`fn drive<S: Server>(…)`,
   `fn drive<C: Client>(…)`) to pin that the composites work for ANY impl.
4. **The `application/` removal is scoped to the runtime pieces that ARE ports**
   (server, client, each kernel) — it is NOT a universal rule. It exists so
   each such piece is a single "what it means to be X" port with fine-grained
   override; shape modules (validator, converter, manipulation, …) keep their
   `domain/application/adapters` layers. The stack is NOT a port (it implements
   nothing — it composes ports), so its wiring lives in `application/`, not
   `adapters/`.
5. **Swappable seams are opened one level down**: the `Default*` adapters are
   generic over their inner ports with the defaults as type-parameter defaults
   (`InProcessTransport<S: Server = DefaultJupyterServer>`,
   `DefaultJupyterServer<C = InMemoryContentsService, K = DefaultKernelManager>`
   with `with_parts`, `ServerKernelRouter<M: KernelManager = DefaultKernelManager>`),
   the `KernelManager` port carries `provisioner()` / `send_request()` /
   `poll_inbox()` plus default `kernel_id_for_name()` / `dispatch_by_name()`,
   and `Arc<T>` forwarding impls make `Arc<dyn Server>` / `Arc<dyn Client>`
   themselves full ports.
6. **Composition root `dyn-rt-stack`** (`libs/rust/runtime/stack`): a `Stack`
   (domain) holds `Arc<dyn Server>` + `Arc<dyn Client>` + the router
   provisioner and the fn / key-router registry handles. The wiring is
   application-layer (`application.rs`, since the stack implements no
   port): `compose_default_stack()` builds the full default runtime (in-process
   server; `dynrt` router with `fn` + `key-router` registered and
   `wire_router`-ed; in-process client); `StackBuilder` overrides any piece
   (`with_provisioner` / `with_server` / `with_client` / `with_fn_registry` /
   `with_key_registry` / `with_identity`). Programs such as validator and
   converter initialize a stack — defaults or overridden — and drive it
   through the client.
7. **manipulation-kernel is NOT a kernel port** (`libs/rust/runtime/manipulation-kernel`):
   it registers the `manipulation.*` fns (get/set/delete at a JSONPath over a
   current document stored in the fn-kernel's `FnContext` under
   `manipulation.doc`) into the shared `FnRegistry`, so manipulation cells are
   ordinary `dynrt://fn-kernel/invoke` directives — no `KernelBackend`, no
   kernelspec, no router pattern. The stack's default wiring calls
   `register_manipulation` on the default fn registry.
8. **Program modules drive a stack instead of re-implementing wiring** — and
   stay thin on purpose. `dyn-rt-validator` / `dyn-rt-converter`
   (`libs/rust/validator`, `libs/rust/converter`) were built as such drivers
   (validate/convert = doc/set + per-path ctx/set + key-router lookup cells,
   rules resolved jsonpath-first with the built-in `"type"` processor as
   fallback) and then REMOVED again: the key-router-kernel + fn-kernel +
   manipulation-kernel + stack already compose the whole capability, so the
   drivers were redundant wrappers. The key-router keeps the third built-in
   `"type"` processor (typeid keys via `type_key_of`), and `FnRegistry` /
   `LookupRegistry` keep their `Arc<T>` forwarding impls — shared handles are
   full ports. A future schema-style program re-derives the walk loop over a
   stack (the removed crates remain in git history).

## Consequences

- New servers/clients plug in at the port level and inherit the composed
  flows; the in-process ones are just the default adapters.
- `Default*` names make "port vs default implementation" visible in types.
- Call-site churn from the renames is mechanical (type names + module paths);
  crate-root re-exports keep `dyn_rt_jupyter_server::DefaultJupyterServer` /
  `dyn_rt_jupyter_client::DefaultJupyterClient` stable.
