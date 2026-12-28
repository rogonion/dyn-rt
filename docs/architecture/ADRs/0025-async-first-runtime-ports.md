# ADR 0025 — Async-first runtime ports (executor-agnostic; remote = adapter)

## Status

Accepted and implemented on branch `async-ports` (Rust and TypeScript sides
complete; both version-bumped to 3.0.0; pre-refactor trees removed, still
reachable in git history). In TS the ports declare `Promise<T>` return types
(the interface-level spelling of `async` — `async` is implementation-only in
TypeScript) and call sites use prefix `await`; pure accessors stay sync,
matching the Rust policy.

## Context

The runtime under `libs/rust/runtime/` (jupyter-protocol, jupyter-server,
jupyter-client, md-directive, md-uri-router-kernel, fn-kernel,
key-router-kernel, manipulation-kernel, stack) was built synchronous and
in-process: `ClientTransport`, the composite `Client` free functions,
`KernelManager::dispatch/poll_inbox`, `KernelProvisioner::launch`,
`KernelRouter::route`, and `KernelBackend::handle` all return values directly.
The only transport is the in-process one; the port comments already reserve
a wire (WS/REST/ZMQ) adapter as future work.

A local-only runtime has no value proposition over direct callbacks: the
reason dyn-rt exists is to blur local vs remote execution (extended-markdown
directive routing, ADR 0021/0022), so that a kernel can live in-process, in a
worker thread, or on a remote host — invisible to the consumer. That requires
the seams to be async: in JS the event loop can never block on a socket, and
in Rust a wire transport cannot complete inside a sync call either. Remote is
then purely an adapter: a proxy kernel (or transport) speaking our custom
protocol, optionally translating to official jupyter wire at the edge — no
ZMQ implementation needed from us.

## Decision

1. **Every port method that does work is async; constructors and pure models
   stay sync.** Async applies to the seams: `ClientTransport.*`, composite
   `Client` free functions, `Server` role ports (`KernelManager.dispatch`,
   `send_request`, `poll_inbox`, `dispatch_by_name`; `KernelProvisioner::launch`;
   `ContentsService`/`SessionManager` I/O), `KernelBackend::handle` /
   `interrupt` / `shutdown`, and `KernelRouter::route`. `KernelBackend::info`,
   `KernelProvisioner::list_specs`, protocol builders, models, and
   `compose_*` constructors remain sync.
2. **Async-only: no sync twin ports.** One contract (async), many adapters. The
   in-process adapter keeps its sync internals and returns ready futures, so
   local execution pays one poll hop, not a rewrite.
3. **Executor rule: the runtime never depends on an executor.** Futures are
   values; the caller's runtime polls them. `async-trait` (proc-macro, no
   runtime) is the only async-related `[dependencies]` entry. `tokio` appears
   exclusively in per-crate `[dev-dependencies]` (`macros`, `rt-multi-thread`)
   to drive `#[tokio::test]` tests and examples. Users may use tokio,
   async-std, smol, wasm-bindgen-futures, or their own.
4. **Object safety:** ports used as `dyn` (`Box<dyn KernelBackend>`,
   `Arc<dyn …>` forwarding impls) go through `#[async_trait(?Send)]`. The
   futures are `?Send` **today** because protocol/reflect values
   (`Box<dyn Reflect>`) are not `Send` — tightening reflect/protocol to
   `Send` is the follow-up that unlocks workers/threads; async-first ports are
   the prerequisite either way. When that lands, flip `?Send` → `Send` in one
   mechanical pass (the compiler will flag every remaining non-`Send` hold).
5. **Semantics change, accepted:** seams introduce await points (other tasks
   may interleave between seam calls), dropped futures cancel work, and seam
   errors arrive as `Err` in the future's output rather than thrown synchronously.
6. **Versioning:** breaking port change → dyn-rt 3.0.0 (mechanical version bump
   once `libs/rust/runtime/` is fully rewritten; 2.0.0 kept on the branch in
   the meantime).
7. **Port order:** Rust first, TypeScript mirror second, crate by crate in
   dependency order: jupyter-protocol (stays sync) → jupyter-server → kernel
   crates → jupyter-client → stack → facade.

## Consequences

- Remote execution needs no protocol work now: a remote kernel is a
  `KernelBackend` whose `handle` performs the remote call; the router cannot
  tell it apart from a local kernel. An official-jupyter listener remains a
  separate server component, as before.
- **The local/network seam is thin by construction.** Because seam methods such
  as `execute_request` handling are async (`Future` / `Promise`), a request
  can cross a network boundary with no prior knowledge of whether it will be
  executed on another computer — the caller just awaits. Contrast with the
  pre-3.0.0 sync-only ports, where the caller had to know upfront that execution
  was local (sync) and remote sources had to be pulled in ahead of time (cache
  warming), because a sync call cannot wait on the network. A remote/network
  request is now simply a kernel implementation that transforms and forwards
  the request over a network of its choice and responds appropriately — or a
  whole `Server` implementation behind the same ports — so consumers never
  pre-warm or special-case remote backends.
- **Official-Jupyter compatibility is just an adapter.** Combined with the
  md-directive system (ADR 0021), async-first ports are the whole answer to
  "where is this request processed": local in-process, or remote. For a stock
  Jupyter server the mechanism reduces to ONE official-jupyter backend
  server component that understands ZMQ and speaks the wire protocol; none of
  the ZMQ / official-jupyter-server specifics reach the core runtime — the
  core only ever sees `KernelBackend` / `Server` / `ClientTransport` ports and
  markdown directive cells.
- Worker threads / multi-threading become available later for free: async +
  `Send` ports let kernels run on tasks/threads behind the same trait.
- Hot per-render reads in consumers (e.g. i18n lookups) bridge via app-level
  caches (warm/read-through) since the port itself has no sync read.
