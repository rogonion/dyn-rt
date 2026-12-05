# Examples — `metadatamodel` (Rust)

Module crate: `dyn-rt-metadatamodel` (`libs/rust/metadatamodel`), facade
`dyn_rt::metadatamodel`. Feature `metadatamodel`.

Subdomains: `core`, `address`, `fieldcolumns`, `database`, `iter`, `filter`,
`flattener`, `unflattener`, `groupindex`, `rows`.

The metadata model is an extensible **`EntityMap` tree** (not a fixed
struct) — props may hold any reflected value, not just JSON scalars (e.g. a
hook source reference carrying a real function). Field/group properties use
`<section>:<key>` names (`core::props`). Structural keys are always arrays:
`group:fields` is an array whose `[0]` is the fields map; each field entry is
an array whose `[0]` is the field's props map. `group:path_key` templates
are ENFORCED to be the canonical bracket form and keep their `[*]`
placeholders (e.g. `$['group:fields'][*]['ID'][*]`); `core::data_path`
post-processes a template into the actual path to data. Every node — root
included — carries the mandatory `group:depth` record (root = `0`), stamped
by `core::application::assign_depths` and enforced at every subdomain entry
point. Filter query-condition documents are `EntityMap`s too; flattened
table cells are `Box<dyn Reflect>` (any reflected type — they are data, not
model, and never converted to a JSON shape).

Cardinality: every field/group declares `group:cardinality` /
`field:cardinality` — `"array"` (default; every value is a list) or
`"single"` (every value is a single object/scalar — a committed choice,
violations are errors, never dynamic exceptions).

See also the long-form doc:
[docs/architecture/descriptions/metadatamodel.md](../../architecture/descriptions/metadatamodel.md)
for a comprehensive nested model (groups, `db:*` column mapping, separate
columns) and the full JSON structure of filter query conditions.

Async use cases (`flatten`/`unflatten`, `FieldValue::set`) are driven in the
snippets with a std-only `block_on` helper (the same one the test suites
define; with feature `notebook-runtime`,
`dyn_rt::notebook_runtime::adapters::block_on::block_on` is the shared one).

## The model (core vocabulary)

```rust
use dyn_rt::metadatamodel::core;
use dyn_rt::reflect::entity_map;

// the model is an EntityMap tree (props may hold ANY reflected value, e.g. a
// hook reference with a real function — not just JSON scalars); assign_depths
// stamps the mandatory group:depth record (root = 0) that entry points enforce
let mut model = entity_map! {
    core::props::GROUP_PATH_KEY => "$".to_string(),
    core::FIELDS_KEY => vec![entity_map! { // "group:fields" array, [0] = fields map
        "ID" => vec![entity_map! {
            core::props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
            core::props::GROUP_IS_PRIMARY_KEY => true,
            core::props::DB_TABLE_COLLECTION_UID => "users".to_string(),
            core::props::DB_COLUMN_NAME => "id".to_string(),
        }],
        "Name" => vec![entity_map! {
            core::props::GROUP_PATH_KEY => "$['group:fields'][*]['Name'][*]".to_string(),
            core::props::DB_TABLE_COLLECTION_UID => "users".to_string(),
            core::props::DB_COLUMN_NAME => "name".to_string(),
        }],
    }],
};

core::application::assign_depths(&mut model).unwrap(); // mandatory group:depth, root = 0

assert_eq!(core::path_key_of(&model).unwrap(), "$");
assert!(core::fields_of(&model).is_ok());
assert_eq!(core::cardinality_of(&model), core::Cardinality::Array); // default
```

## core — path templates: data_path / schema_path

```rust
use dyn_rt::metadatamodel::core;

// template -> actual path to DATA: structural group:fields segments are
// removed, each remaining [*] is replaced by the given indices (default 0)
let p = core::data_path("$['group:fields'][*]['ID'][*]", &[], core::Cardinality::Array).unwrap();
assert_eq!(p, "$.ID[0]");

// Single cardinality trims the trailing [*] instead of indexing it
let p = core::data_path("$['group:fields'][*]['ID'][*]", &[], core::Cardinality::Single).unwrap();
assert_eq!(p, "$.ID");

// template -> path to the field/group's SCHEMA (structure kept)
let p = core::schema_path("$['group:fields'][*]['ID'][*]", &[0]).unwrap();
assert_eq!(p, "$['group:fields'][0].ID[0]");
```

## fieldcolumns — extract the model's columns (keyed by RowKey)

```rust
use dyn_rt::metadatamodel::{core, fieldcolumns};

let columns = fieldcolumns::extract(&model, &Default::default()).unwrap();
// each column's identity is its address::RowKey string: depth + key
assert_eq!(columns.columns().len(), 2); // ID, Name
let keys: Vec<&str> = columns.columns().iter().map(|p| p.row_key.as_str()).collect();
assert_eq!(keys, ["'1.ID'", "'1.Name'"]);
```

## database — column fields + FieldValue get/set/delete

```rust
use dyn_rt::manipulation::DynObject;
use dyn_rt::metadatamodel::{database, core};

let column_fields = database::get_column_fields(
    &model,
    &database::GetColumnFieldsOptions {
        table_collection_uid: Some("users".to_string()),
        ..Default::default()
    },
)
.unwrap();
assert_eq!(column_fields.read_order, ["'1.ID'", "'1.Name'"]); // RowKeys; db:column_name stays in the props

// read/write values by row key instead of by path:
let mut rows = /* Vec<Row> or Value matching the model */;
let mut fv = database::FieldValue::new(DynObject::new(&mut rows), &column_fields);
let values = fv.get("'1.ID'", "", &[0]).unwrap();      // path resolved from the model
let n = block_on(fv.set("'1.Name'", &box_reflect("Alicia".to_string()), "", &[0], None)).unwrap();
```

## flattener / unflattener — nested data <-> row-map table (`rows`)

```rust
use dyn_rt::manipulation::{DynObject, are_equal};
use dyn_rt::metadatamodel::{flattener, rows, unflattener};
use dyn_rt::reflect::ReflectStruct;

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
struct Row {
    #[reflect(rename = "ID")]
    id: Vec<i64>,
    #[reflect(rename = "Name")]
    name: Vec<String>,
}

let rows_src = vec![Row { id: vec![1], name: vec!["Alice".to_string()] }];

let mut fl = flattener::Flattener::new(&model).unwrap();
block_on(fl.flatten(&DynObject::read_only(&rows_src))).unwrap();
// the sink is a rows::RowTable: columns are the leaf RowKeys, cells are the
// cloned source values keyed by RowKey
let table = fl.result();
assert_eq!(table.columns, ["'1.ID'", "'1.Name'"]);
let as_2d = fl.to_2d(); // positional FlattenedTable (Vec<Vec<Box<dyn Reflect>>>), e.g. for CSV

// back: unflatten stages FROM a RowTable (rows::from_2d converts a positional
// 2D table); a schema runtime on the destination guides creation/coercion
let mut dest: Vec<Row> = Vec::new();
let mut uf = unflattener::Unflattener::new(&model, DynObject::new(&mut dest).with_runtime_opt(None)).unwrap();
block_on(uf.unflatten(table)).unwrap();
assert!(are_equal(&dest, &rows_src));

// positional in, row-map out (the postgres-rows -> csv bridge):
let row_table = rows::from_2d(&table.columns, &as_2d).unwrap();
let back_to_2d = rows::to_2d(&row_table);
```

## address — short unique ids + RowKeys for fields/groups

```rust
use dyn_rt::metadatamodel::address::{self, NodeId, RowKey};

assert_eq!(address::field_id("Bio", 2), "2.Bio");            // depth + key
let key = RowKey::parse("'2.Lat'='1.Geo'@0").unwrap();        // quoted, escaped, view part
assert_eq!(key.to_string(), "'2.Lat'='1.Geo'@0");
let props = address::find_by_id(&model, "1.Name").unwrap(); // walk the model by id -> props EntityMap
```

## rows — the row-map table (sink/staging/bridge)

```rust
use dyn_rt::metadatamodel::rows::{self, RowTable, RowTableWriter};
use dyn_rt::reflect::box_reflect;

let mut table = RowTable::new(vec!["'1.ID'".to_string(), "'1.Name'".to_string()]);
let mut row = rows::Row::new();
row.insert("'1.ID'".to_string(), box_reflect(1i64));
table.push_row(row);            // also: push_row_front / insert_row_at
let first = table.pop_row_front(); // also: pop_row / remove_row_at / flush_rows

// streaming: push positional rows, flush into a target, read row by row
let mut writer = RowTableWriter::new(table.columns.clone());
writer.push_cells(&[box_reflect(2i64), box_reflect("Bo".to_string())]).unwrap();
let mut staged = RowTable::new(vec![]);
writer.flush_into(&mut staged);
for row in rows::RowTableReader::new(&staged) { /* row.get("'1.ID'") ... */ }
```

### Mixed cardinality (array + single in one model)

A nested group with `group:cardinality: "single"` whose field is also
`"single"` — data values are plain objects/scalars, not lists:

```rust
use dyn_rt::metadatamodel::core;
use dyn_rt::reflect::entity_map;

let mut model = entity_map! {
    core::props::GROUP_PATH_KEY => "$".to_string(),
    core::FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            core::props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
        }],
        "Profile" => vec![entity_map! {
            core::props::GROUP_PATH_KEY => "$['group:fields'][*]['Profile'][*]".to_string(),
            core::props::GROUP_CARDINALITY => "single".to_string(),
            core::FIELDS_KEY => vec![entity_map! {
                "Age" => vec![entity_map! {
                    core::props::GROUP_PATH_KEY => "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]".to_string(),
                    core::props::FIELD_CARDINALITY => "single".to_string(),
                }],
            }],
        }],
    }],
};
core::application::assign_depths(&mut model).unwrap(); // mandatory group:depth, root = 0

// Single trims the trailing [*]: "$.Profile.Age" (vs "$.ID[0]" for array)
let p = core::data_path(
    "$['group:fields'][*].Profile['group:fields'][*].Age",
    &[],
    core::Cardinality::Single,
).unwrap();
assert_eq!(p, "$.Profile.Age");
```

Flatten/unflatten handle mixed cardinality the same way — a `MixedRow { id:
Vec<i64>, profile: Profile }` with `profile: { age: 30 }` flattens to a
table and unflattens back to an equal value (verified roundtrip).

## filter — query conditions over model-described data

`DataFilter` runs a query-condition `EntityMap` against every entry of the root
sequence and returns the indexes that did **not** pass. Condition shape:
`Type: "FieldGroup"` → `Value: { "<group:path_key template>": { "<Condition>":
{ "AssumedFieldType": ..., "Value": ... } } }`.

```rust
use dyn_rt::manipulation::DynObject;
use dyn_rt::metadatamodel::filter;
use dyn_rt::reflect::entity_map;

// query documents are EntityMap now (model-like; complex built-in values allowed)
let query = entity_map! {
    filter::domain::query::TYPE => filter::domain::query::TYPE_FIELD_GROUP.to_string(),
    filter::domain::query::NEGATE => false,
    filter::domain::query::VALUE => entity_map! {
        "$['group:fields'][*]['Name'][*]" => entity_map! {
            filter::domain::condition::EQUAL_TO => entity_map! {
                filter::domain::condition_props::ASSUMED_FIELD_TYPE => filter::domain::field_type::TEXT.to_string(),
                filter::domain::condition_props::VALUE => "Alice".to_string(),
            },
        },
    },
};

let mut df = filter::DataFilter::new(DynObject::read_only(&rows), &model);
let rejected = df.filter(&query, "", "").unwrap();
// rows = [Alice, Bob]  ->  rejected == [1]  (indexes where Name != "Alice")
```

Conditions: `EqualTo`, `GreaterThan`, `LessThan`, `BeginsWith`, `EndsWith`,
`Contains`, `NoOfEntries*`; combined with logical operators (`And`/`Or`,
`Negate`). Full JSON examples: the metadatamodel description doc linked above.

## iter — walk / prune the model itself

```rust
use dyn_rt::metadatamodel::iter;

let mut keys = Vec::new();
iter::for_each(&model, &mut |props| {
    if let Some(k) = props.get_str(core::props::GROUP_PATH_KEY) {
        keys.push(k.to_string());
    }
    iter::Visit::default() // set terminate/skip_fields to control the walk
})
.unwrap();
// keys == ["$['group:fields'][*]['ID'][*]", "$['group:fields'][*]['Name'][*]"]
```

`iter::filter(&mut model, callback)` removes fields/groups in place;
`iter::map` transforms props.

## groupindex — stable instance indexes for a row-map table

```rust
use std::collections::HashMap;
use dyn_rt::metadatamodel::groupindex::{GroupIndexNode, Signature};
use dyn_rt::reflect::{Reflect, box_reflect};

let sig = Signature::default(); // joins column cells (by key) with '|'
let mut row: HashMap<String, Box<dyn Reflect>> = HashMap::new();
row.insert("'1.ID'".to_string(), box_reflect(1i64));
row.insert("'1.Name'".to_string(), box_reflect("Alice".to_string()));
let key = sig.generate_signature(&row, &["'1.ID'".to_string()]);
assert_eq!(key, "1");

let mut node = GroupIndexNode::default();
let collection = node.get_or_create_group("Profile");
let (index, _) = collection.get_or_create_instance(&key, "$");      // 0 (new)
let (again, _) = collection.get_or_create_instance(&key, "$");      // 0 (same instance)
```
