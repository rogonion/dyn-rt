# dyn-rt

**dyn-rt** is about _dynamic data shapes and dynamic compute at runtime_.
Instead of compiling against a fixed schema, a program explores and
manipulates the data it already has — a language's own built-in types and
user-defined structs/classes alike — as one uniform, arbitrarily deep tree:
paths find values, reflection reads and clones them, schemas describe and
reshape them, all on the fly. On top of that shape layer sits compute at
runtime: documents themselves carry instructions that kernels resolve and
execute when the document runs, so data and behavior travel together.

Rust first, with a TypeScript mirror of the same ideas. The repo is a set of
small library crates/packages; each one is documented by its own README.

## TypeScript conventions

The TypeScript sources are **erasable-syntax only** (enforced by
`"erasableSyntaxOnly": true` in `tsconfig.base.json`): no `enum`, no
`namespace`, no constructor parameter properties — only syntax Node's type
stripping can erase, so `node file.ts` executes any source file directly.
Relative imports use `.ts` extensions (`"rewriteRelativeImportExtensions"`
rewrites them to `.js` in the emitted `dist` for publishing).

## Status: WIP

Actively under construction — the runtime is currently being pivoted around a
jupyter-protocol server whose code cells carry the metadata as markdown
directives. Layout, APIs, and crate boundaries are unstable and change
frequently; nothing here is published yet.
