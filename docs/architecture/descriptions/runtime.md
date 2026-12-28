# Description — the dyn-rt runtime (`libs/<lang>/runtime/`)

The runtime layer turns notebooks into executable dyn-rt programs. It is built
on the real Jupyter wire protocol as its substrate (ADR 0018): a notebook
binds to ONE kernel per session, and since protocol 5.4 an `execute_request`
carries exactly `code`, `cell_id`, and the execution flags — so for a
markdown-language notebook the **code string itself is the metadata carrier**
(ADR 0018). No nbformat extensions, no custom metadata passing; a vanilla
client (VS Code, JupyterLab) works verbatim.

Modules (Rust `libs/rust/runtime/`, TS `libs/typescript/runtime/` — mirrored
module for module, sharing the `libs/testdata/` fixtures). Since ADR 0025 the
runtime is **async-first**: every port method that can cross a process/network
boundary is async (Rust `async fn` via `#[async_trait(?Send)]`; TS
`Promise<T>` returns with prefix-`await` call sites), so a local adapter and
a future remote/wire adapter share one contract. Pure accessors (kernel
`info()`, `listSpecs()`, identity getters, in-memory registries) stay sync.

**The local/network seam.** The async seam is what makes the boundary between
local and network execution thin: an `execute_request` is awaited whether it
runs in-process or on another machine — the caller needs no prior knowledge.
Before 3.0.0 the ports were sync-only, so a sync call could not wait on a
network; callers had to know execution was local and remote sources had to be
prefetched (e.g. cache warming). Now a remote/network request is simply a
kernel implementation that transforms and forwards the request over a network
of its choice and responds appropriately — or a whole Jupyter `Server`
implementation behind the same ports — with no warming and no special
protocol. Consumers await; backends decide where the work happens.

Together with the md-directive system (ADR 0021) this is the whole answer to
"where is this request processed": async-first ports + URI-tagged directive
cells mean local vs network execution is a backend choice, not a caller
concern. Compatibility with a stock Jupyter server therefore reduces to one
official-jupyter backend component that understands ZMQ — none of the ZMQ or
official-server specifics reach the core runtime, which only ever sees the
`KernelBackend` / `Server` / `ClientTransport` ports and markdown directive cells.

- **`jupyter-protocol`** — nbformat v4 (`Notebook` tree + `validate_notebook`
  - `NotebookCodec`) and the Messaging Protocol 5.4 wire types (`Channel`,
    `Header`, `Envelope`, `Message`, the `MSG` vocabulary, `execute_request` →
    `ExecuteRequest` = code + cell_id + flags, `EnvelopeSigner`).
- **`jupyter-server`** — what it means to BE a server (ADR 0019/0024): five
  role ports (`ContentsService`, `KernelManager`, `SessionManager`,
  `KernelProvisioner`, `KernelBackend`) bundled into one composite `Server`
  port, with in-process `Default*` adapters (`DefaultJupyterServer`,
  in-memory contents, busy/idle dispatch, `dispatchByName` proxying).
- **`jupyter-client`** — the mirror: `ClientTransport` port + composite
  `Client` port (identity + composed `clientOpenSession` / `clientKernelInfo` /
  `clientExecute`), with `LocalTransport` / `DefaultJupyterClient`. A ZMQ/WS
  adapter later implements the same ports — transports are local today
  precisely so that implementors build on the ports, not the defaults.
- **`md-directive`** — the directive model (ADR 0021): a directive is a
  fenced code block whose info string is `<format> <absolute-URI>` (spaced)
  or `<format>?<absolute-URI>` (url-like). The URI (RFC 3986, `uri` module)
  is the request line, the format token is the body's content type, the fenced
  literal is the optional body. Extraction is a markdown `PostProcessor` into an
  iterator-first `Directives` collection with `DirectiveQuery` search.
- **`uri` / `uri-matcher`** (shape layer) — RFC 3986 parsing/building and
  zenoh-style pattern matching (`*`, `**`, `{a,b}` XOR) the router uses.
- **`md-uri-router-kernel`** — the canonical middleware proxy (ADR 0022): for
  each cell it takes the first UN-stamped directive, resolves it against a
  `UriKernelRegistry` (uri patterns × formats), stamps it in-band
  (`dynrt://md-uri-router-kernel/proxied-by?chain=…&target=…` + html-comment
  boundary), caches the parsed directives in the envelope metadata, and
  forwards the whole cell to the target kernel via the server's `dispatchByName`
  — downstream kernels are ordinary server kernels and cannot tell they were
  proxied. When the cell comes back, the next un-stamped directive is routed;
  all-stamped = nothing left to route (the loop guard).
- **Endpoint kernels** (ADR 0022): `fn-kernel` (`dynrt://fn-kernel/invoke`
  calls a registered fn with value/invocation args; `/ctx/*` CRUDs the shared
  session `FnContext`), `key-router-kernel` (`dynrt://key-router-kernel/lookup`
  resolves hashmap/jsonpath/type keys to a registered target directive and
  injects it into the cell for the next hop), `manipulation-kernel` (the six
  `manipulation.*` fns over `manipulation`, doc living in the fn ctx).
  TS-only: `js-eval-kernel` evaluates plain-JS `dynrt://js-eval/run` fences with
  a plain `eval` in the current program context (full-trust, not a sandbox).
- **`stack`** — the composed runtime (ADR 0024): one server + one client +
  router provisioner + fn registry/context + key registry as swappable handles;
  `composeDefaultStack()` / `StackBuilder` with every piece overridable.

Kernel classification grammar (ADR 0022): exactly two classes, both plain
`KernelBackend`s — **middleware** kernels (stamp/route/forward, never
execute: `md-uri-router-kernel`, `key-router-kernel`) and **endpoint** kernels
(execute, never route: `fn-kernel`, `manipulation-kernel` fns,
`js-eval-kernel`).

Flow: client opens a session on a notebook path → server starts the
`dynrt` router kernel → `client.execute` sends the cell's markdown → router
stamps + routes the first directive → endpoint kernel executes → iopub
broadcasts (status/stream/execute_result/error) + shell `execute_reply`.

See ADRs 0018 (protocol substrate), 0019 (server/client modules), 0020 (README
docs), 0021 (directive syntax), 0022 (kernel chain), 0023 (key-router
lookups), 0024 (composite ports + default adapters).
