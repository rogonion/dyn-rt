# dyn-rt-metadatamodel

The **metadata model** on top of the dynamic layer (ADR 0007): an extensible
`EntityMap` tree, not a concrete struct — props may hold any reflected value
(e.g. hook references with real functions), every node carries the mandatory
`group:depth` record (root = `0.$`), and field/group property keys are
namespaced `<section>:<key>` (e.g. `group:fields`, `group:path_key`).

One submodule per subdomain under `src/` (`core`, `address`, `database`,
`fieldcolumns`, `filter`, `iter`, `flattener`, `unflattener`, plus the
reusable `groupindex` and `rows`), each with its own `domain.rs` /
`application.rs`; `tests/<sub>/main.rs` mirrors them. Branch note
(`jupyter-server`): this module is **schema-free** — there is no
`SchemaRuntime` integration; conversion/validation of _data_ lives in the
runtime kernel stack (`dyn-rt-stack` + key-router/fn/manipulation kernels),
not here.

Features:

- `core` — model vocabulary: `group:*` props, `<section>:<key>` namespacing, canonical bracket-form `group:path_key` templates with `data_path` / `schema_path` post-processing, cardinality (single/array), depth assign/validate
- `address` — node ids `<depth>.<key>` and the flattened `RowKey` grammar (`'2.Lat'='1.Geo'@0`); find/walk by id, linear dive, cursor moves (next/prev in dive)
- `fieldcolumns` — extract the model's fields as flat table columns keyed by `RowKey` (`extract`, `ExtractOptions`, `ColumnFields`, reposition moves)
- `database` — table-collection columns + `FieldValue` get/set/delete at a column path (`get_column_fields`, `field_value_path`)
- `filter` — query conditions (`DataFilter`, `LogicalOperator`, `FilterContext`) with default processors (equal, number, text, timestamp, number-of-entries)
- `iter` — tree iteration with filter decisions (`for_each`, `filter`, `map`, `Visit`)
- `rows` — the row-map table `RowTable` (rows = key→cell maps, column key = flattened `RowKey`): 2D conversions (`row_from_2d`/`row_to_2d`, `from_2d`/`to_2d` aka `FlattenedTable`), streaming writer/reader, and stack/queue-style single-row management (`push_row`/`push_row_front`/`insert_row_at`, `pop_row`/`pop_row_front`/`remove_row_at`, `flush_rows`)
- `flattener` / `unflattener` — nested data ↔ `RowTable` (`Flattener::flatten` into the table, `Unflattener` staging back out), pivoting on `rows`
- `groupindex` — instance/signature machinery extracted from `unflattener` (`GroupIndexNode`, `GroupCollection`, `Signature`)

Use cases:

- describing tabular/nested data shapes as a model (fields, groups, views) and flattening/unflattening data against it
- exporting rows (e.g. Postgres rows → CSV) via `flattener` → `rows::RowTable` → 2D, and the reverse via `unflattener`
- querying model/data trees with `filter` conditions and `iter` walks

## Contents

- [dyn-rt-metadatamodel](#dyn-rt-metadatamodel)
  - [Contents](#contents)
  - [The model at a glance](#the-model-at-a-glance)
  - [File organization (`src/lib.rs`)](#file-organization-srclib-rs)
  - [`src/core/`](#srccore)
  - [`src/address/`](#srcaddress)
  - [`src/fieldcolumns/`](#srcfieldcolumns)
  - [`src/database/`](#srcdatabase)
  - [`src/rows/`](#srcrows)
  - [`src/flattener/` + `src/unflattener/`](#srcflattener--srcunflattener)
  - [`src/filter/`](#srcfilter)
  - [`src/iter/`](#srciter)
  - [`src/groupindex/`](#srcgroupindex)
  - [`src/error.rs`](#srcerrorrs)

## The model at a glance

```rust
use dyn_rt_metadatamodel::core::{self, Cardinality, FIELDS_KEY, props};
use dyn_rt_reflect::entity_map;

// a model is just an EntityMap tree: root group props + group:fields entries
let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    props::GROUP_NAME => "User".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
            props::FIELD_DATA_TYPE => "Number".to_string(),
        }],
    }],
};

// stamp the mandatory group:depth record on every node (root = 0)
core::assign_depths(&mut model).unwrap();
assert_eq!(core::depth_of(&model).unwrap(), 0);

// a field's group:path_key template resolves to a JSONPath into the DATA:
let path = core::data_path("$['group:fields'][*]['ID'][*]", &[7], Cardinality::Array).unwrap();
assert_eq!(path, "$.ID[7]");
```

## File organization (`src/lib.rs`)

`src/lib.rs` declares one `pub mod` per subdomain and re-exports
`MetadatamodelError`. Each submodule has `domain.rs` (types, constants, ports)
and `application.rs` (use cases), both re-exported from the submodule's
`mod.rs`; the test suites mirror them as `tests/<sub>/main.rs` (ADR 0009).
There are no `adapters/` dirs — the model is pure shape logic over
`dyn-rt-reflect` + `dyn-rt-manipulation` + `dyn-rt-jsonpath`; anything IO- or
runtime-flavored (conversion/validation, kernels) belongs to the runtime
kernel stack under `libs/rust/runtime/`.

## `src/core/`

**What it means to be the core:** the model _vocabulary_ — what a model is
(`MetadataModel` = an `EntityMap` whose root is a group), which props every
node carries (`group:path_key`, `group:depth`, `group:name`,
`group:cardinality`, `field:*`, `view:*`, `db:*`, … under the `props` const
module), and how the canonical bracket-form `group:path_key` templates
(`$['group:fields'][*]['ID'][*]` ) are post-processed into real JSONPaths —
`schema_path` into the model itself, `data_path` into the data.

- `domain.rs` — `MetadataModel` (= `EntityMap`), `FIELDS_KEY` =
  `"group:fields"`, the `props` const module, `Cardinality` (single/array)
- `application.rs` — `prop` / `prop_str` / `path_key_of` / `name_of` /
  `fields_of` / `props_of` (+ `_mut`), `cardinality_of`, `depth_of`,
  `assign_depths`, `validate_depths`, `validate_model`,
  `validate_path_keys`, `check_value_cardinality`, `is_group`,
  `read_order_of`, `set_prop`, `merge_props`, and the template machinery
  `parse_template` / `schema_path` / `data_path` / `data_path_model_aware` /
  `data_path_keep_wildcards`

### Example

```rust
use dyn_rt_metadatamodel::core::{self, Cardinality, FIELDS_KEY, props};
use dyn_rt_reflect::entity_map;

let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    props::GROUP_NAME => "User".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
            props::FIELD_DATA_TYPE => "Number".to_string(),
            props::GROUP_IS_PRIMARY_KEY => true,
        }],
        "Bio" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Bio'][*]".to_string(),
            props::FIELD_CARDINALITY => "single".to_string(),
        }],
    }],
};
core::assign_depths(&mut model).unwrap();
core::validate_model(&model).unwrap();

// read props back out of the tree
let fields = core::fields_of(&model).unwrap();
let id_props = core::props_of(fields.get("ID").unwrap()).unwrap();
assert_eq!(core::path_key_of(id_props).unwrap(), "$['group:fields'][*]['ID'][*]");
assert_eq!(core::cardinality_of(id_props), Cardinality::Array);
assert_eq!(core::name_of(&model, "?"), "User");

// template -> schema path (into the model) vs data path (into the data)
assert_eq!(
    core::schema_path("$['group:fields'][*]['ID'][*]", &[0]).unwrap(),
    "$['group:fields'][0].ID[0]"
);
assert_eq!(
    core::data_path("$['group:fields'][*]['Bio'][*]", &[], Cardinality::Single).unwrap(),
    "$.Bio"
);
```

## `src/address/`

**What it means to be an address:** every field/group node in the model has a
stable id `"<depth>.<key>"` (root = `ROOT_ID = "0.$"`), and every table column
has a flattened `RowKey` (`'2.Lat'='1.Geo'@0` — quoted node id, optional
`@field_index`, then the enclosing-group chain joined by `|`). The application
layer walks the model by these ids: find, the depth-first `linear_dive`
cursor order, and parent/children/next/prev moves.

- `domain.rs` — `ROOT_ID`, `NodeId` (`new` / `root` / `parse` / `Display`),
  `field_id`, `RowKey` (`new` / `with_field_index` / `parse` / `Display`)
- `application.rs` — `find_by_id`, `linear_dive`, `parent_of`, `children_of`,
  `next_in_dive`, `prev_in_dive`

### Example

```rust
use dyn_rt_metadatamodel::address::{
    NodeId, RowKey, children_of, field_id, find_by_id, linear_dive, next_in_dive, parent_of,
};
use dyn_rt_metadatamodel::core::{FIELDS_KEY, assign_depths, props};
use dyn_rt_reflect::entity_map;

let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
        }],
        "Details" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]".to_string(),
            FIELDS_KEY => vec![entity_map! {
                "City" => vec![entity_map! {
                    props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]".to_string(),
                }],
            }],
        }],
    }],
};
assign_depths(&mut model).unwrap();

// linear dive: every node in depth-first read order, root first
let dive: Vec<String> = linear_dive(&model)
    .unwrap()
    .iter()
    .map(|(id, _)| id.to_string())
    .collect();
assert_eq!(dive, vec!["0.$", "1.ID", "1.Details", "2.City"]);

// cursor moves and lookups by id
assert_eq!(parent_of(&model, "2.City").unwrap().unwrap().to_string(), "1.Details");
assert_eq!(next_in_dive(&model, "1.ID").unwrap().unwrap().to_string(), "1.Details");
assert_eq!(children_of(&model, "1.Details").unwrap().len(), 1);
assert!(find_by_id(&model, "1.Details").is_ok());

// RowKey: the flattened column-key grammar round-trips through Display/parse
assert_eq!(field_id("Bio", 2), "2.Bio");
assert_eq!(RowKey::new(NodeId::new("Name", 1)).to_string(), "'1.Name'");
assert_eq!(
    RowKey::parse("'2.Lat'='1.Geo'@0").unwrap().to_string(),
    "'2.Lat'='1.Geo'@0"
);
```

## `src/fieldcolumns/`

**What it means to be a column extraction:** the model's fields laid out as
flat table columns — each column is keyed by its `RowKey` and keeps the
field's props; `view:*` props (separate columns, column position) shape the
layout. `extract` walks the model in read order; `ExtractOptions.skip`/`add`
(`PropMatch` entries) filter or annotate what gets extracted, and pending
`view:column_position` moves are applied by `ColumnFields::reposition`.

- `domain.rs` — `ColumnField` (props + converter/validator slots + skip flag),
  `ColumnFields` (fields map + ordered `FieldColumnPosition`s, `get_by_key`,
  `columns`, `push_move`/`reposition`), `FieldColumnPosition`,
  `GroupColumnRef`, `ColumnMove`
- `application.rs` — `extract`, `PropMatch`, `ExtractOptions`, row-key builders
  (`field_row_key`, `field_separate_row_key`, `group_leaf_row_key`),
  `max_flat_columns`, `group_column_indexes`, skip

### Example

```rust
use dyn_rt_metadatamodel::core::{FIELDS_KEY, assign_depths, props};
use dyn_rt_metadatamodel::fieldcolumns::{ExtractOptions, extract};
use dyn_rt_reflect::entity_map;

let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
            props::GROUP_NAME => "ID".to_string(),
        }],
        "Site" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Site'][*]".to_string(),
            FIELDS_KEY => vec![entity_map! {
                "City" => vec![entity_map! {
                    props::GROUP_PATH_KEY => "$['group:fields'][*]['Site'][*]['group:fields'][*]['City'][*]".to_string(),
                    props::GROUP_NAME => "City".to_string(),
                }],
            }],
        }],
    }],
};
assign_depths(&mut model).unwrap();

let columns = extract(&model, &ExtractOptions::default()).unwrap();
let keys: Vec<String> = columns.columns().iter().map(|p| p.row_key.clone()).collect();
assert_eq!(keys, vec!["'1.ID'".to_string(), "'2.City'".to_string()]);

let city = columns.get_by_key("'2.City'").unwrap();
assert_eq!(
    city.props.get(props::GROUP_NAME).unwrap().reflect_stable_string(),
    "City"
);
```

## `src/database/`

**What it means to be the database view:** selecting one _table collection_
out of the model (by `db:table_collection_uid`, or by `db:join_depth` +
`db:table_collection_name`) as an ordered set of columns, and then reading /
writing / deleting _field values_ in a source document through those columns
— `FieldValue` resolves a column's `RowKey` (+ suffix path + indices) to a
concrete JSONPath via `field_value_path` and runs the manipulation
get/set/delete there. Values are applied as-is: conversion/validation of
data is the runtime kernel stack's job, not this module's.

- `domain.rs` — `ColumnFields` (`read_order`, `fields`, `get`)
- `application.rs` — `GetColumnFieldsOptions`, `get_column_fields`,
  `field_value_path`, `FieldValue` (`new`, `get`, `set`, `delete`)

### Example

```rust
use dyn_rt_manipulation::application::DynObject;
use dyn_rt_metadatamodel::core::{FIELDS_KEY, assign_depths, props};
use dyn_rt_metadatamodel::database::{FieldValue, GetColumnFieldsOptions, get_column_fields};
use dyn_rt_reflect::{Reflect, entity_map};

let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    props::DB_TABLE_COLLECTION_UID => "Product".to_string(),
    props::DB_JOIN_DEPTH => 0i64,
    props::DB_TABLE_COLLECTION_NAME => "Product".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
            props::DB_TABLE_COLLECTION_UID => "Product".to_string(),
            props::DB_JOIN_DEPTH => 0i64,
            props::DB_TABLE_COLLECTION_NAME => "Product".to_string(),
            props::DB_COLUMN_NAME => "ID".to_string(),
            props::GROUP_IS_PRIMARY_KEY => true,
        }],
        "Name" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Name'][*]".to_string(),
            props::DB_TABLE_COLLECTION_UID => "Product".to_string(),
            props::DB_JOIN_DEPTH => 0i64,
            props::DB_TABLE_COLLECTION_NAME => "Product".to_string(),
            props::DB_COLUMN_NAME => "Name".to_string(),
        }],
    }],
};
assign_depths(&mut model).unwrap();

let columns = get_column_fields(
    &model,
    &GetColumnFieldsOptions {
        table_collection_uid: Some("Product".to_string()),
        ..Default::default()
    },
)
.unwrap();
assert!(columns.get("'1.ID'").is_some());
assert!(columns.get("'1.Name'").is_some());

// field values through the columns, against a source document
let mut source = entity_map! {
    "ID" => vec![1i64],
    "Name" => vec!["Twinkies".to_string()],
};
{
    let mut fv = FieldValue::new(DynObject::new(&mut source), &columns);
    let found = fv.get("'1.ID'", "", &[]).unwrap();
    assert_eq!(found[0].reflect_scalar_i64(), Some(1));
    assert_eq!(fv.set("'1.Name'", &"SnoBalls".to_string(), "", &[]).unwrap(), 1);
    assert_eq!(fv.delete("'1.Name'", "", &[]).unwrap(), 1);
}
```

## `src/rows/`

**What it means to be a row table:** the flattened 2D table — `RowTable` holds
named `columns` (the flattened `RowKey`s) and `rows`, where each `Row` is a
key→cell map. Beyond plain table semantics it offers stack/queue-style
single-row management (`push_row`/`push_row_front`/`insert_row_at` vs
`pop_row`/`pop_row_front`/`remove_row_at`/`flush_rows`), 2D conversions
(`from_2d`/`to_2d` = `FlattenedTable`, `row_from_2d`/`row_to_2d`), and
streaming `RowTableWriter`/`RowTableReader`.

- `domain.rs` — `Row`, `FlattenedRow`, `FlattenedTable`, `RowTable` (`new`,
  `column_index`, `push_row`, `push_row_front`, `insert_row_at`, `pop_row`,
  `pop_row_front`, `remove_row_at`, `flush_rows`, `get_cell`, `len`,
  `is_empty`, `iter`), `clone_row`
- `application.rs` — `empty_cell`, `row_from_2d`, `row_to_2d`, `from_2d`,
  `to_2d`, `RowTableWriter` (`new`, `push_row`, `push_cells`, `flush_into`,
  `table`, `into_table`), `RowTableReader` (`new`, `columns`, `remaining`,
  `cell`; an `ExactSizeIterator`), `clone_rows`

### Example

```rust
use dyn_rt_metadatamodel::rows::{Row, RowTable, from_2d, to_2d};
use dyn_rt_reflect::{Reflect, box_reflect};

fn row(id: i64, name: &str) -> Row {
    let mut row: Row = std::collections::HashMap::new();
    row.insert("ID".to_string(), box_reflect(id));
    row.insert("Name".to_string(), box_reflect(name.to_string()));
    row
}

let mut table = RowTable::new(vec!["ID".to_string(), "Name".to_string()]);
table.push_row(row(1, "a"));
table.push_row_front(row(0, "first"));
assert_eq!(table.len(), 2);
assert_eq!(table.get_cell(0, "ID").unwrap().reflect_scalar_i64(), Some(0));

// stack/queue-style single-row management
let popped = table.pop_row().unwrap();
assert_eq!(popped.get("ID").unwrap().reflect_scalar_i64(), Some(1));
assert_eq!(table.flush_rows().len(), 1);
assert!(table.is_empty());

// 2D conversions round-trip
let mut t = RowTable::new(vec!["ID".to_string()]);
t.push_row({
    let mut r: Row = std::collections::HashMap::new();
    r.insert("ID".to_string(), box_reflect(5i64));
    r
});
let flat = to_2d(&t); // FlattenedTable = Vec<Vec<Box<dyn Reflect>>>
let back = from_2d(&["ID".to_string()], &flat).unwrap();
assert_eq!(back.len(), 1);
assert_eq!(back.get_cell(0, "ID").unwrap().reflect_scalar_i64(), Some(5));
```

## `src/flattener/` + `src/unflattener/`

**What it means to flatten/unflatten:** converting between nested source data
and the flat `RowTable`, driven by the model — `Flattener` sinks a source
`DynObject` into its `RowTable` (`flatten`, async; `result` / `to_2d` /
`write_to_destination` / `copy_table`), `Unflattener` stages a `RowTable`
back into nested data in a destination `DynObject` (`unflatten`, async),
using the `groupindex` machinery to match group instances across rows.

- `flattener/domain.rs` — `ConversionNode`
- `flattener/application.rs` — `Flattener` (`new`, `with_column_fields`,
  `flatten`, `result`, `to_2d`, `reset`, `write_to_destination`), `copy_table`
- `unflattener/domain.rs` — `SingleCellMode`, `GroupIndexTree`
- `unflattener/application.rs` — `Unflattener` (`new`, `with_column_fields`,
  `unflatten`)

### Example

```rust
use dyn_rt_manipulation::application::DynObject;
use dyn_rt_metadatamodel::core::{FIELDS_KEY, assign_depths, props};
use dyn_rt_metadatamodel::flattener::Flattener;
use dyn_rt_metadatamodel::unflattener::Unflattener;
use dyn_rt_reflect::entity_map;
use serde_json::json;

// flatten()/unflatten() are async — drive them with any executor; the test
// suites use this std-only block_on:
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    fn no_op(_: *const ()) {}
    static VT: RawWakerVTable =
        RawWakerVTable::new(|_| RawWaker::new(std::ptr::null(), &VT), no_op, no_op, no_op);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VT)) };
    let mut cx = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        if let Poll::Ready(out) = Pin::new(&mut future).poll(&mut cx) {
            return out;
        }
    }
}

let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    props::GROUP_NAME => "User".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
        }],
        "Name" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Name'][*]".to_string(),
        }],
    }],
};
assign_depths(&mut model).unwrap();

// source data: a root sequence of entries (array cardinality at the root)
let source = json!([{"ID": [1], "Name": ["Ada"]}]);

// nested data -> RowTable
let mut flattener = Flattener::new(&model).unwrap();
block_on(flattener.flatten(&DynObject::read_only(&source))).unwrap();
let table = flattener.result().clone();
assert_eq!(table.len(), 1);
assert_eq!(table.columns, vec!["'1.ID'".to_string(), "'1.Name'".to_string()]);

// RowTable -> nested data (round trip; the destination is a pre-sized
// root sequence, e.g. one empty entry per expected row)
let mut dest = json!([{}]);
{
    let mut unflattener = Unflattener::new(&model, DynObject::new(&mut dest)).unwrap();
    block_on(unflattener.unflatten(&table)).unwrap();
}
assert_eq!(dest, json!([{"ID": [1], "Name": ["Ada"]}]));
```

## `src/filter/`

**What it means to filter:** evaluating a _query condition_ document (an
`EntityMap` like the model: logical operators `And`/`Or` with `Negate`,
`FieldGroup` entries keyed by the field's `group:path_key` template, each
holding named conditions such as `GreaterThan`, `Contains`,
`NoOfEntriesGreaterThan` with `Value`/`AssumedFieldType` props) against every
entry of a root sequence in source data — `DataFilter::filter` returns the
indexes that did NOT pass. Condition evaluation is pluggable through the
`FilterContext` port and `ConditionProcessor` fn type; `conditions.rs` ships
the defaults.

- `domain.rs` — `query` / `condition` / `condition_props` / `field_type` /
  `timestamp_format` const modules, `LogicalOperator`, `FilterContext`
  (port), `ConditionProcessor`
- `conditions.rs` — `default_filter_processors`, `is_condition_true`,
  `default_equal_true`, `number_condition_true`, `text_condition_true`,
  `timestamp_condition_true`, `number_of_entries_condition_true`
- `application.rs` — `DataFilter` (`new`, `filter`, `silence_errors`)

### Example

```rust
use dyn_rt_manipulation::application::DynObject;
use dyn_rt_metadatamodel::core::{FIELDS_KEY, assign_depths, props};
use dyn_rt_metadatamodel::filter::DataFilter;
use dyn_rt_metadatamodel::filter::domain::{condition, condition_props, field_type, query};
use dyn_rt_reflect::{Reflect, entity_map};

let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "Name" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Name'][*]".to_string(),
        }],
    }],
};
assign_depths(&mut model).unwrap();

let source: Box<dyn Reflect> = Box::new(vec![
    entity_map! { "Name" => vec!["Product 0".to_string()] },
    entity_map! { "Name" => vec!["Product 1".to_string()] },
    entity_map! { "Name" => vec!["Product 2".to_string()] },
]);

// query: FieldGroup { Name: { Contains: { AssumedFieldType: Text, Value: "1" } } }
let query_doc = entity_map! {
    query::TYPE => query::TYPE_FIELD_GROUP.to_string(),
    query::NEGATE => false,
    query::VALUE => entity_map! {
        "$['group:fields'][*]['Name'][*]" => entity_map! {
            condition::CONTAINS => entity_map! {
                condition_props::ASSUMED_FIELD_TYPE => field_type::TEXT.to_string(),
                condition_props::VALUE => "1".to_string(),
            },
        },
    },
};

let mut data_filter = DataFilter::new(DynObject::read_only(source.as_ref()), &model);
let excluded = data_filter.filter(&query_doc, "", "").unwrap();
assert_eq!(excluded, vec![0, 2]); // only "Product 1" passes
```

## `src/iter/`

**What it means to iterate the model:** walking every field/group of a group
recursively in `group:read_order_of_fields` order with a callback that
decides per node — `for_each` just visits (`Visit::CONTINUE`/`TERMINATE`,
with `skip_fields`), `filter` removes nodes in place (`FilterDecision::RETAIN`/
`REMOVE`), `map` replaces entries in place (callback returns the new entry
array + skip flag).

- `domain.rs` — `Visit` (`CONTINUE`, `TERMINATE`), `FilterDecision` (`RETAIN`,
  `REMOVE`)
- `application.rs` — `for_each`, `filter`, `map` (+ `MapCallback`)

### Example

```rust
use dyn_rt_metadatamodel::core::{self, FIELDS_KEY, assign_depths, props};
use dyn_rt_metadatamodel::iter::{FilterDecision, Visit, filter, for_each};
use dyn_rt_reflect::entity_map;

let mut model = entity_map! {
    props::GROUP_PATH_KEY => "$".to_string(),
    FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
            props::GROUP_NAME => "ID".to_string(),
        }],
        "Name" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Name'][*]".to_string(),
            props::GROUP_NAME => "Name".to_string(),
        }],
        "Details" => vec![entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]".to_string(),
            props::GROUP_NAME => "Details".to_string(),
            FIELDS_KEY => vec![entity_map! {
                "City" => vec![entity_map! {
                    props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]".to_string(),
                    props::GROUP_NAME => "City".to_string(),
                }],
            }],
        }],
    }],
};
assign_depths(&mut model).unwrap();

// visit every field/group in read order (depth-first)
let mut names = Vec::new();
for_each(&model, &mut |props_map| {
    names.push(core::name_of(props_map, "?"));
    Visit::CONTINUE
})
.unwrap();
assert_eq!(names, vec!["ID", "Name", "Details", "City"]);

// remove the Name field from the model in place
filter(&mut model, &mut |props_map| {
    if core::name_of(props_map, "") == "Name" {
        FilterDecision::REMOVE
    } else {
        FilterDecision::RETAIN
    }
})
.unwrap();
assert!(core::fields_of(&model).unwrap().get("Name").is_none());
assert!(core::fields_of(&model).unwrap().get("ID").is_some());
```

## `src/groupindex/`

**What it means to be the group index:** the instance machinery the
unflattener uses to match rows to group instances — a `GroupIndexNode` per
instance, a `GroupCollection` of instances keyed by `Signature` (a
deterministic row key over primary-key columns, cells rendered with
`render_stable_string` and joined by `join_symbol`).

- `domain.rs` — `GroupIndexNode` (`get_or_create_group`), `GroupCollection`
  (`get_or_create_instance`, `next_index`, `instances`), `Signature`
  (`generate_signature`), `render_stable_string`

### Example

```rust
use dyn_rt_metadatamodel::groupindex::{GroupIndexNode, Signature, render_stable_string};
use dyn_rt_metadatamodel::rows::Row;
use dyn_rt_reflect::{box_reflect, Reflect};

let mut row: Row = std::collections::HashMap::new();
row.insert("'1.ID'".to_string(), box_reflect(7i64));
row.insert("'1.Name'".to_string(), box_reflect("Ada".to_string()));

// a deterministic signature over the given column keys
let sig = Signature::default();
assert_eq!(
    sig.generate_signature(&row, &["'1.ID'".to_string(), "'1.Name'".to_string()]),
    "7|Ada"
);
assert_eq!(render_stable_string(&7i64), "7");

// instance tree: group -> signature -> node with its index
let mut root = GroupIndexNode::default();
let (index, node) = root
    .get_or_create_group("Profile")
    .get_or_create_instance("7|Ada", "$.Profile[0]");
assert_eq!(index, 0);
assert_eq!(node.path_key, "$.Profile[0]");
// same signature again -> same instance, next index only for new ones
let (again, _) = root
    .get_or_create_group("Profile")
    .get_or_create_instance("7|Ada", "$.Profile[0]");
assert_eq!(again, 0);
```

## `src/error.rs`

One error enum for the whole module, `MetadatamodelError` — one variant per
failure class:

- `InvalidModel` / `MissingProperty` / `CardinalityViolation` /
  `PathTemplateInvalid` — model structure and template problems (`core`, `address`)
- `FieldValue` / `Filter` — column/field-value and query-condition failures (`database`, `filter`)
- `Manipulation` — wraps `dyn-rt-manipulation` errors (path resolution against source data)
- `JsonPath` / rows and flattener errors — wrapped `dyn-rt-jsonpath` and row-table failures

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
