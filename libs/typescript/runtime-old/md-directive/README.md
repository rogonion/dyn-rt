# @dyn-rt/md-directive

The generic markdown-directive machinery (ADR 0018/0019): a **directive** is a
fenced code block in a code cell's markdown whose info string is
`<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>` (url-like).
The URI — parsed by `@dyn-rt/uri` per RFC 3986 — is the request line, the format
token is the body's content type (required), and the fenced literal is the
optional body (`undefined` = pure-URI directive). REST analogy: request line ↔
the absolute URI, `Content-Type` ↔ the format token, request body ↔ the
literal. Port of `libs/rust/runtime/md-directive`.

Features:

- scheme-agnostic: any absolute URI tags a fence (`dynrt://…`, `https://…`, `mailto:…`) — this module declares no scheme of its own
- `Directive` model + `parseCodeInfo` (info-string → `{ format, uri }`) + `DirectiveQuery` structured search (scheme / authority / authority-prefix / path / format / body-presence / query params)
- extraction into an Iterator-first `Directives` collection: a markdown `PostProcessor` (`DirectiveCollector`) gathers directives in document order, and every query returns a lazy generator — the iterator HOFs (`filter`/`map`/`find`/`count`/`next`/…) are the primary API
- typed payload (de)serialization (toml / json / yaml): `cast<T>()`, `directiveFromTyped` / `directivePure`, `DirectiveCell` to compose a whole code cell
- re-exports `@dyn-rt/uri` as the `uri` namespace

Use cases:

- the shared vocabulary for every kernel's directives: md-uri-router-kernel's proxy stamps, fn-kernel's `invoke` payloads, key-router-kernel's `lookup` payloads
- any markdown code cell that carries URI-addressed instructions alongside ordinary markdown
- constructing code cells programmatically (`DirectiveCell`) and reading them back (`extract`)

## Contents

- [@dyn-rt/md-directive](#dyn-rt-md-directive)
  - [Contents](#contents)
  - [`src/domain.ts`](#srcdomaints)
  - [`src/application.ts`](#srcapplicationts)
  - [`src/adapters/serde.ts`](#srcadaptersserdets)
  - [`src/error.ts`](#srcerrorts)
  - [`src/index.ts`](#srcindexts)

## `src/domain.ts`

The directive model. A fence without a format token is plain code, not a
directive; only ABSOLUTE URIs tag a fence (relative refs and scheme-less
tokens are not tags).

### `Directive` + `directive()`

- represents: one directive — `uri: Uri` (the request line, always absolute), `format: string` (the code-block type / body content type, required), `body: string | undefined` (the trimmed fenced literal; `undefined` = pure-URI)
- methods: `hasBody()`, `is(uriStr)` (same-target check against an absolute URI string — scheme+authority+path equal, query/body ignored), `toFence()` (spaced render), `toFenceUrl()` (url-like render), `bodyReflect()` (body parsed as the declared format into a reflect tree)
- `directive(uri, format, body)` is the constructor (the Rust struct literal)

#### example(s)

````ts
import { parse } from "@dyn-rt/uri";
import { directive } from "@dyn-rt/md-directive";

function abs(input: string) {
  const r = parse(input);
  if (!("Absolute" in r)) throw new Error("absolute");
  return r.Absolute;
}

const d = directive(abs("dynrt://fn-kernel/invoke"), "toml", 'fn_name = "compute"');
d.hasBody(); // true
d.is("dynrt://fn-kernel/invoke?op=run"); // true — query/body are data, not identity
d.toFence(); // "```toml dynrt://fn-kernel/invoke\nfn_name = \"compute\"\n```\n"
d.toFenceUrl(); // "```toml?dynrt://fn-kernel/invoke\nfn_name = \"compute\"\n```\n"

const pure = directive(abs("mailto:ada@example.com"), "text", undefined);
pure.toFence(); // "```text mailto:ada@example.com\n```\n"
````

### `parseCodeInfo`, `sameTarget`

- `parseCodeInfo(info)` — parses a fenced block's info string into `{ format, uri } | undefined`; the format token is required, the URI is the first token's `?`-query (url-like) or a later whitespace token (spaced) that parses as an ABSOLUTE URI
- `sameTarget(a, b)` — scheme + authority + path equality

#### example(s)

```ts
import { parseCodeInfo, sameTarget } from "@dyn-rt/md-directive";
import { parse } from "@dyn-rt/uri";

function abs(input: string) {
  const r = parse(input);
  if (!("Absolute" in r)) throw new Error("absolute");
  return r.Absolute;
}

parseCodeInfo("toml dynrt://fn-kernel/invoke?op=run"); // { format: "toml", uri: Uri }
parseCodeInfo("toml?dynrt://fn-kernel/invoke"); // url-like form
parseCodeInfo("toml"); // undefined — no URI tag
parseCodeInfo("dynrt://no-format/x"); // undefined — no format token
parseCodeInfo("rust dynrt://a/b extra"); // { format: "rust", uri: … } — later token

const a = abs("dynrt://h/config?x=1");
const b = abs("dynrt://h/config");
sameTarget(a, b); // true — query is data, not identity
```

### `DirectiveQuery`

Composable query over a cell's directives; every set condition is ANDed in
`matches(directive)`. Dimensions: `scheme`, `authority` (full rendered
authority), `authorityPrefix` (dot-label prefix on the host), `path`
(single-segment), `format` (code-block type), `hasBody`, and `param(key, value?)`
(URI query params, percent-decoded; presence-only when value is omitted).

#### example(s)

````ts
import { DirectiveQuery, extract } from "@dyn-rt/md-directive";

const cell = extract('```toml dynrt://fn-kernel/invoke?op=run\nfn_name = "x"\n```\n\n```text mailto:ada@example.com\n```\n');
[...cell.search(new DirectiveQuery().scheme("dynrt").param("op", "run"))].length; // 1
[...cell.search(new DirectiveQuery().format("text").hasBody(false))].length; // 1 — the pure mailto directive
[...cell.byScheme("mailto")].map((d) => d.uri.scheme); // ["mailto"]
````

## `src/application.ts`

Extraction and the Iterator-first collection.

### `DirectiveCollector`, `extract`, `withParsed`

`DirectiveCollector` is the markdown `PostProcessor`: on every `code` node it
reconstructs the info string from `lang` + `meta`, runs `parseCodeInfo`, and
pushes the directive (body = trimmed literal, empty → pure-URI) in document
order. `extract(code)` parses with the default `MicromarkParser` and returns the
`Directives` set; `withParsed(parser, code, f)` additionally hands the AST root
to `f`.

#### example(s)

````ts
import { extract } from "@dyn-rt/md-directive";

const set = extract('# notes\n\n```toml dynrt://fn-kernel/invoke\nfn_name = "compute"\n```\n\n```rust\nfn main() {}\n```\n');
set.len(); // 1 — the plain rust fence is not a directive
set.asSlice()[0]!.format; // "toml"
set.asSlice()[0]!.body; // 'fn_name = "compute"'
````

### `Directives` (Iterator-first)

The directives of one code cell. `iter()` and every query (`search`,
`byScheme`, `byAuthority`, `byAuthorityPrefix`, `byPath`, `byQuery`,
`byFormat`, `withBody`) return lazy generators, so the iterator HOFs apply
directly; `get(uriStr)` returns the first directive targeting the absolute URI
(scheme+authority+path; query/body ignored). The set itself is iterable.

#### example(s)

````ts
import { Directives, DirectiveQuery } from "@dyn-rt/md-directive";

const code =
  [
    "```toml dynrt://md-router-kernel/config?op=run",
    'name = "echo"',
    "```",
    "",
    "```toml dynrt://fn-kernel/invoke",
    'fn_name = "compute"',
    "```",
    "",
    "```text dynrt://reference-router-kernel/lookup?op=resolve",
    "```",
  ].join("\n") + "\n";
const set = Directives.fromCode(code);

set.len(); // 3
[...set.iter()].map((d) => d.format); // ["toml", "toml", "text"]
set.get("dynrt://reference-router-kernel/lookup")!.hasBody(); // false — pure-URI wins by document order
[...set.byScheme("dynrt")].length; // 3
[...set.withBody(true)].length; // 2
[...set.search(new DirectiveQuery().scheme("dynrt").hasBody(true).param("op", "run"))].length; // 1
// iterator HOFs directly on the query result:
[...set.byFormat("toml")].filter((d) => d.hasBody()).map((d) => d.uri.path).length; // 2
[...set.iter()].find((d) => d.uri.scheme === "dynrt")!.format; // "toml"
````

## `src/adapters/serde.ts`

Body (de)serialization for the declared format (toml / json / yaml — the only
places the format libraries are used). Generic over the directive's target
shape: each consumer defines its own (e.g. a kernel's request struct).

### `cast` / `directiveFromTyped` / `directivePure` / `extractFirst`

- `cast<T>(directive)` — deserialize the body into `T` as the directive's format; throws `NoBody` on pure-URI directives
- `directiveFromTyped(uri, format, instance)` / `directivePure(uri, format)` — the construction side
- `extractFirst<T>(set, uriStr)` — first directive targeting `uri`, body cast to `T`; `undefined` when none targets it

#### example(s)

````ts
import { parse } from "@dyn-rt/uri";
import { extract, adapters } from "@dyn-rt/md-directive";

function abs(input: string) {
  const r = parse(input);
  if (!("Absolute" in r)) throw new Error("absolute");
  return r.Absolute;
}

interface Invoke {
  fn_name: string;
}
const uri = abs("dynrt://fn-kernel/invoke");
const d = adapters.directiveFromTyped(uri, "json", { fn_name: "compute" } satisfies Invoke);
d.toFence(); // '```json dynrt://fn-kernel/invoke\n{\n  "fn_name": "compute"\n}\n```\n'
adapters.cast<Invoke>(d); // { fn_name: "compute" }

const set = extract(d.toFence());
adapters.extractFirst<Invoke>(set, "dynrt://fn-kernel/invoke"); // { fn_name: "compute" }
````

### `toPayload` / `fromPayload` / `fenceOf` / `fenceUrlOf` / `DirectiveCell`

- `toPayload(instance, format)` / `fromPayload<T>(format, raw)` — body text ↔ typed shape (json: pretty `JSON.stringify`; yaml / toml via the format libraries); unknown format throws `PayloadSerialize` / `PayloadParse`
- `fenceOf(uri, instance, format)` / `fenceUrlOf(...)` — a single typed directive rendered as a fence (spaced / url-like)
- `DirectiveCell` — compose directives into a whole code-cell markdown: chainable `add(uri, format, instance)`, `addRaw(uri, format, body)`, `addPure(uri, format)`, then `toMarkdown()` (fences joined by blank lines); `Directives.fromCode(cell.toMarkdown())` is the inverse

#### example(s)

````ts
import { parse } from "@dyn-rt/uri";
import { adapters, Directives } from "@dyn-rt/md-directive";

function abs(input: string) {
  const r = parse(input);
  if (!("Absolute" in r)) throw new Error("absolute");
  return r.Absolute;
}

const cell = adapters.DirectiveCell.new()
  .add(abs("dynrt://md-router-kernel/config"), "toml", { name: "echo", tags: ["demo"] })
  .addRaw(abs("dynrt://fn-kernel/invoke"), "json", '{"fn_name":"compute"}')
  .addPure(abs("mailto:ada@example.com"), "text");

const markdown = cell.toMarkdown();
// ```toml dynrt://md-router-kernel/config
// name = "echo"
// tags = ["demo"]
// ```
//
// ```json dynrt://fn-kernel/invoke
// {"fn_name":"compute"}
// ```
//
// ```text mailto:ada@example.com
// ```

const back = Directives.fromCode(markdown);
back.len(); // 3
adapters.fenceUrlOf(abs("dynrt://h/x"), { a: 1 }, "json").startsWith("```json?dynrt://h/x"); // true
````

## `src/error.ts`

`MdDirectiveError` — the module's closed error vocabulary (a class with a
`kind` discriminant). Kinds:

- `Markdown` — the code-cell markdown failed to parse
- `NoBody` — a payload operation on a pure-URI directive (carries `uri`)
- `PayloadParse` / `PayloadSerialize` — body (de)serialization failed for the declared `format` (carries `format` + `message`)
- `Adapter` — an underlying adapter failed

#### example(s)

```ts
import { parse } from "@dyn-rt/uri";
import { adapters, MdDirectiveError } from "@dyn-rt/md-directive";

function abs(input: string) {
  const r = parse(input);
  if (!("Absolute" in r)) throw new Error("absolute");
  return r.Absolute;
}

const pure = adapters.directivePure(abs("dynrt://h/x"), "toml");
try {
  adapters.cast(pure);
} catch (err) {
  (err as MdDirectiveError).kind; // "NoBody"
}
```

## `src/index.ts`

The public surface: `error.ts`, `domain.ts`, `application.ts`, the `adapters`
namespace, and `uri` (re-export of `@dyn-rt/uri`).

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
