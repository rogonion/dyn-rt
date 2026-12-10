# ADR 0023 — `key-router-kernel`: one hashmap registry, pluggable lookup processors (jsonpath is one `type`)

## Status

Accepted (implemented in `libs/rust/runtime/key-router-kernel`,
`dyn-rt-key-router-kernel`, branch `jupyter-server`). Renames and generalizes
the earlier `jsonpath-router-kernel`.

## Context

The first router kernel (`jsonpath-router-kernel`) resolved only string
JSONPath keys against a `JsonPathRegistry<ResolvedDirective>`. But a lookup key
is conceptually "anything comparable by hashmap rules" — a number, a boolean, a
type identity — and the jsonpath machinery (canonicalization, lineage/score
index) is just ONE way to match keys. Forcing every key through jsonpath
semantics made non-path keys impossible and coupled the registry to one
processor.

## Decision

1. **Rename**: `jsonpath-router-kernel` → `key-router-kernel`
   (crate `dyn-rt-key-router-kernel`, kernelspec `key-router`, authority
   `key-router-kernel`, op `dynrt://key-router-kernel/lookup`).
2. **`LookupKey`**: the key is `Box<dyn ReflectKey>` where
   `trait ReflectKey: Reflect` carries object-safe `key_hash` / `key_eq` /
   `key_clone` shims (blanket-implemented for every `T: Reflect + Hash + Eq`),
   so keys follow the value's OWN native `Hash`/`Eq` — real hashmap rules
   (`42i64 != "42"`, since `i64 != String`). Wire values (`toml::Value` etc.)
   are normalized to native scalars by `LookupKey::from_reflect`
   (bool → i64 → reject floats → string); floats are rejected because `f64`
   is not `Eq`/`Hash`, and so are sequences/maps/structs.
3. **`KeyRegistry`** (shared via `Arc<Mutex<..>>` as `LookupRegistry`): ONE
   central `HashMap<LookupKey, (name, ResolvedDirective)>` + name index +
   insertion order, plus the registered processors.
   `register(type, name, key, directive, mode)`:
   canonicalize via processor `type` → duplicate check on the CANONICAL key
   and name (`FailIfExists` / `Override`) → insert → fire `on_registered` on
   EVERY processor (each maintains its own index). `remove` fires
   `on_removed`. `lookup(type, query)` runs the processor's `lookup` and
   resolves the first hit in the central map.
4. **`LookupProcessor` port** (`domain/processor.rs`): `processor_type()`,
   `canonicalize(key)` (strict gate — rejects keys invalid for this
   processor), `on_registered` / `on_removed` hooks (lenient — skip foreign
   keys), `lookup(query, entries) -> Vec<LookupKey>` best-first.
   Built-ins:
   - `"hashmap"` (default): identity canonicalize; exact `entries.get(query)`.
   - `"jsonpath"`: canonicalize = parse + `PathPattern` canonical form (so
     `$['a']` ≡ `$.a` and they collide under `FailIfExists`); hooks feed a
     `JsonPathRegistry<LookupKey>` index; lookup = parse query +
     `lineage().matching()` score order (exact < wildcard < descent <
     root-level). Non-string keys and non-path strings are skipped in hooks.
     Custom processors register via `LookupRegistry::register_processor`
     (e.g. a future `"typeid"` processor).
5. **Lookup directive grammar**: body table with `key` (required, any wire
   scalar) and optional `type` (string, default `"hashmap"`):

   ````markdown
   ```toml dynrt://key-router-kernel/lookup
   type = "jsonpath"
   key = "$.refs.add"
   ```
   ````

   Errors: `UnknownProcessor` (unregistered `type`), `UnknownReference` (no
   match), `Registry` (canonicalize/duplicate failures), plus the existing
   `LookupParse` / `Markdown` / `NoRouter` / `Adapter`.

## Consequences

- One registry holds jsonpath, typeid, or any other key kind side by side;
  the lookup directive picks the processor per lookup via `type`.
- Validator/converter-style walkers become "key-router lookups + directive
  executors": ask the registry (jsonpath layer for paths, hashmap/typeid layer
  for type keys), then execute the resolved directive through the kernel
  chain.
- Canonicalization-before-duplicate-check means processors control what
  "same key" means (jsonpath: canonical path; hashmap: native value equality).
