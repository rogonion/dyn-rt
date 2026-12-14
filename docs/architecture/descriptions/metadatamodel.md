# Description — the metadata model (`metadatamodel` module)

The metadata model describes the shape of source data (fields, groups, their
properties) so the dynamic layer (`jsonpath`, `manipulation`, the runtime
kernels) can work with that data without knowing concrete types. It answers
questions like
"which fields exist, in what order, with which column in which database
table, and how do I get/set the value of field X in this data".

Module: `libs/rust/metadatamodel` (crate `dyn-rt-metadatamodel`) and
`libs/typescript/metadatamodel` (npm `@dyn-rt/metadatamodel`, re-exported as
the `metadatamodel` namespace of the `@dyn-rt/dyn-rt` façade) — the two
ports mirror each other module for module and share the same conformance
tables. One subdomain per directory, each with domain / application / index
(Rust: `src/<sub>/domain.rs` + `application.rs`; TS: `src/<sub>/domain.ts` +
`application.ts` + `index.ts`). The model is **schema-free**: the former
`schema` module (validation/conversion against a `Schema` object) was removed
— conversion and validation are now driven by the runtime kernels (see
`descriptions/runtime.md`), not by a central schema.

## The model is an entity-map tree, not a concrete struct

The model is an entity-map tree (Rust: `EntityMap` per ADR 0015/0016 —
`shared::Value` is gone; TS: plain `Record<string, unknown>`) — extensible by
construction: unknown properties are carried along untouched, so the model can
grow new `<section>:<key>` property vocabularies without code changes.

Structural rules:

- A **group** is an object. Its fields live under the structural key
  `group:fields`, which is **always an array whose first element** is the
  object mapping field-name → field/group.
- A **field entry** is likewise **always an array whose first element** is the
  props object. So a field's `group:path_key` template carries `[*]` all the
  way to the end, e.g. `$['group:fields'][*]['Bio'][*]`.
- `group:path_key` values are ENFORCED to be the canonical structural template
  for the node's position: root is `$`, each child is
  `parent['group:fields'][*]['<name>'][*]` — name segments in bracket form so
  keys of any shape work (e.g.
  `$['group:fields'][*]['Details'][*]['group:fields'][*]['Bio'][*]`).
  Recommendation (not a rule): alphanumeric keys, since they also map to
  native struct fields. Short data-path
  forms (`$.Details[*].Bio[*]`) are invalid in a stored model — `validate_model`
  (Rust: `core::application::validate_model`, run at every subdomain entry
  point together with the `group:depth` check) rejects them.
- Property keys are namespaced `<section>:<key>` — refinement of go's flat
  `FieldGroup*` / `Field*` / `Group*` / `Database*` names. Sections in use:
  `group:*`, `field:*`, `view:*`, `input:*`, `edit:*`, `query:*`, `extract:*`,
  `db:*` (see `src/core/domain.ts` for the full list).
- Every group/field node — including the root — carries the **mandatory**
  `group:depth` property: its depth number in the metadata model tree, root =
  `0`. It is recorded automatically by `assign_depths` (Rust:
  `core::application::assign_depths`) and ENFORCED GLOBALLY: every subdomain
  entry point that receives a model (`fieldcolumns::extract`,
  `database::get_column_fields`, `iter::{for_each, filter, map}`,
  `filter::DataFilter::filter`) first runs `core::application::validate_depths`,
  which walks the tree and rejects a missing or wrong depth (never silently
  recomputed). `depth_of` reads one node's depth strictly (missing/non-integer
  is an error). `group:depth` is distinct from `db:join_depth`, which selects
  database table collections.

## Comprehensive nested example (full JSON)

An Employee model: root fields `ID` (primary key) and `Skills` (expanded into
separate columns), plus a nested group `Profile` holding `Name`, `Age`, and a
double-nested group `Address` (`Street`, `City`, `ZipCode`), all with the
`db:*` mapping properties and the mandatory `group:depth` record on every
node. Since the model serializes as plain JSON (`EntityMap` is
serde-serializable), here is the full document as it is stored/serialized
(in code you write it as an `entity_map!` literal — the test suites do
exactly that):

```json
{
  "group:path_key": "$",
  "group:depth": 0,
  "group:name": "Employee",
  "db:table_collection_uid": "Employee",
  "db:join_depth": 0,
  "db:table_collection_name": "Employee",
  "group:read_order_of_fields": ["ID", "Profile", "Skills"],
  "group:fields": [
    {
      "ID": [
        {
          "group:path_key": "$['group:fields'][*]['ID'][*]",
          "group:depth": 1,
          "group:name": "ID",
          "field:data_type": "Number",
          "group:is_primary_key": true,
          "db:table_collection_uid": "Employee",
          "db:join_depth": 0,
          "db:table_collection_name": "Employee",
          "db:column_name": "ID"
        }
      ],
      "Profile": [
        {
          "group:path_key": "$['group:fields'][*]['Profile'][*]",
          "group:depth": 1,
          "group:name": "Profile",
          "db:table_collection_uid": "Profile",
          "db:join_depth": 1,
          "db:table_collection_name": "Profile",
          "group:fields": [
            {
              "Name": [
                {
                  "group:path_key": "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Name'][*]",
                  "group:depth": 2,
                  "group:name": "Name",
                  "field:data_type": "Text",
                  "db:table_collection_uid": "Profile",
                  "db:join_depth": 1,
                  "db:table_collection_name": "Profile",
                  "db:column_name": "Name"
                }
              ],
              "Age": [
                {
                  "group:path_key": "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]",
                  "group:depth": 2,
                  "group:name": "Age",
                  "field:data_type": "Number",
                  "db:table_collection_uid": "Profile",
                  "db:join_depth": 1,
                  "db:table_collection_name": "Profile",
                  "db:column_name": "Age"
                }
              ],
              "Address": [
                {
                  "group:path_key": "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]",
                  "group:depth": 2,
                  "group:name": "Address",
                  "db:table_collection_uid": "Address",
                  "db:join_depth": 2,
                  "db:table_collection_name": "Address",
                  "group:fields": [
                    {
                      "Street": [
                        {
                          "group:path_key": "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['Street'][*]",
                          "group:depth": 3,
                          "group:name": "Street",
                          "field:data_type": "Text",
                          "db:table_collection_uid": "Address",
                          "db:join_depth": 2,
                          "db:table_collection_name": "Address",
                          "db:column_name": "Street"
                        }
                      ],
                      "City": [
                        {
                          "group:path_key": "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]",
                          "group:depth": 3,
                          "group:name": "City",
                          "field:data_type": "Text",
                          "db:table_collection_uid": "Address",
                          "db:join_depth": 2,
                          "db:table_collection_name": "Address",
                          "db:column_name": "City"
                        }
                      ],
                      "ZipCode": [
                        {
                          "group:path_key": "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['ZipCode'][*]",
                          "group:depth": 3,
                          "group:name": "ZipCode",
                          "field:data_type": "Text",
                          "db:table_collection_uid": "Address",
                          "db:join_depth": 2,
                          "db:table_collection_name": "Address",
                          "db:column_name": "ZipCode"
                        }
                      ]
                    }
                  ]
                }
              ]
            }
          ]
        }
      ],
      "Skills": [
        {
          "group:path_key": "$['group:fields'][*]['Skills'][*]",
          "group:depth": 1,
          "group:name": "Skills",
          "field:data_type": "Text",
          "view:values_in_separate_columns": true,
          "view:max_values_in_separate_columns": 2,
          "view:separate_columns_header_format": "skill [*]",
          "db:table_collection_uid": "Employee",
          "db:join_depth": 0,
          "db:table_collection_name": "Employee",
          "db:column_name": "Skills"
        }
      ]
    }
  ]
}
```

Because the model is itself a plain tree, it can be traversed with
`jsonpath`/`manipulation` — e.g. `$.['group:fields'][0].Profile[0]` reaches the
Profile group's props inside the model.

## Path templates: `group:path_key`

Each field/group carries a **templated JSONPath** that keeps `[*]` everywhere:

```
$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]
```

Core (`src/core/application.ts`) post-processes the template three ways:

- `schemaPath(template, indices)` — every `[*]` replaced in order by the given
  indices (missing default to 0): the path to the field/group **props inside
  the model**, e.g. indices `[0, 1]` →
  `$['group:fields'][0].Profile[1]['group:fields'][0].Address[0]...`.
- `dataPath(template, indices, cardinality)` — the structural
  `group:fields[*]` pairs are dropped and remaining `[*]` are indexed: the
  actual path to **data**, e.g. → `$.Profile[0].Address[1].City[0]`.
- `dataPathKeepWildcards(template)` — like `dataPath` but wildcards stay:
  `$.Profile[*].Address[*].City[*]` (used by the filter to iterate all values).
- `dataPathModelAware(template, model, indices, indexLastWildcard)` — walks
  the template together with the model so each field/group's **declared
  cardinality** decides whether its `[*]` is indexed (`array`, the default)
  or dropped (`single`).

## Cardinality: `single` vs `array`

`field:cardinality` / `group:cardinality` declare whether a field/group's
values are a list (`"array"`/`"list"`, the default) or a single value
(`"single"`/`"object"`). The rule is strict and committed: if `array` is
declared every value must be an array, if `single` every value must be
single — contradictions are a `CardinalityViolation` error, never a dynamic
exception. `dataPathModelAware` drops a `single` group's `[*]`; the
unflattener unwraps a `single` field's cell array on write (and errors on
more than one value unless the mode is `TakeFirst`).

## Subdomains

| Subdomain      | What it does                                                                                                                                                                                                                                                   |
| -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `core`         | Property getters, template post-processing (`schemaPath`/`dataPath`/`dataPathModelAware`/`dataPathKeepWildcards`), strict cardinality check, `assign_depths` / `validate_model` (mandatory `group:depth` + canonical `group:path_key` enforcement)             |
| `address`      | Node ids `<depth>.<key>` (`1.Name`, `2.Bio` — the mandatory `group:depth` + the key unique within the parent) and the flattened **RowKey** grammar (`'2.Lat'='1.Geo'@0`); find_by_id, linear dive, cursor moves (parent/children/next/prev)                    |
| `fieldcolumns` | Extract the model's fields as flat table columns keyed by RowKey (`ColumnFields { fields: HashMap<RowKey, ColumnField>, order: Vec<FieldColumnPosition> }`); read order, skip, reposition (remove+insert of positions), separate columns, `groupColumnIndexes` |
| `database`     | `getColumnFields` — the columns of one `db:table_collection` (by uid or join_depth+name, with skip/add), KEYED BY ROWKEY (`db:column_name` stays the SQL name in the props); `FieldValue` get/set/delete of a column's values in source data by row key        |
| `iter`         | Recursive `forEach` / `filter` / `map` walks over fields/groups in read order (callbacks get the props object)                                                                                                                                                 |
| `filter`       | `DataFilter` — evaluate query conditions (an `EntityMap` query document) against a root sequence in source data, returning the excluded indexes (see below)                                                                                                    |
| `rows`         | `RowTable { columns: Vec<String>, rows: Vec<HashMap<String, Box<dyn Reflect>>> }` — the row-map 2D table with separate column order, stack/queue row ops, `from_2d`/`to_2d` (+ per-row helpers), streaming `RowTableWriter`/`RowTableReader`                   |
| `flattener`    | Nested collections → a `rows::RowTable` SINK (columns = leaf RowKeys; cells are cloned `Box<dyn Reflect>` source values keyed by RowKey), branching per group-array element (Cartesian product); `writeToDestination`, `to_2d`                                 |
| `unflattener`  | A `rows::RowTable` STAGING → nested collection written to a destination, reading cells by RowKey, merging rows into instances by primary-key signature; cardinality-aware writes                                                                               |
| `groupindex`   | The instance/signature machinery used by the unflattener: `GroupIndexNode`, `GroupCollection`, `Signature` (cells read by column key, rendered via `Reflect::reflect_stable_string`)                                                                           |

## Filter query conditions

`filter.DataFilter` runs a query condition against every entry of a root
sequence in the source data (the root value at `rootJsonPathToValue` must be
a sequence) and returns the **indexes that did NOT pass** (go's `DataFilter.Filter`).
An empty query keeps everything. `silenceErrors = true` turns errors into
`false` instead of throwing.

Two condition shapes (go's `doc.go` example):

```jsonc
// 1. Logical operator: combine sub-conditions with And/Or, flip with Negate
{ "Type": "LogicalOperator", "LogicalOperator": "And" | "Or",
  "Negate": false, "Value": [ <query condition>, ... ] }

// 2. Field group: map schema path keys to per-field conditions
{ "Type": "FieldGroup", "Negate": false,
  "Value": { "<schema path key>": { "<condition>": { ... } } } }
```

Per-field conditions combine with AND within one field's object; the matched
values of a field (the path keeps its wildcards) combine with OR. Condition
names: `NoOfEntriesGreaterThan` / `NoOfEntriesLessThan` / `NoOfEntriesEqualTo`,
`GreaterThan` / `LessThan` / `EqualTo`, `BeginsWith` / `EndsWith` / `Contains`.
Condition data carries `AssumedFieldType` (`Text` | `Number` | `Timestamp` |
`Any`), plus `Value` or `Values` (array), `CaseInsensitive` (text),
`DateTimeFormat` (timestamp granularity: `yyyy`, `yyyy-mm`, `yyyy-mm-dd`,
`yyyy-mm-dd hh:mm`, `mm`, `hh:mm`).

### Examples (against the Employee model and a `EmployeeRow[]` source)

AND of a number range on `ID` and a text condition on `Name` — excludes
indexes `[0, 1, 3]` for products with IDs 0..3 where only "Product 2" matches:

```jsonc
{
  "Type": "LogicalOperator",
  "LogicalOperator": "And",
  "Negate": false,
  "Value": [
    {
      "Type": "FieldGroup",
      "Negate": false,
      "Value": {
        "$['group:fields'][*]['ID'][*]": {
          "GreaterThan": {
            "AssumedFieldType": "Number",
            "Value": 0,
          },
          "LessThan": {
            "AssumedFieldType": "Number",
            "Value": 3,
          },
        },
      },
    },
    {
      "Type": "FieldGroup",
      "Negate": false,
      "Value": {
        "$['group:fields'][*]['Name'][*]": {
          "EndsWith": {
            "AssumedFieldType": "Text",
            "Value": "2",
          },
        },
      },
    },
  ],
}
```

OR over a nested group's entry count and a nested field:

```jsonc
{
  "Type": "LogicalOperator",
  "LogicalOperator": "Or",
  "Negate": false,
  "Value": [
    {
      "Type": "FieldGroup",
      "Negate": false,
      "Value": {
        "$['group:fields'][*]['Address'][*]": {
          "NoOfEntriesGreaterThan": {
            "Value": 1,
          },
        },
      },
    },
    {
      "Type": "FieldGroup",
      "Negate": false,
      "Value": {
        "$['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]": {
          "BeginsWith": {
            "AssumedFieldType": "Text",
            "Value": "Streete",
          },
        },
      },
    },
  ],
}
```

Negated field condition with the root focused on one entry's group array —
the query condition itself is an `EntityMap` (serializes as plain JSON), and
the focus is given by the two `filter()` arguments `rootJsonPathKey` /
`rootJsonPathToValue`:

```json
{
  "Type": "FieldGroup",
  "Negate": true,
  "Value": {
    "$['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]": {
      "BeginsWith": {
        "AssumedFieldType": "Text",
        "Value": "City 4"
      }
    }
  }
}
```

Called as `filter.filter(query, "$['group:fields'][*]['Address'][*]", "$[2].Address")`
against a `UserProfileRow[]`, this evaluates the condition per entry of
`$[2].Address` and returns `[1]` — only the second address entry (City
"City 4") fails the negated condition.

Timestamp condition compared at `yyyy-mm-dd` granularity:

```jsonc
{
  "Type": "FieldGroup",
  "Negate": false,
  "Value": {
    "$['group:fields'][*]['Created'][*]": {
      "GreaterThan": {
        "AssumedFieldType": "Timestamp",
        "DateTimeFormat": "yyyy-mm-dd",
        "Value": "2024-01-01T00:00:00Z",
      },
    },
  },
}
```

Text equality against multiple values, case-insensitive, negated at the field
level:

```jsonc
{
  "Type": "FieldGroup",
  "Negate": true,
  "Value": {
    "$['group:fields'][*]['Name'][*]": {
      "EqualTo": {
        "AssumedFieldType": "Text",
        "CaseInsensitive": true,
        "Values": ["product 1", "PRODUCT 3"],
      },
    },
  },
}
```

## Flatten / unflatten (over `rows::RowTable`)

`flattener.Flattener` converts a nested collection into a `rows::RowTable` —
rows are `HashMap<RowKey, Box<dyn Reflect>>` maps, the column read order is
the separate `columns` vec, and every cell is a `reflect_clone` of the source
value (any reflected type, never coerced into a JSON shape; a missing value
is the empty-sequence placeholder). Nested group arrays branch into a
Cartesian product of rows; fields/groups with `view:values_in_separate_columns`
get one column per value index (`'1.Skills'@0`, `'1.Skills'@1`, or
`'2.Lat'='1.Geo'@0` for a 1-depth group — the RowKey grammar of `address`).
`writeToDestination` writes the table to a positional 2D destination
(`$[row][col]`, following the column order); `rows::to_2d`/`from_2d` convert
to/from the positional `FlattenedTable` form (e.g. CSV).

`unflattener.Unflattener` stages FROM a `RowTable`, reading cells by RowKey,
and converts it back into a nested collection in a destination, merging rows
that share a primary-key signature into one instance
(`groupindex::Signature::generate_signature` over the row map).
Flatten → unflatten round-trips the original collection (covered by a test in
`tests/unflattener/main.rs`).
