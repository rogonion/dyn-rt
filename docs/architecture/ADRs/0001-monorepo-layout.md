# ADR 0001 — Monorepo layout

- Status: accepted
- Date: 2026-11-11

## Context

dyn-rt must serve two ecosystems (Rust, TypeScript) from one repo so the ports
stay in lockstep, following the conventions already used in this workspace of
projects (`hexagonal-monorepo-showcase`, `postgres-setup`, `icipe-portfolio`).

## Decision

One repo, dual toolchains, four top-level code directories:

- `apps/<lang>/<name>/` — executables and composition roots (wire adapters
  into the core).
- `libs/<lang>/<name>/` — internal code. Rust: one crate per hexagonal layer
  (`json-domain`, `json-application`, `json-infra`, ...). TypeScript: one
  workspace lib per context with `domain/ application/ adapters/` inside.
- `packages/<lang>/` — publishable export entrypoints (façades re-exporting
  the libs).
- `libs/<lang>/runtime/` — the jupyter-protocol runtime modules (ADR 0018+).
- Shared conformance fixtures live in `libs/testdata/` (per area: `uri`,
  `markdown`, `nbformat`, the runtime kernels, …) and are consumed by BOTH
  language ports; in-language case tables live in each module's own `tests/`
  dir (ADR 0004).

Root tooling: cargo workspace (`libs/rust/*`, `packages/rust/*`)

- pnpm workspace (`libs/typescript/*`, `libs/typescript/runtime/*`,
  `packages/typescript/*`). Tasks run through nushell: the root `./taskw` /
  `.\taskw.ps1` wrappers auto-download the pinned nushell binary into the
  gitignored `.nushell/` folder on first run, then execute the root
  `tasks.nu`; the former uv + poe setup is gone. Global tasks at the root
  (`./taskw check`, `./taskw rs test`, `./taskw ts build`, …); every module dir
  has its own `tasks.nu`, dispatched by path from the root —
  `./taskw libs/rust/uri test`, `./taskw libs/typescript/runtime/fn-kernel check`
  (module commands: `test|lint|build|fmt|fmt-check|check|publish-dry-run|publish`;
  cargo runs with `--offline` by convention except for publish, which needs
  the network). Root publish sweeps: `./taskw rs publish`, `./taskw ts publish`,
  `./taskw publish` — each publishes every module crate/package in dependency
  order (facade last) and refuses a dirty tree; tokens come from
  `CARGO_REGISTRY_TOKEN` / `NPM_TOKEN` in the environment.
  `docs/architecture/` holds ADRs.

## Consequences

- One `Cargo.lock` / one `pnpm-lock.yaml` at the root.
- Cross-language behavior drift is caught by the shared `libs/testdata/`
  fixtures, not by review.
- `./taskw <task>` is the single task entry point; cargo / pnpm commands stay
  available directly underneath (e.g. `cargo test --workspace`, `pnpm -r test`).
