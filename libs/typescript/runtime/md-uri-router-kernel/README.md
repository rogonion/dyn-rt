# @dyn-rt/md-uri-router-kernel

The **middleware router kernel** (ADR 0018/0022): a proxy `KernelBackend` whose
language is markdown. For each `execute_request` it parses the cell, takes the
first **un-stamped** directive (its absolute URI + format token _are_ the kernel
config — there is no separate kernel-config directive), resolves it against a
`UriKernelRegistry` (uri patterns × code-block formats), stamps that directive
in-band, re-renders the whole cell, and forwards the original message to the
target kernel through a `KernelRouter` — the server's normal `dispatchByName`,
so downstream kernels are ordinary server kernels and cannot tell they were
proxied. When the cell comes back (multi-hop), the next un-stamped directive is
routed; only when **all** directives are stamped is there nothing left to route
(also the loop guard). Port of `libs/rust/runtime/md-uri-router-kernel`.

**Async-first (ADR 0025):** the dispatch seam `KernelRouter.route` — and so
the `routeCell` flow and the kernel's `handle` — returns a `Promise`, so a
remote router shares one contract. The `UriKernelRegistry` stays sync (pure
in-memory lookup), as do the stamp helpers.

Features:

- ports: `UriKernelRegistry` (pattern → kernel), `KernelRouter` (kernel name → downstream dispatch), and the composite `UriRouterKernel extends KernelBackend` with the routing flow as `routeCell(kernel, request, ctx)`
- in-band stamping: `<!--dynrt-stamp-start-->` … routed fence … stamp fence (`text dynrt://md-uri-router-kernel/proxied-by?chain=<ids>&target=<uri>`) … `<!--dynrt-stamp-end-->`, re-rendered into the cell
- stamp reading helpers: `stampDirectives` / `stampTargets` / `stampChains` / `isStamped` / `unstamped` / `firstUnstamped` / `allStamped` / `stampedDirectives` / `unstampedMatching` / `stampedMatching` (generators — HOFs apply; the directive vec index is the occurrence identity for duplicate uri+format tags), plus `stripStamps` for downstream kernels
- `dynrt.directives` envelope metadata cache (JSON of the forwarded cell's directives) so downstream kernels need not re-parse
- adapters: `DefaultMdUriRouterKernel`, `PatternUriKernelRegistry`, `ServerKernelRouter`, `MdUriRouterKernelProvisioner`, `composeLocalServer`
- conformance: 9 shared `.ipynb` fixtures in `libs/testdata/md-uri-router-kernel/`

Use cases:

- one notebook cell hot-switching kernels across multiple directives (each hop stamps one)
- any URI-addressed middleware chain: the router is the first middleware kernel; fn-kernel / key-router-kernel are endpoint kernels

## Contents

- [@dyn-rt/md-uri-router-kernel](#dyn-rt-md-uri-router-kernel)
  - [Contents](#contents)
  - [`src/domain/kernel.ts`](#srcdomainkernelts)
  - [`src/domain/directives.ts`](#srcdomaindirectivests)
  - [`src/adapters/kernel/pattern_registry.ts`](#srcadapterskernelpattern_registryts)
  - [`src/adapters/kernel/default.ts` + `mod.ts`](#srcadapterskerneldefaultts--modts)
  - [`src/adapters/envelope_cache.ts`](#srcadaptersenvelope_cachets)
  - [`src/error.ts`](#srcerrorts)

## `src/domain/kernel.ts`

The kernel constants and ports.

### Constants

- `KERNEL_SPEC_NAME = "dynrt"` — routing a cell to this name is refused (self-route)
- `STAMP_URI = "dynrt://md-uri-router-kernel/proxied-by"` + `stampUri()` — the stamp directive's address
- `STAMP_START_COMMENT` / `STAMP_END_COMMENT` — the html-comment stamp boundary
- `DIRECTIVES_CACHE_KEY = "dynrt.directives"` — the envelope metadata cache key

### `UriKernelRegistry` (port), `KernelRouter` (port), `UriRouterKernel` (composite port), `routeCell`

- `UriKernelRegistry`: `register(uriPatterns, formats, kernel)` (at least one dimension), `registerUri`, `registerFormat`, `find(uri, format)`, `len()`, `isEmpty()`. Within a dimension matching is XOR; across dimensions AND; entries tried in registration order
- `KernelRouter`: `route(kernelName, message, ctx) -> Promise<KernelReply>` (async — ADR 0025)
- `UriRouterKernel extends KernelBackend`: `router()`, `registry()`, `instanceId()`, `parser()`, optional `onForwarded(forwarded, stampedCode)`
- `routeCell(kernel, request, ctx) -> Promise<KernelReply>` — the routing flow: parse → first un-stamped directive → registry resolve (self-route refused) → stamp → re-render → cache → forward (async — ADR 0025)

#### example(s)

````ts
import { DefaultMdUriRouterKernel, PatternUriKernelRegistry, ServerKernelRouter, routeCell, KERNEL_SPEC_NAME } from "@dyn-rt/md-uri-router-kernel";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import { executeRequest } from "@dyn-rt/jupyter-protocol";

const registry = new PatternUriKernelRegistry();
registry.registerUri("dynrt://echo/**", "echo");

const server = DefaultJupyterServer.new({
  listSpecs: () => [],
  launch: async () => {
    throw new Error("no kernels");
  },
});
const kernel = DefaultMdUriRouterKernel.new(new ServerKernelRouter(server), registry);

const reply = await routeCell(kernel, executeRequest('```toml dynrt://echo/run\npayload = "hi"\n```\n', "cell-1", "s-1", "me"), { sessionId: "s-1" });
// the forwarded cell carries the stamp fence + boundary comments; reply is the downstream kernel's
````

## `src/domain/directives.ts`

Extraction + the in-band stamp helpers (all generator-based, HOFs apply).

### Stamp build/read, routing target, insertion, stripping

- `extractCell(parser, code)`, `stampDirective(chain, target)` — pure-URI `text` fence with `?chain=`/`?target=`
- `stampDirectives` / `stampTargets` / `stampChains` / `isStampDirective` / `isStamped`
- `unstamped(set)` / `firstUnstamped(set)` / `allStamped(set)` — stamp directives never count as routing targets
- `stampedDirectives(set)` / `unstampedMatching(set, uri, format)` / `stampedMatching(set, uri, format)` — `StampedDirective { directive, stamp, chain, index }`
- `insertStamp(root, target, stamp)` — splices the boundary comments + stamp fence next to the target's fence in the mdast tree; `renderCell(parser, root)` re-renders; `stripStamps(parser, code)` removes stamped sections

#### example(s)

````ts
import { MicromarkParser } from "@dyn-rt/markdown";
import { stampDirective, firstUnstamped, stampChains, insertStamp, renderCell } from "@dyn-rt/md-uri-router-kernel";
import { extract } from "@dyn-rt/md-directive";
import { uriToUriString } from "@dyn-rt/uri";

const parser = MicromarkParser.new();
const code = '```toml dynrt://echo/run\npayload = "hi"\n```\n';
const set = extract(code);
const target = firstUnstamped(set)!;
uriToUriString(target.uri); // "dynrt://echo/run"

const stamp = stampDirective(["msg-0001"], target.uri);
const root = parser.parse(code);
insertStamp(root, target, stamp);
const stamped = renderCell(parser, root);
stamped.includes("<!--dynrt-stamp-start-->"); // true
stamped.includes("dynrt://md-uri-router-kernel/proxied-by?chain=msg-0001&target=dynrt://echo/run"); // true

// re-extracting the stamped cell: the target is now stamped, nothing left to route
const set2 = extract(stamped);
stampChains(set2); // [["msg-0001"]]
firstUnstamped(set2); // undefined — all stamped
````

## `src/adapters/kernel/pattern_registry.ts`

### `PatternUriKernelRegistry`

The default `UriKernelRegistry`: entries of parsed `UriPattern`s and/or format
tokens → kernel spec name, first match in registration order wins.

#### example(s)

```ts
import { PatternUriKernelRegistry } from "@dyn-rt/md-uri-router-kernel";
import { parse } from "@dyn-rt/uri";

function abs(input: string) {
  const r = parse(input);
  if (!("Absolute" in r)) throw new Error("absolute");
  return r.Absolute;
}

const registry = new PatternUriKernelRegistry();
registry.registerUri("dynrt://fn-kernel/**", "fn-kernel");
registry.register(["mailto:*@gmail.com"], [], "mail-kernel");
registry.register([], ["toml"], "toml-kernel");
registry.register(["dynrt://echo/**"], ["json"], "echo-json"); // both dimensions: AND

const uri = abs("dynrt://fn-kernel/invoke");
registry.find(uri, "toml"); // "fn-kernel"
registry.find(abs("mailto:ada@gmail.com"), "text"); // "mail-kernel"
registry.find(abs("dynrt://echo/run"), "json"); // "echo-json"
registry.find(abs("dynrt://echo/run"), "toml"); // "toml-kernel" — format-only entry
```

## `src/adapters/kernel/default.ts` + `mod.ts`

### `DefaultMdUriRouterKernel`

The default composite-port adapter: `new DefaultMdUriRouterKernel(router, registry)`;
`registryHandle()` / `setRegistry()` (override-able), `instanceId()`,
`executionCount()`, `interrupted()`, `shutdowns()`; `handle` routes
`execute_request` via `routeCell`, records shutdown/interrupt, and errors on
other msg_types. `onForwarded` writes the `dynrt.directives` cache from the
stamped code.

### `ServerKernelRouter`, `MdUriRouterKernelProvisioner`, `composeLocalServer`

- `ServerKernelRouter` — `KernelRouter` over a server's kernel manager (`dispatchByName`)
- `MdUriRouterKernelProvisioner` — `KernelProvisioner` whose spec `dynrt` launches `DefaultMdUriRouterKernel` instances
- `composeLocalServer(provisioner)` — a `DefaultJupyterServer` with that provisioner, ready for `DefaultJupyterClient`

#### example(s)

````ts
import { composeLocalServer, MdUriRouterKernelProvisioner } from "@dyn-rt/md-uri-router-kernel";
import type { BackendFactory } from "@dyn-rt/md-uri-router-kernel";
import { DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import type { KernelBackend } from "@dyn-rt/jupyter-server";

const echoBackend: KernelBackend = {
  info: () => ({ protocolVersion: "5.4", implementation: "echo", languageInfo: { name: "markdown", version: "1", mimetype: "text/markdown", fileExtension: ".md" }, banner: "" }),
  handle: async () => ({ reply: undefined, broadcasts: [] }),
  interrupt: async () => {},
  shutdown: async () => {},
};
const echoFactory: BackendFactory = () => echoBackend;

const provisioner = MdUriRouterKernelProvisioner.new();
provisioner.registerKernel({ name: "echo", displayName: "echo", language: "markdown", metadata: { uri_patterns: ["dynrt://echo/**"] } }, echoFactory);
const server = composeLocalServer(provisioner);

const client = new DefaultJupyterClient(new LocalTransport(server), "s-1", "tester");
const kernel = await client.startKernel("dynrt");
const outcome = await client.execute(kernel.id, '```toml dynrt://echo/run\npayload = "hi"\n```\n', "cell-1", "s-1");
outcome.reply.envelope.header.msgType; // "execute_reply" from the echo kernel
````

## `src/adapters/envelope_cache.ts`

### `cacheDirectives` / `cachedDirectives`

`cacheDirectives(metadata, set)` writes `metadata["dynrt.directives"]` as JSON
(`[{ uri, format, body }]`); `cachedDirectives(metadata)` reads it back
(strictly validated, `undefined` when absent/malformed). Uniform for
in-process and wire transports.

## `src/error.ts`

`MdUriRouterKernelError` — closed vocabulary (class with `kind`): `Markdown`,
`NoMatchingKernel`, `SelfRoute`, `Registry`, `Adapter`, … — Display messages
verbatim from Rust.

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
