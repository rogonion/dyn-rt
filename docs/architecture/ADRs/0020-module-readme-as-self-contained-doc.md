# ADR 0020 — module READMEs are the self-contained documentation (replacing `docs/examples/`)

## Status

Accepted (being implemented module by module on branch `jupyter-server`,
starting with `libs/rust/reflect`).

## Context

`docs/examples/` held one markdown file per module per language, separate from
the crate. That split rots: examples drift from the code they document and are
not verified by any gate.

## Decision

1. Each module crate's **`README.md` is the module's self-contained
   documentation**. Structure, mirroring `src/` (the same way `tests/`
   mirrors `src/`):
   - a short intro: what the module is and its use cases, then a nested
     **Contents** (layer → file → public item);
   - layers ordered **domain → adapters → application**;
   - one `##` section per `src/` file, headed by the file path;
   - one `###` subsection per public shape / port / function / adapter / error
     enum: what it represents + purpose as a bullet list, then `#### usage`
     and `#### example(s)` (simple to complex);
   - error files get a per-variant brief (when each variant occurs) plus an
     example.
2. **Every rust snippet is executed before commit** (scratch crate under
   `misc/` with its own `[workspace]`, then removed).
3. `docs/examples/` is **deleted** once all modules are migrated; the root
   `README.md` Examples section points at the per-module README convention.

## Consequences

READMEs get long — that is intentional (self-contained docs). Examples live next
to the code they describe and are verified, so they cannot silently drift.
