# dyn-rt-md-uri-router-kernel

The dyn-rt URI router kernel for the jupyter-server (ADR 0018/0019): a markdown
kernel that routes each code cell to an ordinary server kernel by matching the
FIRST UN-STAMPED directive's absolute URI + format token against a
`UriKernelRegistry` (patterns via `dyn-rt-uri-matcher`). It stamps the routed
directive in-band (html-comment boundary + pure-URI stamp directive carrying the
proxy chain), re-renders the cell, and forwards the whole message downstream.
There is NO kernel-config directive — the URI + code-block format ARE the kernel
config.

Features:

- a composite domain port `UriRouterKernel` (ADR 0024) defining what it means to BE a router kernel: a middleware `KernelBackend` (spec name `dynrt`) bundling the two role ports — `KernelRouter` (kernel name → downstream dispatch) and `UriKernelRegistry` (pattern+format → kernel) — with the whole routing flow as the port's default `route_cell` method
- the DEFAULT adapters: `DefaultMdUriRouterKernel` (the pure proxy) and `PatternUriKernelRegistry` (uri-matcher patterns + format tokens, XOR within a dimension, AND across dimensions, first match wins, registration order)
- in-band stamping: `dynrt://md-uri-router-kernel/proxied-by?chain=…&target=…` wrapped in `<!--dynrt-stamp-start/end-->` — multi-hop cells route the next un-stamped directive on the way back; only when ALL directives are stamped is there nothing left to route (loop guard)
- directive helper HOFs over a cell (`src/domain/directives.rs`): `extract_cell`, `first_unstamped`, `unstamped(_matching)`, `stamped_directives(_matching)`, `stamp_directive`, `insert_stamp`, `render_cell`, `strip_stamped`, … (`StampedDirective.index` = the vec index, the occurrence identity for duplicate uri+format tags)
- server adapters (`src/adapters/kernel/`): `ServerKernelRouter<M: KernelManager>` (the async `KernelRouter` over any kernel manager, `DefaultKernelManager` by default — downstream kernels are ordinary server kernels), `MdUriRouterKernelProvisioner` (launches the `dynrt` proxy + registered downstream specs), `compose_local_server`
- an envelope-metadata cache of the parsed directives (`dynrt.directives`, feature `serde-json`) so downstream kernels need not re-parse the markdown

Use cases:

- the `dynrt` kernelspec in every dyn-rt notebook: one cell can hop through several kernels (fn invocation, reference lookup, …) via multiple directives
- hot-switching kernels per execution inside a single markdown code cell
- any URI-addressed routing over markdown code cells; downstream kernels speak the same `KernelBackend` port whether session-bound or proxied

## Kernel classification: middleware vs endpoint

This crate is a **middleware kernel**. dyn-rt's kernel classification grammar
has exactly two classes (a behavioral distinction, not a different port — both
implement the server's `KernelBackend`):

- **middleware kernels** never execute a cell. They transform the request —
  stamp / inject / rewrite the code cell, update envelope metadata — and pass
  it on, typically back to the `dynrt` router for the next hop. The stamp chain
  (`?chain=…`) is their loop guard and record of the middleware path.
  `dyn-rt-md-uri-router-kernel` is the canonical middleware (routing by URI
  pattern); `key-router-kernel` is another (key-based reference
  resolution).
- **endpoint (leaf) kernels** execute the cell and produce the outputs:
  `execute_result` / `error` iopub broadcasts + the `execute_reply`. They never
  route. `dyn-rt-fn-kernel` is one.

Why the distinction matters: a middleware's contract is "return the same or an
updated message onward" (it may also short-circuit with a reply), while an
endpoint's contract is "produce execution outputs". Both are ordinary server
kernels — session-bound or proxied identically — so the router treats them
uniformly; only their behavior differs. This crate: pure middleware, it only
stamps and forwards.

## What it means to be a md-uri-router-kernel

A md-uri-router-kernel is not one object — it is **two role ports plus a kernel
engine**, bundled by **one composite port** (ADR 0024):

```
UriRouterKernel  (composite port: what it means to BE a router kernel)
├── KernelRouter        kernel name → downstream dispatch
├── UriKernelRegistry   (uri pattern, format) → kernel spec name
└── KernelBackend       the kernel engine (info / handle / interrupt / shutdown)
```

Each part, what it does, and where its full example lives:

### 1. `KernelRouter` — the downstream dispatch port

- does: `route(kernel_name, message, ctx) -> KernelReply` — start-or-get the
  running kernel of that spec and dispatch the message exactly like a
  session-bound kernel, so the downstream cannot tell it was proxied.
- default: [`ServerKernelRouter`](#serverkernelrouter) over the server's
  kernel manager (`KernelManager::dispatch_by_name`, default type
  `DefaultKernelManager`).

### 2. `UriKernelRegistry` — pattern + format → kernel resolution

- does: `register(uri_patterns, formats, kernel)` (at least one dimension),
  `find(uri, format) -> Option<kernel spec name>`. Matching: XOR within a
  dimension, AND across dimensions; first matching entry wins.
- default: [`PatternUriKernelRegistry`](#patternurikernelregistry)
  (uri-matcher patterns via `dyn-rt-uri-matcher` + format tokens).

### 3. `KernelBackend` — the kernel engine (shared with every kernel crate)

- methods: `info()`, `handle(request, ctx) -> KernelReply { reply, broadcasts }`,
  `interrupt()`, `shutdown(restart)`. The composite port's default
  `route_cell` drives one `execute_request` through the routing flow.

### 4. `UriRouterKernel` — the composite port that bundles 1–3

- `trait UriRouterKernel: KernelBackend` with accessors `router()`,
  `registry()`, `instance_id()`, `parser()`, a hook `on_forwarded(..)`, and
  the default method `route_cell(request, ctx)` — the whole routing flow:
  parse the cell → first UN-stamped directive → resolve via the registry
  (self-route refused) → stamp in-band → re-render → `on_forwarded` hook →
  forward the original message through the router. Any type implementing the
  role ports + `KernelBackend` gets the flow with
  `impl UriRouterKernel for X { .. }` — that is the whole point: a custom
  router (different transport, extra middleware behavior) implements the same
  port and is a full router kernel.
- default adapter: [`DefaultMdUriRouterKernel`](#defaultmdurirouterkernel)
  in `src/adapters/kernel/default.rs`.

## Contents

- [Kernel classification: middleware vs endpoint](#kernel-classification-middleware-vs-endpoint)
- [What it means to be a md-uri-router-kernel](#what-it-means-to-be-a-md-uri-router-kernel)
- [dyn-rt-md-uri-router-kernel](#dyn-rt-md-uri-router-kernel)
  - [Contents](#contents)
  - [Directives in code cells (`dyn-rt-md-directive`)](#directives-in-code-cells-dyn-rt-md-directive)
  - [Routing syntax added to the markdown: the stamp](#routing-syntax-added-to-the-markdown-the-stamp)
  - [`src/domain/kernel.rs`](#srcdomainkernelrs)
    - [`STAMP_URI`, `stamp_uri`, `STAMP_START_COMMENT`, `STAMP_END_COMMENT`, `DIRECTIVES_CACHE_KEY`](#stamp_uri-stamp_uri-stamp_start_comment-stamp_end_comment-directives_cache_key)
    - [`KERNEL_SPEC_NAME`](#kernel_spec_name)
    - [`UriKernelRegistry` (port)](#urikernelregistry-port)
    - [`KernelRouter` (port)](#kernelrouter-port)
    - [`UriRouterKernel` (composite port, ADR 0024)](#urirouterkernel-composite-port-adr-0024)
      - [example(s)](#examples)
  - [`src/domain/directives.rs`](#srcdomaindirectivesrs)
    - [`extract_cell`](#extract_cell)
    - [`stamp_directive`](#stamp_directive)
    - [stamp queries](#stamp-queries)
    - [AST surgery](#ast-surgery)
      - [example(s)](#examples-1)
  - [`src/adapters/kernel/mod.rs`](#srcadapterskernelmodrs)
    - [`ServerKernelRouter`](#serverkernelrouter)
    - [`MdUriRouterKernelProvisioner`](#mdurirouterkernelprovisioner)
    - [`compose_local_server`](#compose_local_server)
      - [example(s)](#examples-2)
  - [`src/adapters/kernel/default.rs`](#srcadapterskerneldefaultrs)
    - [`DefaultMdUriRouterKernel`](#defaultmdurirouterkernel)
      - [example(s)](#examples-3)
  - [`src/adapters/kernel/pattern_registry.rs`](#srcadapterskernelpattern_registryrs)
    - [`PatternUriKernelRegistry`](#patternurikernelregistry)
      - [example(s)](#examples-4)
  - [`src/adapters/envelope_cache.rs`](#srcadaptersenvelope_cachers)
    - [`cache_directives` / `cached_directives`](#cache_directives--cached_directives)
      - [example(s)](#examples-5)
  - [`src/error.rs`](#srcerrorrs)
    - [`MdUriRouterKernelError`](#mdurirouterkernelerror)
      - [example(s)](#examples-6)
  - [Setting up a router kernel, step by step](#setting-up-a-router-kernel-step-by-step)

## Directives in code cells (`dyn-rt-md-directive`)

A **directive** is a fenced code block in a code cell's markdown whose info
string is `<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>`
(url-like) — the URI (RFC 3986, parsed by `dyn-rt-uri`) is the request line,
the format token is the body's content type (required), the fenced literal is
the optional body. The generic machinery (extraction, `Directives` +
`DirectiveQuery`, serde payloads) lives in
[`dyn-rt-md-directive`](../md-directive); this kernel adds the routing semantics
on top: the FIRST UN-STAMPED directive's URI + format are matched against the
`UriKernelRegistry`, then the directive is stamped in-band and the whole cell
is forwarded downstream.

The same cell as markdown, as it would be written in a notebook code cell:

````markdown
# demo cell

```toml dynrt://fn-kernel/invoke
fn_name = "add"

[arguments.a]
type = "value"
value = 20
```

```text mailto:team@example.com

```
````

```rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_uri_router_kernel::domain::directives::{first_unstamped, stamp_directives, unstamped};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!(
    "# demo cell\n\n{F}toml dynrt://fn-kernel/invoke\nfn_name = \"add\"\n{F}\n\n{F}text mailto:team@example.com\n{F}\n"
);

let set = extract(&cell).unwrap();
assert_eq!(set.len(), 2); // every URI-tagged fence is a directive
let uris: Vec<String> = set
    .iter()
    .map(|d| format!("{} {} body={}", d.format, d.uri.to_uri_string(), d.has_body()))
    .collect();
assert_eq!(
    uris,
    vec![
        "toml dynrt://fn-kernel/invoke body=true".to_string(),
        "text mailto:team@example.com body=false".to_string(), // empty fence = pure-URI directive
    ]
);

// the routing cursor: first un-stamped directive; stamp directives never count
assert_eq!(
    first_unstamped(&set).unwrap().uri.to_uri_string(),
    "dynrt://fn-kernel/invoke"
);
assert_eq!(unstamped(&set).count(), 2);
assert_eq!(stamp_directives(&set).len(), 0); // nothing stamped yet
```

## Routing syntax added to the markdown: the stamp

The router adds exactly ONE thing to a routed cell: a **stamp** placed in-band
right next to the directive it routed. Given a cell whose first un-stamped
directive is routed, the stamped cell looks like this (shown as written):

````markdown
<!--dynrt-stamp-start-->

```toml dynrt://echo/run?op=run
x = 1
```

```text dynrt://md-uri-router-kernel/proxied-by?chain=router-1&target=dynrt://echo/run?op%3Drun

```

<!--dynrt-stamp-end-->
````

Anatomy, in full:

- `<!--dynrt-stamp-start-->` / `<!--dynrt-stamp-end-->` — html comment boundary
  (`STAMP_START_COMMENT` / `STAMP_END_COMMENT`) wrapping the stamped section:
  the routed directive's fence (unchanged) plus the stamp fence.
- The stamp fence is a **pure-URI directive** (empty body) at address
  `dynrt://md-uri-router-kernel/proxied-by` (`STAMP_URI`): its path is the
  identity, its query is data — `chain` = comma-separated proxy instance ids
  in hop order (each router instance appends its own `instance_id`), `target` =
  the stamped directive's full URI string (query included; pct-encoded by the
  `Uri` builder where the query charset requires it, e.g. `&`/`=` inside a
  value).
- The stamp is built by `stamp_directive(chain, target)` and inserted by
  `insert_stamp(arena, root, target_directive, stamp)`; `render_cell` re-renders
  the whole cell to markdown.

Processing expectations (what the router does with a cell it receives):

1. Extract all directives. The routing cursor is `first_unstamped` — stamp
   directives themselves never count, and any directive whose full URI equals a
   stamp's `target` counts as stamped (note: duplicates with the SAME uri are
   all considered stamped; `StampedDirective.index` — the vec position — is the
   occurrence identity when querying).
2. The first un-stamped directive's URI + format token are matched against the
   `UriKernelRegistry` (XOR within a dimension, AND across; first match wins).
   - no directive at all, or all stamped → `NoMatchingKernel` error ("nothing
     left to route" is also the loop guard: every hop stamps one more directive,
     so a cycle terminates in an error instead of looping);
   - resolved kernel == `dynrt` (its own spec) → `SelfRoute` error;
   - no registry entry matches → `NoMatchingKernel` error.
3. The matched directive is stamped (chain = latest chain + this instance),
   the cell re-rendered, and the ORIGINAL message forwarded with the stamped
   code to the target kernel through the `KernelRouter` port — downstream
   kernels are ordinary server kernels and cannot tell they were proxied.
4. The forwarded cell's directives are cached in the envelope metadata under
   `dynrt.directives` (`DIRECTIVES_CACHE_KEY`, JSON) via
   `adapters::envelope_cache::cache_directives`, so downstream kernels can read
   `cached_directives(&msg.envelope.metadata)` instead of re-parsing the markdown.
5. When a cell comes BACK to a router (multi-hop), step 1 routes the NEXT
   un-stamped directive. `silent` requests clear the broadcasts of the reply.

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::parse;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_md_uri_router_kernel::domain::directives::{
    all_stamped, extract_cell, first_unstamped, insert_stamp, render_cell, stamp_directive,
    stamped_directives,
};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!(
    "{F}toml dynrt://echo/run?op=run\nx = 1\n{F}\n\n{F}toml dynrt://fn/invoke\nfn_name = \"add\"\n{F}\n"
);

let parser = ComrakParser::new();
let set = extract_cell(&parser, &cell).unwrap();
let first = first_unstamped(&set).unwrap().clone();
assert_eq!(first.uri.to_uri_string(), "dynrt://echo/run?op=run");

// stamp the first directive in-band and re-render
let arena: Arena<AstNode> = Arena::new();
let root = parse(&parser, &arena, &cell).unwrap();
let stamp = stamp_directive(&["router-1".to_string()], &first.uri);
insert_stamp(&arena, root, &first, &stamp).unwrap();
let stamped = render_cell(&parser, &arena, root).unwrap();

// the stamp is visible in the markdown: boundary comments + pure-URI stamp fence
assert!(stamped.contains("<!--dynrt-stamp-start-->"));
assert!(stamped.contains("<!--dynrt-stamp-end-->"));
assert!(stamped.contains("dynrt://md-uri-router-kernel/proxied-by?chain=router-1"));
assert!(stamped.contains("target=dynrt://echo/run?op%3Drun")); // "=" in the value is pct-encoded

// re-extract: the stamp pairs with its target; the second directive is next
let set2 = extract_cell(&parser, &stamped).unwrap();
let sd = stamped_directives(&set2).next().unwrap();
assert_eq!(sd.chain, vec!["router-1".to_string()]);
assert_eq!(sd.directive.uri.to_uri_string(), "dynrt://echo/run?op=run");
assert_eq!(sd.index, 0);
assert_eq!(
    first_unstamped(&set2).unwrap().uri.to_uri_string(),
    "dynrt://fn/invoke"
);
assert!(!all_stamped(&set2));
```

## `src/domain/kernel.rs`

The in-band stamp address/boundaries, the envelope cache key, the kernelspec
name, the two role ports, and the composite `UriRouterKernel` port (ADR 0024).
The generic directive machinery lives in `dyn-rt-md-directive`; pattern matching
in `dyn-rt-uri-matcher`; this crate adds the routing semantics on top.

### `STAMP_URI`, `stamp_uri`, `STAMP_START_COMMENT`, `STAMP_END_COMMENT`, `DIRECTIVES_CACHE_KEY`

- represent: the stamp directive's absolute-URI address (`dynrt://md-uri-router-kernel/proxied-by`, query carries `chain` + `target`), its parsed form, the html-comment boundary markers, and the envelope metadata key caching parsed directives as JSON

#### example(s)

```rust
use dyn_rt_md_uri_router_kernel::domain::kernel::{
    DIRECTIVES_CACHE_KEY, STAMP_END_COMMENT, STAMP_START_COMMENT, STAMP_URI, stamp_uri,
};

assert_eq!(STAMP_URI, "dynrt://md-uri-router-kernel/proxied-by");
assert_eq!(stamp_uri().to_uri_string(), STAMP_URI);
assert_eq!(STAMP_START_COMMENT, "<!--dynrt-stamp-start-->");
assert_eq!(STAMP_END_COMMENT, "<!--dynrt-stamp-end-->");
assert_eq!(DIRECTIVES_CACHE_KEY, "dynrt.directives");
```

### `KERNEL_SPEC_NAME`

- represents: the kernelspec name the router answers to (`"dynrt"`); routing a cell to this name is refused (`SelfRoute`) — it would recurse into the proxy

### `UriKernelRegistry` (port)

- represents: the registry mapping (uri pattern, format) pairs to kernel spec names; override-able — the router holds an `Arc<dyn UriKernelRegistry>` and exposes it
- methods: `register(uri_patterns, formats, kernel)` (at least one dimension required), `register_uri(pattern, kernel)`, `register_format(format, kernel)`, `find(uri, format) -> Option<String>`, `len`/`is_empty`
- matching semantics: XOR within a dimension, AND across dimensions (when both declared, both must match the SAME directive); entries tried in registration order, first match wins

### `KernelRouter` (port)

- represents: the server-side kernel registry the router proxies into
- method: `async route(kernel_name, message, ctx) -> KernelReply` (ADR 0025) — start-or-get the kernel of that spec and dispatch exactly like a session-bound kernel; async so the downstream kernel may be local OR remote, and the downstream cannot tell it was proxied

### `UriRouterKernel` (composite port, ADR 0024)

- `trait UriRouterKernel: KernelBackend` — what it means to BE a router kernel; bundles the two role ports above without merging them, and supplies the routing flow (`async route_cell`) as a default method
- accessors: `router() -> &Arc<dyn KernelRouter>`, `registry() -> &Arc<dyn UriKernelRegistry>`, `instance_id() -> &str`, `parser() -> &dyn MarkdownParser`
- hook: `on_forwarded(&mut forwarded, stamped_code) -> Result<(), ServerError>` — called just before routing (default no-op; the default adapter writes the `dynrt.directives` envelope cache here)
- default method: `route_cell(request, ctx) -> Result<KernelReply, ServerError>` — parse the cell, take the FIRST UN-STAMPED directive, resolve via the registry (self-route refused), stamp it in-band, re-render, run `on_forwarded`, forward the original message through the router; `silent` requests clear the broadcasts. Any type implementing `KernelBackend` + the accessors gets this flow with `impl UriRouterKernel for X { .. }` — see the executed example in [`src/adapters/kernel/default.rs`](#srcadapterskerneldefaultrs)

#### example(s)

```rust
use dyn_rt_md_uri_router_kernel::domain::kernel::KERNEL_SPEC_NAME;

assert_eq!(KERNEL_SPEC_NAME, "dynrt");
```

## `src/adapters/kernel/mod.rs`

The jupyter-server kernel adapters: the `KernelRouter` over the server's kernel
manager, the provisioner that launches the `dynrt` proxy plus registered
downstream kernels, and the composition helper.

### `ServerKernelRouter`

- represents: the `KernelRouter` port over any `KernelManager` (`DefaultKernelManager` by default) — `new(manager)`, `route` = `dispatch_by_name`

### `MdUriRouterKernelProvisioner`

- represents: the `KernelProvisioner` serving the `dynrt` router spec and delegating other registered specs to their factories; owns the shared `UriKernelRegistry`
- methods: `new()`, `registry() -> Arc<dyn UriKernelRegistry>` (register entries directly through it), `set_router(Arc<dyn KernelRouter>)`, `register_kernel(spec, factory)` — seeds the registry from the spec's `uri_patterns` / `formats` metadata when present
- `BackendFactory` = `Box<dyn Fn() -> Box<dyn KernelBackend>>`

### `compose_local_server`

- represents: wires the two together — builds the `DefaultJupyterServer` with the provisioner, then sets the `ServerKernelRouter` over the server's kernel manager as the provisioner's router

#### example(s)

```rust
// examples run inside an async context (#[tokio::main] / #[tokio::test]); port calls are .await
use dyn_rt_jupyter_client::adapters::client::local::LocalTransport;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::ServerError;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ExecutionContext, KernelBackend, KernelInfo, KernelReply, KernelSpec,
    LanguageInfo,
};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_local_server,
};
use dyn_rt_reflect::entity_map;
use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, PROTOCOL_VERSION};
use dyn_rt_reflect::box_reflect;

struct EchoKernel;
#[async_trait::async_trait(?Send)]
impl KernelBackend for EchoKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: PROTOCOL_VERSION.to_string(),
            implementation: "echo".to_string(),
            language_info: LanguageInfo {
                name: "echo".to_string(),
                version: "0.1".to_string(),
                mimetype: "text/plain".to_string(),
                file_extension: ".echo".to_string(),
            },
            banner: "echo".to_string(),
        }
    }
    async fn handle(&mut self, request: &Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        Ok(KernelReply {
            reply: Some(Message {
                envelope: reply_envelope(
                    &request.envelope,
                    msg::EXECUTE_REPLY,
                    box_reflect(entity_map! { "status" => "ok".to_string() }),
                ),
                channel: Channel::Shell,
            }),
            broadcasts: Vec::new(),
        })
    }
    async fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    async fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

// register a downstream kernel; its spec metadata seeds the shared registry
let provisioner = MdUriRouterKernelProvisioner::new();
provisioner
    .register_kernel(
        KernelSpec {
            name: "echo".to_string(),
            display_name: "Echo".to_string(),
            language: "echo".to_string(),
            metadata: entity_map! {
                "uri_patterns" => vec!["dynrt://echo/**".to_string()],
                "formats" => vec!["toml".to_string()],
            },
        },
        || Box::new(EchoKernel),
    )
    .unwrap();

let server = compose_local_server(provisioner);
let client = DefaultJupyterClient::new(LocalTransport::new(server), "client-session", "tester");

// a session on an empty notebook boots the "dynrt" router kernel by default
client
    .save_contents(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    ).await
    .unwrap();
let session = client.open_session("demo.ipynb", None).await.unwrap();
assert_eq!(session.kernel.name, "dynrt");

// a cell whose first directive matches dynrt://echo/** + toml is routed to echo
const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://echo/run?op=run\nx = 1\n{F}\n");
let outcome = client
    .execute(&session.kernel.id, &code, "cell-1", &session.id).await
    .unwrap();
assert_eq!(outcome.reply.envelope.header.msg_type, msg::EXECUTE_REPLY);
```

## `src/adapters/envelope_cache.rs`

The envelope metadata cache (feature `serde-json`, default on): the router
writes the forwarded cell's parsed directives as a JSON string under
`DIRECTIVES_CACHE_KEY` so downstream kernels need not re-parse the markdown.
Uniform for in-process (`EntityMap`) and wire (JSON metadata) transports.

### `cache_directives` / `cached_directives`

- represent: writing `set` into envelope `metadata` as JSON, and reading it back — `None` when absent/malformed (callers then parse the code themselves)

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_md_uri_router_kernel::adapters::envelope_cache::{cache_directives, cached_directives};
use dyn_rt_md_uri_router_kernel::domain::directives::extract_cell;
use dyn_rt_md_uri_router_kernel::domain::kernel::DIRECTIVES_CACHE_KEY;
use dyn_rt_reflect::EntityMap;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://echo/run\nx = 1\n{F}\n");

let parser = ComrakParser::new();
let set = extract_cell(&parser, &code).unwrap();

let mut metadata = EntityMap::new();
cache_directives(&mut metadata, &set).unwrap();
assert!(metadata.get_str(DIRECTIVES_CACHE_KEY).is_some());

let back = cached_directives(&metadata).unwrap();
assert_eq!(back.len(), 1);
assert_eq!(
    back.iter().next().unwrap().uri.to_uri_string(),
    "dynrt://echo/run"
);

// absent or malformed -> None
assert!(cached_directives(&EntityMap::new()).is_none());
```

## `src/domain/directives.rs`

Cell extraction and the stamp helpers: parse a code cell's markdown, find the
first un-stamped directive, stamp it in-band, re-render, and query stamped /
un-stamped directives (lazy iterators — HOFs apply; the vec index is the
occurrence identity for duplicate uri+format tags).

### `extract_cell`

- represents: parsing a code cell's markdown into its `Directives` (`parser`, `code`)

### `stamp_directive`

- represents: building the pure-URI stamp directive for a routed directive — address `dynrt://md-uri-router-kernel/proxied-by`, query `chain=<ids>` (comma-separated, hop order) and `target=<the stamped directive's uri>`; built with the `Uri` builder

### stamp queries

- `stamp_directives(set)` — all stamp directives in the cell
- `stamp_targets(set)` — the `target` params (URIs of already-routed directives)
- `stamp_chains(set)` — the `chain` params (proxy instance ids per hop)
- `is_stamp_directive(d)` / `is_stamped(d, set)` — stamp check / target check
- `unstamped(set)` / `first_unstamped(set)` / `all_stamped(set)` — the routing cursor
- `unstamped_matching(set, uri, format)` / `stamped_matching(set, uri, format)` — lazy filtered iterators (uri = scheme+authority+path match)
- `stamped_directives(set)` — lazy iterator of `StampedDirective { directive, stamp, chain, index }`

### AST surgery

- `insert_stamp(arena, root, target, stamp)` — inserts the stamp fence right after `target`'s fence, wrapped in the html-comment boundary
- `render_cell(parser, arena, root)` — renders the tree back to markdown
- `strip_stamped(parser, code)` — detaches every stamped section and re-renders the rest (for downstream kernels that want the cell without routing scaffolding)

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::parse;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_md_uri_router_kernel::domain::directives::{
    all_stamped, extract_cell, first_unstamped, insert_stamp, render_cell, stamp_directive,
    stamped_directives, strip_stamped, unstamped, unstamped_matching,
};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://echo/run\nx = 1\n{F}\n\n{F}toml dynrt://fn-kernel/invoke\ny = 2\n{F}\n");

let parser = ComrakParser::new();
let set = extract_cell(&parser, &code).unwrap();
assert_eq!(set.len(), 2);
let first = first_unstamped(&set).unwrap().clone();
assert_eq!(first.uri.to_uri_string(), "dynrt://echo/run");

// stamp the first directive in-band and re-render the cell
let arena: Arena<AstNode> = Arena::new();
let root = parse(&parser, &arena, &code).unwrap();
let stamp = stamp_directive(&["instance-1".to_string()], &first.uri);
insert_stamp(&arena, root, &first, &stamp).unwrap();
let stamped_code = render_cell(&parser, &arena, root).unwrap();
assert!(stamped_code.contains("dynrt-stamp-start"));
assert!(stamped_code.contains("dynrt://md-uri-router-kernel/proxied-by?chain=instance-1"));

let set2 = extract_cell(&parser, &stamped_code).unwrap();
let sd = stamped_directives(&set2).next().unwrap();
assert_eq!(sd.chain, vec!["instance-1".to_string()]);
assert_eq!(sd.directive.uri.to_uri_string(), "dynrt://echo/run");
assert_eq!(sd.index, 0); // position in the cell's directive vec
// the second directive is still un-stamped: a returning cell routes it next
assert_eq!(unstamped(&set2).count(), 1);
assert_eq!(
    first_unstamped(&set2).unwrap().uri.to_uri_string(),
    "dynrt://fn-kernel/invoke"
);
assert!(!all_stamped(&set2));

// strip_stamped removes the stamped section, leaving the un-routed directive
let stripped = strip_stamped(&parser, &stamped_code).unwrap();
let set3 = extract_cell(&parser, &stripped).unwrap();
assert_eq!(set3.len(), 1);
assert_eq!(set3.iter().next().unwrap().body.as_deref(), Some("y = 2"));

// duplicate uri+format tags: unstamped_matching sees every occurrence,
// and StampedDirective.index (the vec position) is the occurrence identity
let dup = format!("{F}toml dynrt://echo/run\na\n{F}\n\n{F}toml dynrt://echo/run\nb\n{F}\n");
let set_dup = extract_cell(&parser, &dup).unwrap();
assert_eq!(unstamped_matching(&set_dup, "dynrt://echo/run", "toml").count(), 2);
```

## `src/adapters/kernel/pattern_registry.rs`

The default `UriKernelRegistry` implementation.

### `PatternUriKernelRegistry`

- represents: a registration-ordered list of entries, each with parsed uri patterns (via `dyn-rt-uri-matcher`) and/or format tokens, mapped to a kernel spec name
- matching: within a dimension XOR (any pattern matches / format membership), across dimensions AND (both must match the same directive); first matching entry wins
- interior mutability (`Mutex`) so registration works through the shared `Arc<dyn UriKernelRegistry>` the router/provisioner exposes

#### example(s)

```rust
use dyn_rt_md_uri_router_kernel::adapters::kernel::PatternUriKernelRegistry;
use dyn_rt_md_uri_router_kernel::domain::kernel::UriKernelRegistry;
use dyn_rt_uri::application::parse as parse_uri;
use dyn_rt_uri::domain::{Uri, UriReference};

fn abs(input: &str) -> Uri {
    match parse_uri(input).unwrap() {
        UriReference::Absolute(u) => u,
        _ => panic!("expected absolute URI"),
    }
}

let registry = PatternUriKernelRegistry::new();
registry.register(&["dynrt://echo/**"], &["toml"], "echo").unwrap();
registry.register_uri("dynrt://fn-kernel/*", "fn").unwrap();
registry.register_format("nuon", "nuon-kernel").unwrap();
assert_eq!(registry.len(), 3);

// pattern + format entry: BOTH dimensions must match the same directive
assert_eq!(
    registry.find(&abs("dynrt://echo/run?op=run"), "toml"),
    Some("echo".to_string())
);
assert_eq!(registry.find(&abs("dynrt://echo/run"), "json"), None); // format mismatch
// pattern-only entry matches any format
assert_eq!(
    registry.find(&abs("dynrt://fn-kernel/invoke"), "toml"),
    Some("fn".to_string())
);
// format-only entry matches any uri
assert_eq!(
    registry.find(&abs("mailto:a@b.c"), "nuon"),
    Some("nuon-kernel".to_string())
);

// invalid registration: neither a uri pattern nor a format
assert!(registry.register(&[], &[], "x").is_err());
```

## `src/adapters/kernel/default.rs`

The DEFAULT `UriRouterKernel` adapter: the router kernel itself — a PURE PROXY `KernelBackend` whose language is markdown. The routing flow is the composite port's default `route_cell`; this adapter adds the concrete parser, bookkeeping counters, and the `on_forwarded` hook that writes the envelope cache.

### `DefaultMdUriRouterKernel`

- represents: the proxy — `new(router: Arc<dyn KernelRouter>, registry: Arc<dyn UriKernelRegistry>)`; implements the composite `UriRouterKernel` port (accessors `router()` / `registry()` / `instance_id()` / `parser()`) plus `KernelBackend`
- accessors: `registry_handle()` (shared `Arc` — register through it), `set_registry(...)` (swap wholesale), `execution_count()`, `interrupted()`, `shutdowns()`
- behavior on `execute_request`: `handle` runs the port's default `route_cell` — parse the code, take the FIRST UN-STAMPED directive (uri + format are the kernel config), resolve via the registry, stamp that directive in-band, re-render, cache the parsed directives in the envelope metadata via `on_forwarded` (feature `serde-json`), and forward the original message with the stamped code through the router; `silent` requests clear the broadcasts

#### example(s)

```rust
use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_protocol::application::{execute_request, parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::ServerError;
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelReply,
};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{DefaultMdUriRouterKernel, PatternUriKernelRegistry};
use dyn_rt_md_uri_router_kernel::domain::kernel::{KERNEL_SPEC_NAME, KernelRouter, UriKernelRegistry, UriRouterKernel};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

/// A recording router: captures (kernel name, forwarded code) per route.
struct RecordingRouter {
    seen: Mutex<Vec<(String, String)>>,
}
#[async_trait::async_trait(?Send)]
impl KernelRouter for RecordingRouter {
    async fn route(&self, kernel_name: &str, message: Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        let content = message
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .unwrap();
        let exec = parse_execute_request(content).unwrap();
        self.seen
            .lock()
            .unwrap()
            .push((kernel_name.to_string(), exec.code.clone()));
        Ok(KernelReply {
            reply: Some(Message {
                envelope: reply_envelope(
                    &message.envelope,
                    msg::EXECUTE_REPLY,
                    box_reflect(entity_map! { "status" => "ok".to_string() }),
                ),
                channel: Channel::Shell,
            }),
            broadcasts: Vec::new(),
        })
    }
}

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://echo/run?op=run\nx = 1\n{F}\n");

let router = Arc::new(RecordingRouter { seen: Mutex::new(Vec::new()) });
let registry = Arc::new(PatternUriKernelRegistry::new());
registry.register_uri("dynrt://echo/**", "echo").unwrap();

let mut kernel = DefaultMdUriRouterKernel::new(router.clone(), registry);
assert_eq!(kernel.execution_count(), 0);

let req = execute_request(&code, "cell-1", "s1", "tester");
let reply = kernel.handle(&req, &ExecutionContext::default()).await.unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
assert_eq!(kernel.execution_count(), 1);

// the router forwarded the STAMPED cell to the resolved downstream kernel
let seen = router.seen.lock().unwrap();
assert_eq!(seen[0].0, "echo");
assert!(seen[0].1.contains("dynrt://md-uri-router-kernel/proxied-by"));
assert!(seen[0].1.contains("chain="));
assert!(seen[0].1.contains("target=dynrt%3A%2F%2Fecho%2Frun") || seen[0].1.contains("target=dynrt://echo/run"));
drop(seen);

// routing to the router's own spec is refused (recursion guard)
let registry2 = Arc::new(PatternUriKernelRegistry::new());
registry2.register_uri("dynrt://**", KERNEL_SPEC_NAME).unwrap();
let mut kernel2 = DefaultMdUriRouterKernel::new(router.clone(), registry2);
let err = kernel2.handle(&req, &ExecutionContext::default()).await.unwrap_err();
assert!(err.to_string().contains("own spec"));

// a cell with no directives at all -> NoMatchingKernel
let plain = execute_request("just text, no directive", "cell-2", "s1", "tester");
let err = kernel.handle(&plain, &ExecutionContext::default()).await.unwrap_err();
assert!(err.to_string().contains("no kernel matches"));
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `MdUriRouterKernelError`

- `Markdown { message }` — the code-cell markdown failed to parse/render (`From<MarkdownError>` and `From<MdDirectiveError>`)
- `NoMatchingKernel { message }` — no kernel could be resolved: the cell has no (un-stamped) directive, or no registry entry matches the first un-stamped directive's URI + format
- `SelfRoute { name }` — the resolved kernel is the router's own spec (`dynrt`); routing there would recurse
- `InvalidPattern { value, message }` — a uri pattern string failed to parse at registration (`From<UriPatternError>`)
- `InvalidRegistration { message }` — a registration declared neither a uri pattern nor a format
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_md_uri_router_kernel::error::MdUriRouterKernelError;

let err = MdUriRouterKernelError::NoMatchingKernel {
    message: "cell has no directives to route on".to_string(),
};
assert_eq!(err.to_string(), "no kernel matches the cell: cell has no directives to route on");

let err = MdUriRouterKernelError::SelfRoute {
    name: "dynrt".to_string(),
};
assert_eq!(
    err.to_string(),
    "md-uri-router-kernel cannot route to its own spec: dynrt"
);

let err = MdUriRouterKernelError::InvalidPattern {
    value: "dynrt://{bad".to_string(),
    message: "unclosed alternation".to_string(),
};
assert!(err.to_string().contains("invalid uri pattern"));

let err = MdUriRouterKernelError::InvalidRegistration {
    message: "needs at least one uri pattern or format".to_string(),
};
assert!(err.to_string().contains("invalid registry registration"));
```

## Setting up a router kernel, step by step

To set up a md-uri-router-kernel you provide the parts in dependency order —
each step names the part, what it does, and the call:

1. **KernelRouter** — the downstream dispatch. Default:
   `ServerKernelRouter::new(server.kernels.clone())` over the server's
   `DefaultKernelManager` (built in step 4). Custom: implement the
   `KernelRouter` port (e.g. over a remote transport).
2. **UriKernelRegistry** — the pattern → kernel resolution. Default:
   `Arc::new(PatternUriKernelRegistry::new())`. Custom: implement the
   `UriKernelRegistry` port. Register entries with
   `registry.register(&["dynrt://echo/**"], &["toml"], "echo")` — or let
   step 5's spec metadata seed them.
3. **The router kernel** — `DefaultMdUriRouterKernel::new(router, registry)`
   (implements the composite `UriRouterKernel` port + `KernelBackend`). To write
   your own router instead: implement `KernelBackend` + the four `UriRouterKernel`
   accessors and add `impl UriRouterKernel for MyRouter {}` — the `route_cell`
   flow comes free.
4. **The server** — `compose_local_server(provisioner)` builds the
   `DefaultJupyterServer` around the provisioner and wires
   `ServerKernelRouter::new(server.kernels.clone())` back into it as the
   router. Building manually? `DefaultJupyterServer::new(Box::new(provisioner))`
   then `provisioner.set_router(Arc::new(ServerKernelRouter::new(server.kernels.clone())))`.
5. **Register downstream kernels** —
   `provisioner.register_kernel(KernelSpec { name: "echo", metadata:
entity_map!{ "uri_patterns" => vec!["dynrt://echo/**"], "formats" =>
vec!["toml"] }, .. }, || Box::new(EchoKernel))` — the server can launch the
   spec directly AND the router can route to it; the metadata seeds the shared
   registry (step 2).
6. **Drive it** — from a client: `DefaultJupyterClient::new(LocalTransport::new(server),
session, user)`, `client.open_session("demo.ipynb", None).await` boots the `dynrt`
   router (the default kernelspec), and `client.execute(kernel_id, code, cell_id,
session_id).await` routes the cell's first un-stamped directive downstream. The
   full executed flow (client → server → router → echo kernel) is the example in
   [`src/adapters/kernel/mod.rs`](#srcadapterskernelmodrs).

Complete minimal example (executed): see the `compose_local_server` example
under [`src/adapters/kernel/mod.rs`](#srcadapterskernelmodrs) — it registers an
`echo` spec whose `uri_patterns` metadata routes `dynrt://echo/**` + `toml`
cells, opens a session on the `dynrt` spec, and executes one directive cell end
to end.
