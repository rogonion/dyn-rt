# Examples

Runnable, verified examples for every module, in both ecosystems. Each doc
mirrors the `libs/` layout and is organized in sub-sections per feature
area; every snippet shown was executed against the current code.

> Branch note (`jupyter-server`): the Rust examples for `schema`,
> `manipulation`, `metadatamodel`, `notebook-runtime` and `jsonpath-notebook`
> are removed while those crates are absent from this branch (they live on
> `main` and are copied back one at a time as the jupyter-server runtime is
> rebuilt). The table below marks them accordingly.

| Module                                                                         | Rust                                                  | TypeScript                                                 |
| ------------------------------------------------------------------------------ | ----------------------------------------------------- | ---------------------------------------------------------- |
| `jsonpath` (JSONPath)                                                          | [rust/jsonpath.md](rust/jsonpath.md)                  | [typescript/path.md](typescript/path.md)                   |
| `reflect` (runtime reflection)                                                 | [rust/reflect.md](rust/reflect.md)                    | [typescript/reflect.md](typescript/reflect.md)             |
| `comrak-markdown` (comrak tree AST: parse/render/stream, post-processor hooks) | [rust/comrak-markdown.md](rust/comrak-markdown.md)    | — (TS port planned)                                        |
| `schema` (validate / convert)                                                  | — (on `main`)                                         | [typescript/schema.md](typescript/schema.md)               |
| `manipulation` (`DynObject` get/set/delete/forEach)                            | — (on `main`)                                         | [typescript/manipulation.md](typescript/manipulation.md)   |
| `metadatamodel` (core, address, fieldcolumns, database, iter, filter, …, rows) | — (on `main`)                                         | [typescript/metadatamodel.md](typescript/metadatamodel.md) |
| `notebook-runtime` / `jsonpath-notebook`                                       | — (iceboxed; being rebuilt as jupyter-server-runtime) | — (TS port planned)                                        |

TypeScript snippets import from the published facade:

```ts
import { shared, path, reflect, schema, manipulation, metadatamodel } from "@dyn-rt/dyn-rt";
```

Long-form design docs live in `docs/architecture/` (ADRs + descriptions).
