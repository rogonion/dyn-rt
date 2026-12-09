# Examples

Runnable, verified examples for every module, in both ecosystems. Each doc
mirrors the `libs/` layout and is organized in sub-sections per feature
area; every snippet shown was executed against the current code.

> Branch note (`jupyter-server`): the Rust examples for `schema`,
> `manipulation`, `metadatamodel`, `notebook-runtime` and `jsonpath-notebook`
> are removed while those crates are absent from this branch (they live on
> `main` and are copied back one at a time as the jupyter-server runtime is
> rebuilt). The table below marks them accordingly.

| Module                                                                                                                            | Rust                                                                       | TypeScript                                                 |
| --------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `jsonpath` (JSONPath)                                                                                                             | [rust/jsonpath.md](rust/jsonpath.md)                                       | [typescript/path.md](typescript/path.md)                   |
| `reflect` (runtime reflection)                                                                                                    | [rust/reflect.md](rust/reflect.md)                                         | [typescript/reflect.md](typescript/reflect.md)             |
| `comrak-markdown` (comrak tree AST: parse/render/stream, post-processor hooks)                                                    | [rust/comrak-markdown.md](rust/comrak-markdown.md)                         | — (TS port planned)                                        |
| `uri` (RFC 3986 URI parser: parse to tree, canonical render back)                                                                 | [rust/uri.md](rust/uri.md)                                                 | — (TS port planned)                                        |
| `uri-matcher` (general-purpose URI pattern engine: `*`/`**`/`{a,b}` over RFC 3986 trees)                                          | [rust/uri-matcher.md](rust/uri-matcher.md)                                 | — (TS port planned)                                        |
| `jupyter-protocol` (JMP 5.4 wire types + nbformat codec)                                                                          | [rust/jupyter-protocol.md](rust/jupyter-protocol.md)                       | — (TS port planned)                                        |
| `jupyter-server` (default composed server: ports + in-process adapter)                                                            | [rust/jupyter-server.md](rust/jupyter-server.md)                           | — (TS port planned)                                        |
| `jupyter-client` (general-purpose client over a transport port)                                                                   | [rust/jupyter-client.md](rust/jupyter-client.md)                           | — (TS port planned)                                        |
| `md-directive-old` (QUARANTINED predecessor; see `md-directive`)                                                                  | [rust/md-directive-old.md](rust/md-directive-old.md)                       | — (TS port planned)                                        |
| `md-directive` (generic markdown directives: URI-tagged fenced blocks, Iterator-first queries, serde bodies)                      | [rust/md-directive.md](rust/md-directive.md)                               | — (TS port planned)                                        |
| `md-router-kernel-old` (QUARANTINED predecessor; see `md-uri-router-kernel`)                                                      | [rust/md-router-kernel-old.md](rust/md-router-kernel-old.md)               | — (TS port planned)                                        |
| `md-uri-router-kernel` (URI router kernel: first un-stamped directive uri+format -> kernel via UriKernelRegistry; in-band stamps) | [rust/md-uri-router-kernel.md](rust/md-uri-router-kernel.md)               | — (TS port planned)                                        |
| `rust-fn-kernel` (KernelBackend executing registered rust fns)                                                                    | [rust/rust-fn-kernel.md](rust/rust-fn-kernel.md)                           | — (TS port planned)                                        |
| `reference-router-kernel` (router-by-lookup KernelBackend: raw code -> provider)                                                  | [rust/reference-router-kernel.md](rust/reference-router-kernel.md)         | — (TS port planned)                                        |
| `jsonpath-reference-provider` (db_type `jsonpath` ReferenceProvider over JsonPathRegistry)                                        | [rust/jsonpath-reference-provider.md](rust/jsonpath-reference-provider.md) | — (TS port planned)                                        |
| `schema` (validate / convert)                                                                                                     | — (on `main`)                                                              | [typescript/schema.md](typescript/schema.md)               |
| `manipulation` (`DynObject` get/set/delete/forEach; no conversion on this branch)                                                 | [rust/manipulation.md](rust/manipulation.md)                               | [typescript/manipulation.md](typescript/manipulation.md)   |
| `metadatamodel` (core, address, fieldcolumns, database, iter, filter, …, rows)                                                    | — (on `main`)                                                              | [typescript/metadatamodel.md](typescript/metadatamodel.md) |
| `notebook-runtime` / `jsonpath-notebook`                                                                                          | — (iceboxed; being rebuilt as jupyter-server-runtime)                      | — (TS port planned)                                        |

TypeScript snippets import from the published facade:

```ts
import { shared, path, reflect, schema, manipulation, metadatamodel } from "@dyn-rt/dyn-rt";
```

Long-form design docs live in `docs/architecture/` (ADRs + descriptions).
