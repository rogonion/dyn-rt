# ADR 0017 — Metadatamodel addressing: mandatory `group:depth`, `address` node ids / RowKeys, and the `rows` row-map table

## Status

Accepted (implemented in `libs/rust/metadatamodel`, Rust 2.x line).

## Context

`group:path_key` (`$['group:fields'][*]['Details'][*]['group:fields'][*]['Bio'][*]`)
is the canonical full path to a field/group's definition inside the model, but
it is long and awkward for short unique references — generated SQL, row keys,
column identities, "find the field at cursor" walks. The flattened 2D output
was positional (`Vec<Vec<Box<dyn Reflect>>>`), so repositioning columns meant
index bookkeeping (`current` / `index_in_repositioned` / `source_index`), and
separate-columns expansion had to be encoded into path-key-derived strings.

## Decision

1. **Mandatory `group:depth`**: every group/field node — root included —
   carries `group:depth`, its depth in the model tree (root = `0`).
   `core::application::assign_depths` stamps it; `validate_model` (run at every
   subdomain entry point) rejects a missing or wrong depth and rejects
   non-canonical `group:path_key` templates. Canonical form is the bracket
   form with a trailing `[*]` even for `single` cardinality, so the stored
   template always addresses the node's definition (data paths drop
   `group:fields` and index/replace `[*]`).
2. **`address` subdomain** (renamed from `search`): the short unique id of a
   field/group is its **NodeId** `<depth>.<key>` (`1.Name`, `2.Bio`) — the
   mandatory depth plus the key unique within the parent. On top of that, the
   flattened-view **RowKey** grammar: a quoted, fully-escaped tree id
   (`'<depth>.<key>'`, `'` → `''`), an optional `@<0-based field header index>`
   for separate-column field values, then the enclosing-group chain
   innermost-first (`='qid'@i` first, then `|qid@i`), e.g. `'1.Skills'@0`,
   `'2.Lat'='1.Geo'@0`. Only tree ids are model-resident; the view part is
   computed at flatten time. `find_by_id` / `linear_dive` / `parent_of` /
   `children_of` / `next_in_dive` / `prev_in_dive` walk the model by id.
3. **`fieldcolumns` keyed by RowKey**: `ColumnFields { fields:
HashMap<String /*RowKey*/, ColumnField>, order: Vec<FieldColumnPosition> }`
   — ordering never touches the store. Reposition (`view:column_position`) is
   a plain remove+insert of positions in the `order` vec (pending
   `ColumnMove`s applied by `reposition()`); no index bookkeeping. Extraction,
   the flattener's conversion tree and the unflattener's group index tree all
   thread the `NodeId` from the root (`0.$`) so the RowKeys they build match.
4. **`rows` subdomain — the row-map table**: `RowTable { columns: Vec<String>,
rows: Vec<HashMap<String, Box<dyn Reflect>>> }`. Columns are RowKeys; the
   read order is the separate `columns` vec. Single-row stack/queue management:
   `push_row` / `push_row_front` / `insert_row_at`, `pop_row` /
   `pop_row_front` / `remove_row_at`, `flush_rows`. Conversions:
   `from_2d`/`to_2d` and per-row `row_from_2d`/`row_to_2d` (the positional 2D
   types `FlattenedRow`/`FlattenedTable` live here now); streaming
   `RowTableWriter` (`push_row`/`push_cells`/`flush_into`) and
   `RowTableReader` (iterator, cell-by-key). `RowTable` is the bridge for row
   pipelines: 2D → `from_2d` → RowTable → unflatten → tree → flatten →
   RowTable → `to_2d` → CSV.
5. **Flattener/unflattener pivot onto RowTable**: the flattener SINKS into a
   `RowTable` (leaves set cells under their RowKey; nested groups still
   explode Cartesian row-wise; separate columns get `@i` keys);
   `write_to_destination` writes by key; `to_2d()` gives the positional form.
   The unflattener STAGES from a `&RowTable`, reading cells by key.
   `groupindex::Signature::generate_signature` takes the row map + column
   keys (missing key renders `nil`), rendering cells via the core
   `Reflect::reflect_stable_string`. **database** `ColumnFields` are keyed by
   RowKey (`db:column_name` stays the SQL name prop; duplicate detection
   unchanged); `FieldValue` get/set/delete take the RowKey.

## Consequences

- Short unique ids (`2.Bio`, `'2.Lat'='1.Geo'@0`) are stable strings usable as
  row keys, column identities, SQL fragments, and `address` lookups — no more
  parsing long path keys for identity.
- Column repositioning is a vec move, not index remapping; flattened tables
  are addressed by key, so column order and cell storage are fully decoupled.
- Cells are cloned reflected source values — any `Reflect` type, never coerced
  to a JSON shape (consistent with ADR 0016).
- The model gate (`group:depth` + canonical path keys) is enforced once,
  centrally, at every subdomain entry point.
