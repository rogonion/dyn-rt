# @dyn-rt/uri

A general-purpose **RFC 3986 (STD 66)** URI parser: parse a string into a tree
(`UriReference`) with 100% ABNF validation, and render the tree back canonically
(section 5.3 recomposition). Port of `libs/rust/uri`. The tree is plain data
(tagged unions + interfaces with `null` for absent components), so
`JSON.stringify(parse(x))` matches the serde JSON of the Rust tree exactly —
the shared conformance fixtures in `libs/testdata/uri/cases.json` assert both.

Features:

- absolute URIs and relative references: scheme, authority (userinfo /
  IP-literal incl. IPv6 + RFC 6874 zone + IPvFuture / IPv4 dec-octets / reg-name,
  port), all path forms (Abempty / Absolute / Rootless / Noscheme / Empty),
  query, fragment, pct-encoded (`%HH`) checks
- a validating builder (`uriBuilder()`) for construction instead of
  string-assembly
- helpers: `percentDecode`, `percentDecodeStr`, `queryPairs`, `pctEncode`
- no dependencies: the "named single-purpose regexes" of the Rust original
  (ADR 0005) are ported as explicit char-class scans (`isAlpha`, `isDigit`, …,
  `hasOnlyValidPct`, and the `split*` accessors the parser applies in an
  explicit ordered sequence)

Use cases:

- the request-line syntax for dyn-rt markdown directives (`@dyn-rt/md-directive`)
  and uri-matcher patterns (`@dyn-rt/uri-matcher`)
- addressing kernels/providers in the jupyter runtime (`dynrt://…`)

Out of scope: section 5 reference _resolution_ (merging a relative reference
against a base) — directive tags and lookups are absolute URIs.

## Contents

- [@dyn-rt/uri](#dyn-rt-uri)
  - [Contents](#contents)
  - [`src/domain/grammar.ts`](#srcdomaingrammarts)
  - [`src/domain/ip.ts`](#srcdomainipts)
  - [`src/domain/authority.ts`](#srcdomainauthorityts)
  - [`src/domain/path.ts`](#srcdomainpathts)
  - [`src/domain/reference.ts`](#srcdomainreferencets)
  - [`src/domain/builder.ts`](#srcdomainbuilderts)
  - [`src/application.ts`](#srcapplicationts)
  - [`src/error.ts`](#srcerrorts)
  - [`src/index.ts`](#srcindexts)

## `src/domain/grammar.ts`

The per-component ABNF validators (`isValidScheme`, `isValidRegName`,
`isValidUserinfo`, `isValidPort`, `isValidSegment`, `isValidQueryOrFragment`,
pct checks, …) and the splitter accessors (`splitFragment`, `splitQuery`,
`splitAuthorityFromPath`, `splitUserinfo`, `splitPort`, `splitPathSegments`,
`splitIpv6Compression`, `splitZone`, …) the parser applies in an explicit
ordered sequence. Declaration-only for users — exercised through `parse`.

## `src/domain/ip.ts`

### `IpLiteral`, `Ipv4Address`, `Ipv6Address`

What they represent: IP-literal hosts — IPv4 (dec-octets), IPv6 (8 hextets +
optional RFC 6874 `%zone`, canonical compressed render), IPvFuture. Purpose:
validating and rendering IP hosts inside authorities. Instances serialize to
`{"octets":[...]}` / `{"groups":[...],"zone":null}` (the serde field names).

#### example(s)

```ts
import { parse } from "@dyn-rt/uri";

const r = parse("http://[2001:db8::1]:8080/x");
if (!("Absolute" in r)) throw new Error("absolute");
const authority = r.Absolute.authority!;
const host = authority.host;
if (!("IpLiteral" in host) || !("Ipv6" in host.IpLiteral)) throw new Error("ipv6");
host.IpLiteral.Ipv6.toUriString(); // "2001:db8::1" — brackets are added by the authority renderer
authority.port; // "8080"
```

## `src/domain/authority.ts`

### `Authority`, `Host`, `hostToUriString`, `authorityToUriString`

What they represent: `authority = [userinfo "@"] host [":" port]` with
`Host = { RegName } | { Ipv4 } | { IpLiteral }`. Purpose: the authority
component of a hierarchical URI.

#### example(s)

```ts
import { parse } from "@dyn-rt/uri";

const r = parse("dynrt://user@md-uri-router-kernel:8080/config?op=run#frag");
if (!("Absolute" in r)) throw new Error("absolute");
const a = r.Absolute.authority!;
a.userinfo; // "user"
a.host; // { RegName: "md-uri-router-kernel" }
a.port; // "8080"
r.Absolute.query; // "op=run"
r.Absolute.fragment; // "frag"
```

## `src/domain/path.ts`

### `Path`, `pathToUriString`

What it represents: the path in one of its grammar forms —
`{ Abempty: string[] }` / `{ Absolute: string[] }` / `{ Rootless: string[] }` /
`{ Noscheme: string[] }` / `"Empty"` (segments keep their raw text,
pct-encoded intact). Purpose: uniform path handling across URI forms.

#### example(s)

```ts
import { parse } from "@dyn-rt/uri";

const mailto = parse("mailto:alice@example.com");
if (!("Absolute" in mailto)) throw new Error("absolute");
mailto.Absolute.path; // { Rootless: ["alice@example.com"] } — the mailto-style case

const u2 = parse("dynrt://h/a/b");
if (!("Absolute" in u2)) throw new Error("absolute");
u2.Absolute.path; // { Abempty: ["a", "b"] }
```

## `src/domain/reference.ts`

### `UriReference`, `Uri`, `RelativeRef` + the render functions

What they represent: the top of the tree — `UriReference = { Absolute: Uri } |
{ Relative: RelativeRef }`; `Uri { scheme, authority, path, query, fragment }`
(`null` = absent, matching serde JSON). The Rust `to_uri_string()` methods are
the exported `uriToUriString` / `relativeRefToUriString` /
`uriReferenceToUriString` functions. Purpose: the parsed URI every consumer
works with.

#### example(s)

```ts
import { parse, render } from "@dyn-rt/uri";

const r = parse("dynrt://h/config?op=run");
render(r); // "dynrt://h/config?op=run" — round-trip stable

const rel = parse("a/b?query#f");
"Relative" in rel; // true
render(rel); // "a/b?query#f"
```

## `src/domain/builder.ts`

### `uriBuilder()`, `UriBuilder`, `pctEncode`, `QUERY_KEEP`, `FRAGMENT_KEEP`

What it is: the validating construction side — each setter validates with the
grammar validators and records the first error; `build()` throws it (or the
missing-scheme error) instead of returning a `Result`. Purpose: construct URIs
without hand-assembling strings (used by the md-uri-router-kernel for stamp
URIs). `pctEncode(value, keep)` percent-encodes every byte not in `keep`
(uppercase hex, like Rust's `pct_encode`).

#### example(s)

```ts
import { uriBuilder, uriToUriString, pctEncode, QUERY_KEEP } from "@dyn-rt/uri";

const uri = uriBuilder()
  .scheme("dynrt")
  .authorityHost("md-uri-router-kernel")
  .pathSegments(["proxied-by"])
  .queryParam("chain", "inst-1,inst-2")
  .queryParam("target", "dynrt://echo/run")
  .fragment("sec")
  .build();
uriToUriString(uri); // "dynrt://md-uri-router-kernel/proxied-by?chain=inst-1,inst-2&target=dynrt://echo/run#sec"

// invalid parts are rejected at the setter/build:
try {
  uriBuilder().scheme("1bad").build();
} catch {
  /* UriError InvalidScheme */
}

pctEncode("a b/c", QUERY_KEEP); // "a%20b/c"
```

## `src/application.ts`

The primary functions.

### `parse` / `render`

What: `parse(input) -> UriReference` with 100% ABNF validation (throws
`UriError` on failure); `render(reference) -> string` canonical re-render.

#### example(s)

```ts
import { parse, render } from "@dyn-rt/uri";

const tree = parse("ftp://ftp.is.co.za/rfc/rfc1808.txt");
render(tree); // "ftp://ftp.is.co.za/rfc/rfc1808.txt"

try {
  parse("not a uri %zz");
} catch {
  /* UriError: invalid pct / spaces rejected */
}
```

### `percentDecode` / `percentDecodeStr`

What: pct-decode a string to bytes (`Uint8Array`) / to a UTF-8 string
(lossy, like Rust's `from_utf8_lossy`); `%HH` validated first.

#### example(s)

```ts
import { percentDecode, percentDecodeStr } from "@dyn-rt/uri";

percentDecodeStr("%2f%2F"); // "//"
Array.from(percentDecode("a%20b%41")); // [97, 32, 98, 65] — "a bA"
try {
  percentDecode("a%2");
} catch {
  /* UriError InvalidPctEncoded */
}
```

### `queryPairs`

What: `queryPairs(uri) -> [string, string][] | undefined` — `&` split, first
`=` split, pct-decoded keys and values; flag params get an empty value;
`undefined` when the URI has no query.

#### example(s)

```ts
import { parse, queryPairs } from "@dyn-rt/uri";

const r = parse("dynrt://h/p?op=run&empty=&flag&x=%41");
if (!("Absolute" in r)) throw new Error("absolute");
queryPairs(r.Absolute); // [["op","run"],["empty",""],["flag",""],["x","A"]]
```

## `src/error.ts`

`UriError` — the module's closed error vocabulary (Rust's `#[non_exhaustive]`
enum → a class with a `kind` discriminant). Kinds, with when each occurs:

- `InvalidScheme` / `InvalidFragment` / `InvalidQuery` / `InvalidAuthority` /
  `InvalidUserinfo` / `InvalidHost` / `InvalidPort` / `InvalidPath` — the
  component failed ABNF validation
- `InvalidIpv4Address` / `InvalidIpLiteral` / `InvalidIpv6Address` /
  `InvalidIpFuture` — the IP-literal forms failed their specific grammars
- `InvalidPctEncoded` — a `%` not followed by two HEXDIG (carries
  `component` + `value`)
- `Adapter` — an adapter-level failure

#### example(s)

```ts
import { parse, UriError } from "@dyn-rt/uri";

try {
  parse("dynrt://h/a%zz"); // % not followed by two HEXDIG
} catch (err) {
  (err as UriError).kind; // "InvalidPctEncoded"
  (err as UriError).component; // "path"
}
```

## `src/index.ts`

The public surface: the `domain` namespace + flat re-exports of all domain
files, `application.ts`, and `error.ts`. JSON (de)serialization is native —
`JSON.stringify(parse(x))` is the tree codec, matching the shared fixtures.

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
