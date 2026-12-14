# ADR 0003 — One package per ecosystem, contexts gated for tree-shaking

- Status: accepted
- Date: 2026-11-11

## Context

The old libraries shipped as separate packages per library
(`@rogonion/js-json`, `@rogonion/js-metadatamodel`, `go-json`,
`go-metadatamodel`). The goal for dyn-rt is a single dynamic-runtime package
that still lets consumers pull only the `json` or `metadatamodel` context —
Rust and TypeScript (and Go) both support this via dead-code elimination /
tree-shaking.

## Decision

- Rust: every module is its own crate `dyn-rt-<module>` in `libs/rust/<module>/`
  (and `libs/rust/runtime/<module>/`), and each is published to crates.io; the
  facade crate `dyn-rt` in `packages/rust/dyn-rt/` re-exports them as modules
  (`dyn_rt::jsonpath`, `dyn_rt::metadatamodel`, ...) behind one cargo feature
  per module (default = the data-shape set), so dependents only compile what
  they use. The facade depends on the module crates by version, so publish
  order matters: modules first, facade last (`./taskw rs publish` runs the
  topological order in the root `tasks.nu`).
- TypeScript: every module is its own npm package `@dyn-rt/<module>` under
  `libs/typescript/<module>/` (and `libs/typescript/runtime/<module>/`), pure
  ESM so bundlers tree-shake unused modules; the facade package
  `@dyn-rt/dyn-rt` in `packages/typescript/dyn-rt/` exposes them as subpath
  exports. Same publish order: `./taskw ts publish`.
- `packages/` holds the ecosystem entry-point facade; the `libs/` module
  crates/packages are published as its (versioned) dependencies.

## Consequences

- Consumers depend on one name per ecosystem.
- Adding a context = a new feature/subpath + module in the façade, not a new
  package.
- The façade must stay thin (re-exports only) so layering rules in ADR 0002
  are not bypassed.
