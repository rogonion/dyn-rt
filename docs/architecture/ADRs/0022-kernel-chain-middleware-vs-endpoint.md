# ADR 0022 — Kernel chain: `md-uri-router-kernel` as canonical middleware proxy; middleware vs endpoint kernels

## Status

Accepted (implemented in `libs/rust/runtime/`, branch `jupyter-server`).

## Context

With directives as URI-tagged fences (ADR 0021), a code cell can address several
handlers at once. The question is who routes a directive to its handler.
ADR 0019's sketch had one md-router-kernel with a handler registry and dot-tag
kernel selection. The rewrite keeps the server generic (it knows nothing about
URIs) and puts routing in a kernel that is itself an ordinary server kernel —
so proxied kernels and session-bound kernels are indistinguishable downstream.

## Decision

1. **Kernel classification grammar — exactly two classes**, a behavioral
   distinction, not a different port (both implement the server's
   `KernelBackend`):
   - **middleware kernels** never execute a cell: they transform the request
     (stamp / inject / rewrite the code cell, update envelope metadata) and pass
     it on, typically back to the `dynrt` router for the next hop. The stamp
     chain (`?chain=…`) is their loop guard and record of the middleware path.
   - **endpoint (leaf) kernels** execute the cell and produce outputs
     (`execute_result` / `error` iopub broadcasts + `execute_reply`); they
     never route.
2. **`md-uri-router-kernel`** (`dyn-rt-md-uri-router-kernel`, kernelspec
   `dynrt`) is the canonical middleware: on `execute_request` it extracts the
   cell's directives, finds the first UN-stamped directive, matches its URI +
   code format against the shared `UriKernelRegistry` (URI patterns via
   `dyn-rt-uri-matcher`, XOR-combined with accepted code formats), stamps that
   directive in-band (`dynrt://md-uri-router-kernel/proxied-by?chain=…&target=…`
   fence plus `<!--dynrt-stamp-start/end-->` markers), re-renders the cell, and
   forwards the ORIGINAL message downstream through the `KernelRouter` port.
   Only the first un-stamped directive is served per hop; a cell whose
   directives are all stamped is an error (nothing left to route).
3. **`KernelRouter` is a domain port** of md-uri-router-kernel; the
   jupyter-server adapter (`ServerKernelRouter`) implements it over the
   server's `DefaultKernelManager::dispatch_by_name` — downstream kernels are
   ordinary server kernels, started-or-gotten by spec name, dispatched exactly
   like session-bound ones. The server itself stays URI-agnostic.
4. **Re-entrancy**: `dispatch` checks a kernel out of the manager's registry
   for the duration of `handle`, so a middleware routing back to its own spec
   name (e.g. key-router-kernel → `dynrt`) would find it missing.
   `kernel_id_for_name` therefore starts a FRESH kernel instance when the
   named one is currently checked out; the stamp chain remains the loop guard.
5. **The first two non-router kernels**:
   - `rust-fn-kernel` (`dyn-rt-rust-fn-kernel`, spec `rust-fn`) — endpoint.
     Ops by URI path under `dynrt://rust-fn-kernel/`: `/invoke` (call a
     registered fn; args are `value` literals or recursive `invocation`s) and
     `/ctx/{get,set,delete,keys,reset}` (shared read-write session context).
     State is a shareable `Arc<FnRegistry>` + `FnContext`; the kernel exposes
     `registry()` so programs manage it after launch; `register_on` plugs the
     spec into the router provisioner (its `uri_patterns` metadata seeds the
     `UriKernelRegistry`).
   - `key-router-kernel` (`dyn-rt-key-router-kernel`, spec `key-router`) —
     middleware. One op, `dynrt://key-router-kernel/lookup` with body
     `key = <any hashable value>` + optional `type = "<processor>"`; the key is
     resolved against a shared `KeyRegistry` of `LookupKey ->
ResolvedDirective` using the named lookup processor (ADR 0023), the
     resolved directive is injected into the cell as a new UN-stamped fence,
     and the cell goes back to `dynrt` for the next hop. This replaces the old
     reference-router/reference-provider pair (no ReferenceProvider port, no
     `reference_db_type` dispatch — the key IS the address, whatever its
     kind); those crates are deleted.
6. Kernels declare `uri_patterns` (and `formats`) in their kernelspec metadata;
   `register_on` seeds the shared router registry from it, so a kernel is
   reachable BOTH proxied through `dynrt` AND bound directly by a session.

## Consequences

- A notebook bound to `dynrt` routes every directive hop by hop:
  `client → dynrt (stamp) → target kernel`; middleware chains compose
  (`dynrt → key-router (inject) → dynrt → rust-fn (execute)`), all inside
  one code cell, with the stamp chain preventing loops.
- Kernels written once work both proxied and direct — no proxy-aware code.
- Middleware errors surface in-band (`error` broadcast + `status: "error"`
  execute_reply), same shape as leaf errors, so clients see one error model.
- The superseded old-generation modules (`md-directive-old`,
  `md-router-kernel-old`, `rust-fn-kernel-old`, `jsonpath-reference-provider`,
  `reference-router-kernel`) and their fixtures are deleted from the branch.
