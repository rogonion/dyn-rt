//! Per-module usage tour of the `dyn-rt` facade crate: path, reflect, schema,
//! manipulation, metadatamodel (JSON values are serde_json::Value via the
//! `serde-json` feature — there is no built-in JSON value model, ADR 0016).
//!
//! Run: cargo run -p dyn-rt --example modules --features metadatamodel,schema-rust-fn,jsonpath-notebook

use dyn_rt::manipulation::DynObject;
use dyn_rt::metadatamodel::core;
use dyn_rt::metadatamodel::flattener::Flattener;
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::reflect::{ReflectStruct, box_reflect, entity_map, kind_of};
use dyn_rt::schema::{ConvertOptions, DynRtSchemaRuntime, SchemaRuntime};

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
struct User {
    #[reflect(rename = "ID")]
    id: Vec<i64>,
    #[reflect(rename = "Name")]
    name: Vec<String>,
}

fn main() {
    // -- a JSON-ish document as an EntityMap (the dynamic map type) ---------
    let mut doc = entity_map! {
        "ID" => vec![101i64],
        "Name" => vec!["Alice".to_string()],
    };

    // -- path: parse a JSONPath into segments (Display renders it back) ----
    let segments = dyn_rt::jsonpath::parse("$.ID[0]");
    println!("path: {segments}");

    // -- reflect: runtime reflection over a native struct -------------------
    let user = User {
        id: vec![1],
        name: vec!["Alice".to_string()],
    };
    println!("reflect kind: {:?}", kind_of(&user));

    // -- schema: converter registry over jsonpath-notebook (ADR 0014) -----------
    let runtime = DynRtSchemaRuntime::new(
        Box::new(dyn_rt::jsonpath_notebook::JsonPathContentsService::new(
            dyn_rt::rust_fn::FnSource::new(),
            dyn_rt::rust_fn::FnKernel::new(),
        )),
        Box::new(dyn_rt::jsonpath_notebook::JsonPathContentsService::new(
            dyn_rt::rust_fn::FnSource::new(),
            dyn_rt::rust_fn::FnKernel::new(),
        )),
    );
    let path = dyn_rt::jsonpath::parse("$.ID[0]");
    let has = runtime.has_converter_at(&path, false);
    println!("schema has_converter_at $.ID[0]: {has}");
    let converted = block_on(runtime.convert_at(
        &dyn_rt::jsonpath::parse("$.nope"),
        &dyn_rt::reflect::box_reflect(1i64),
        &ConvertOptions::new(),
    ));
    match converted {
        Ok(value) => println!("schema convert_at $.nope -> {}", value.reflect_type_name()),
        Err(err) => println!("schema convert_at with no entry errors: {err}"),
    }

    // -- manipulation: DynObject get / set / delete at a JSONPath -----------
    {
        let mut obj = DynObject::new(&mut doc);
        let found = obj.get("$.ID[0]").unwrap();
        println!("manipulation get count: {}", found.len());
        block_on(obj.set("$.Name[0]", &box_reflect("Alicia".to_string()))).unwrap();
        obj.delete("$.ID").unwrap();
    }
    let rendered: Vec<String> = doc
        .iter()
        .map(|(k, v)| {
            format!(
                "{k}: {}",
                dyn_rt::metadatamodel::groupindex::render_stable_string(v)
            )
        })
        .collect();
    println!("manipulation after set/delete: {{{}}}", rendered.join(", "));

    // -- metadatamodel: templated group:path_key + flatten to a 2D table ----
    // the model is an EntityMap tree now (props may hold any reflected value);
    // assign_depths stamps the mandatory group:depth record (root = 0)
    let mut model = entity_map! {
        core::props::GROUP_PATH_KEY => "$".to_string(),
        core::FIELDS_KEY => vec![entity_map! {
            "ID" => vec![entity_map! {
                core::props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
                core::props::GROUP_IS_PRIMARY_KEY => true,
            }],
        }],
    };
    core::application::assign_depths(&mut model).unwrap();
    let data_path = core::data_path(
        "$['group:fields'][*]['ID'][*]",
        &[],
        core::Cardinality::Array,
    )
    .unwrap();
    println!("metadatamodel data_path: {data_path}");

    let mut flattener = Flattener::new(&model).unwrap();
    block_on(flattener.flatten(&DynObject::read_only(&user))).unwrap();
    // the result is a row-map table: columns are the leaf RowKeys, cells are
    // cloned reflected values — render them stably for display
    let result = flattener.result();
    println!("metadatamodel columns: {:?}", result.columns);
    let table: Vec<Vec<String>> = result
        .rows
        .iter()
        .map(|row| {
            result
                .columns
                .iter()
                .map(|key| match row.get(key) {
                    Some(cell) => {
                        dyn_rt::metadatamodel::groupindex::render_stable_string(cell.as_ref())
                    }
                    None => "<missing>".to_string(),
                })
                .collect()
        })
        .collect();
    println!("metadatamodel table: {table:?}");
}
