# @dyn-rt/metadatamodel

The **metadata model** on top of the shape layer (ADR 0007): an extensible
plain-object tree (`EntityMap = Record<string, unknown>`, not a concrete
struct — props may hold any value), every node carries the mandatory
`group:depth` record (root = `0.$`), and field/group property keys are
namespaced `<section>:<key>` (e.g. `group:fields`, `group:path_key`). Port of
`libs/rust/metadatamodel`.

One submodule per subdomain under `src/` (`core`, `address`, `database`,
`fieldcolumns`, `filter`, `iter`, `flattener`, `unflattener`, plus the
reusable `groupindex` and `rows`), each with its own `domain.ts` /
`application.ts`, re-exported from the package root as namespaces. Branch
note: this module is **schema-free** — there is no conversion/validation of
_data_ here; that lives in the runtime kernel stack, not in this shape module.

Features:

- `core` — model vocabulary: `group:*` props, `<section>:<key>` namespacing, canonical bracket-form `group:path_key` templates with `dataPath` / `schemaPath` post-processing, cardinality (single/array), depth assign/validate
- `address` — node ids `<depth>.<key>` and the flattened `RowKey` grammar (`'2.Lat'='1.Geo'@0`); find/walk by id, linear dive, cursor moves (next/prev in dive)
- `fieldcolumns` — extract the model's fields as flat table columns keyed by `RowKey` (`extract`, `ExtractOptions`, `ColumnFields`, reposition moves)
- `database` — table-collection columns + `FieldValue` get/set/delete at a column path (`getColumnFields`, `fieldValuePath`)
- `filter` — query conditions (`DataFilter`, `LogicalOperator`, `FilterContext`) with default processors (equal, number, text, timestamp, number-of-entries)
- `iter` — tree iteration with filter decisions (`forEach`, `filter`, `map`, `Visit`)
- `rows` — the row-map table `RowTable` (rows = key→cell maps, column key = flattened `RowKey`): 2D conversions, streaming writer/reader, and stack/queue-style single-row management
- `flattener` / `unflattener` — nested data ↔ `RowTable` (sync in TS), pivoting on `rows`
- `groupindex` — instance/signature machinery (`GroupIndexNode`, `GroupCollection`, `Signature`)

Use cases:

- describing tabular/nested data shapes as a model (fields, groups, views) and flattening/unflattening data against it
- exporting rows (e.g. DB rows → CSV) via `flattener` → `rows.RowTable` → 2D, and the reverse via `unflattener`
- querying model/data trees with `filter` conditions and `iter` walks

## Contents

- [@dyn-rt/metadatamodel](#dyn-rt-metadatamodel)
  - [Contents](#contents)
  - [The model at a glance](#the-model-at-a-glance)
  - [File organization (`src/index.ts`)](#file-organization-srcindexts)
  - [`src/core/`](#srccore)
  - [`src/address/`](#srcaddress)
  - [`src/rows/`](#srcrows)
  - [`src/groupindex/`](#srcgroupindex)
  - [`src/fieldcolumns/`](#srcfieldcolumns)
  - [`src/database/`](#srcdatabase)
  - [`src/filter/`](#srcfilter)
  - [`src/iter/`](#srciter)
  - [`src/flattener/` + `src/unflattener/`](#srcflattener--srcunflattener)
  - [`src/error.ts`](#srcerrorts)

## The model at a glance

```ts
import { core } from "@dyn-rt/metadatamodel";

// a model is just a plain-object tree: root group props + group:fields entries
const model: core.MetadataModel = {
  [core.props.GROUP_PATH_KEY]: "$",
  [core.props.GROUP_NAME]: "User",
  [core.FIELDS_KEY]: [
    {
      ID: [
        {
          [core.props.GROUP_PATH_KEY]: "$['group:fields'][*]['ID'][*]",
          [core.props.FIELD_DATA_TYPE]: "Number",
        },
      ],
    },
  ],
};

// stamp the mandatory group:depth record on every node (root = 0)
core.assignDepths(model);
core.depthOf(model); // 0

// a field's group:path_key template resolves to a JSONPath into the DATA:
core.dataPath("$['group:fields'][*]['ID'][*]", [7], core.Cardinality.Array); // "$.ID[7]"
```

## File organization (`src/index.ts`)

`src/index.ts` re-exports `MetadatamodelError` plus each subdomain as a
namespace (`core`, `address`, …). Each submodule has `domain.ts` (types,
constants, ports) and `application.ts` (use cases), re-exported from its
`index.ts`; test suites mirror them as `tests/<sub>.test.ts` (ADR 0009). There
are no `adapters/` dirs — the model is pure shape logic over `@dyn-rt/reflect` +
`@dyn-rt/manipulation` + `@dyn-rt/jsonpath`; anything IO- or runtime-flavored
belongs to the runtime kernel stack under `libs/typescript/runtime/` (planned).

## `src/core/`

**What it means to be the core:** the model _vocabulary_ — what a model is
(`MetadataModel` = a plain-object root group), which props every node carries
(`group:path_key`, `group:depth`, `group:name`, `group:cardinality`,
`field:*`, `view:*`, `db:*`, … under the `props` const object), and how the
canonical bracket-form `group:path_key` templates are post-processed into real
JSONPaths — `schemaPath` into the model itself, `dataPath` into the data.

- `domain.ts` — `EntityMap` / `MetadataModel`, `FIELDS_KEY` = `"group:fields"`,
  the `props` const object, `Cardinality` (const object + union)
- `application.ts` — `prop` / `propStr` / `pathKeyOf` / `nameOf` / `fieldsOf` /
  `propsOf` (+ `_mut` aliases — TS references are always mutable),
  `cardinalityOf`, `depthOf`, `assignDepths`, `validateDepths`,
  `validateModel`, `parseTemplate` / `schemaPath` / `dataPath` /
  `dataPathModelAware` / `dataPathKeepWildcards`

## `src/address/`

**What it means to be an address:** every field/group node has a stable id
`"<depth>.<key>"` (root `ROOT_ID = "0.$"`), and every table column a flattened
`RowKey` (`'2.Lat'='1.Geo'@0`). The application walks the model by these ids:
`findById`, the depth-first `linearDive` cursor order, `parentOf` /
`childrenOf` / `nextInDive` / `prevInDive`.

- `domain.ts` — `ROOT_ID`, `NodeId` (class: `new`/`root`/`parse`/`toString`),
  `fieldId`, `RowKey` (class: `new`/`withFieldIndex`/`parse`/`toString`)
- `application.ts` — `findById`, `linearDive`, `parentOf`, `childrenOf`,
  `nextInDive`, `prevInDive`

## `src/rows/`

**What it means to be a row table:** the flattened 2D table — `RowTable` holds
named `columns` (flattened `RowKey`s) and `rows` (key→cell maps), with
stack/queue-style single-row management (`pushRow`/`pushRowFront`/
`insertRowAt` vs `popRow`/`popRowFront`/`removeRowAt`/`flushRows`), 2D
conversions (`from2d`/`to2d` = `FlattenedTable`, `rowFrom2d`/`rowTo2d`), and
streaming `RowTableWriter`/`RowTableReader`.

### Example

```ts
import { rows } from "@dyn-rt/metadatamodel";
import { areEqual } from "@dyn-rt/reflect";

const table = new rows.RowTable(["ID", "Name"]);
table.pushRow({ ID: 1, Name: "a" });
table.pushRowFront({ ID: 0, Name: "first" });
table.len(); // 2
areEqual(table.getCell(0, "ID"), 0); // true
table.popRow(); // { ID: 1, Name: "a" }
table.flushRows(); // [{ ID: 0, Name: "first" }]
table.isEmpty(); // true

const flat = rows.to2d(new rows.RowTable(["ID"])); // FlattenedTable
const back = rows.from2d(["ID"], flat); // RowTable
```

## `src/groupindex/`

**What it means to be the group index:** the instance machinery the
unflattener uses to match rows to group instances — a `GroupIndexNode` per
instance, a `GroupCollection` keyed by `Signature` (a deterministic row key
over primary-key columns via `renderStableString`, joined by `|`).

- `domain.ts` — `GroupIndexNode` (`getOrCreateGroup`), `GroupCollection`
  (`getOrCreateInstance`), `Signature` (`generateSignature`),
  `renderStableString`

### Example

```ts
import { groupindex, rows } from "@dyn-rt/metadatamodel";

const row: rows.Row = { "'1.ID'": 7, "'1.Name'": "Ada" };
const sig = new groupindex.Signature();
sig.generateSignature(row, ["'1.ID'", "'1.Name'"]); // "7|Ada"
groupindex.renderStableString(7); // "7"
```

## `src/fieldcolumns/`

**What it means to be a column extraction:** the model's fields laid out as
flat table columns keyed by `RowKey`, shaped by `view:*` props;
`extract(model, options)` walks in read order, `ExtractOptions.skip`/`add`
(`PropMatch`) filter or annotate, and `ColumnFields.reposition()` applies
pending `view:column_position` moves.

- `domain.ts` — `ColumnField`, `ColumnFields`, `FieldColumnPosition`,
  `GroupColumnRef`, `ColumnMove`
- `application.ts` — `extract`, `PropMatch`, `ExtractOptions`, row-key
  builders, `maxFlatColumns`, `groupColumnIndexes(At)`, `skip`

## `src/database/`

**What it means to be the database view:** selecting one _table collection_
(by `db:table_collection_uid`, or `db:join_depth` + `db:table_collection_name`)
as ordered columns, then get/set/delete of _field values_ in a source document
through them — `FieldValue` resolves a column's `RowKey` (+ suffix + indices)
to a concrete JSONPath via `fieldValuePath` and runs the manipulation
get/set/delete there, applying values as-is (no conversion).

- `domain.ts` — `ColumnFields` (`readOrder`, `fields`, `get`)
- `application.ts` — `GetColumnFieldsOptions`, `getColumnFields`,
  `fieldValuePath`, `FieldValue` (`new`, `get`, `set`, `delete`)

## `src/filter/`

**What it means to filter:** evaluating a query-condition document (plain
object: `Type`/`LogicalOperator`/`Negate`/`Value` for And/Or, `FieldGroup`
entries keyed by the field's `group:path_key` template, conditions like
`GreaterThan`/`Contains`/`NoOfEntriesGreaterThan` with `Value`/
`AssumedFieldType` props) against every entry of a root sequence —
`DataFilter.filter` returns the indexes that did NOT pass.

- `domain.ts` — `query` / `condition` / `conditionProps` / `fieldType` /
  `datetimeFormat` const objects, `LogicalOperator`, `FilterContext` (port),
  `ConditionProcessor`
- `conditions.ts` — `defaultFilterProcessors`, `isConditionTrue`, the
  number/text/timestamp/entry-count processors, `Timestamp`
- `application.ts` — `DataFilter` (`new`, `filter`, `silenceErrors`)

## `src/iter/`

**What it means to iterate the model:** walking every field/group recursively
in read order with a callback deciding per node — `forEach` (`Visit.CONTINUE`/
`TERMINATE`), `filter` (`FilterDecision.RETAIN`/`REMOVE`, in place), `map`
(replace entries in place).

- `domain.ts` — `Visit`, `FilterDecision`
- `application.ts` — `forEach`, `filter`, `map` (+ `MapCallback`)

## `src/flattener/` + `src/unflattener/`

**What it means to flatten/unflatten:** converting between nested source data
and the flat `RowTable`, driven by the model — `Flattener` sinks a source into
its table (`flatten` — sync in TS, unlike the Rust async fn — plus `result` /
`to2d` / `writeToDestination`), `Unflattener` stages a table back into nested
data in a destination, using `groupindex` to match group instances across rows.

- `flattener/` — `Flattener` (`new`, `withColumnFields`, `flatten`, `result`,
  `to2d`, `reset`, `writeToDestination`), `ConversionNode`, `copyTable`
- `unflattener/` — `Unflattener` (`new`, `withColumnFields`, `unflatten`),
  `SingleCellMode`, `GroupIndexTree`

### Example

```ts
import { core, flattener, unflattener } from "@dyn-rt/metadatamodel";
import { DynObject } from "@dyn-rt/manipulation";

const model: core.MetadataModel = {
  [core.props.GROUP_PATH_KEY]: "$",
  [core.FIELDS_KEY]: [
    {
      ID: [{ [core.props.GROUP_PATH_KEY]: "$['group:fields'][*]['ID'][*]" }],
      Name: [{ [core.props.GROUP_PATH_KEY]: "$['group:fields'][*]['Name'][*]" }],
    },
  ],
};
core.assignDepths(model);

// nested data -> RowTable (source is a root sequence)
const source = [{ ID: [1], Name: ["Ada"] }];
const f = flattener.Flattener.new(model);
f.flatten(DynObject.readOnly(source));
f.result().len(); // 1
f.result().columns; // ["'1.ID'", "'1.Name'"]

// RowTable -> nested data (round trip; destination pre-sized with one entry)
const dest: unknown[] = [{}];
const u = unflattener.Unflattener.new(model, DynObject.new(dest));
u.unflatten(f.result());
JSON.stringify(dest); // '[{"ID":[1],"Name":["Ada"]}]'
```

## `src/error.ts`

One error class for the whole module, `MetadatamodelError` — one `kind` per
failure class: `InvalidModel` / `MissingProperty` / `CardinalityViolation` /
`PathTemplateInvalid` (core, address), `GetColumnFields` / `FieldValue`
(database), `Filter` (filter), `Flatten` / `Unflatten`, `Manipulation` (wraps
`@dyn-rt/manipulation` errors), `Address`, `Rows`.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
