//! Per-module usage tour of the `dyn-rt` facade crate: path, reflect, schema,
//! manipulation, metadatamodel (JSON values are serde_json::Value via the
//! `serde-json` feature — there is no built-in JSON value model, ADR 0016).
//!
//! Run: cargo run -p dyn-rt --example modules --features metadatamodel,schema-fn,path-notebook

use std::rc::Rc;

use dyn_rt::jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt::jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt::jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt::jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt::jupyter_notebook_runtime::async_trait;
use dyn_rt::jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt::jupyter_notebook_runtime::domain::kernel::{
    KernelBackend, KernelProvisioner, ProvisionerError,
};
use dyn_rt::jupyter_notebook_runtime::domain::models::{
    CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec,
};
use dyn_rt::jupyter_notebook_runtime::domain::wire::*;
use dyn_rt::manipulation::DynObject;
use dyn_rt::metadatamodel::core;
use dyn_rt::metadatamodel::flattener::Flattener;
use dyn_rt::path_notebook::adapters::ChannelReferenceExecutor;
use dyn_rt::path_notebook::domain::ReferenceExecutor;
use dyn_rt::reflect::{EntityMap, ReflectStruct, box_reflect, entity_map, kind_of};
use dyn_rt::schema::{ComposedSchemaRuntime, ConvertOptions, SchemaRuntime};

struct FnProvisioner;

#[async_trait(?Send)]
impl KernelProvisioner for FnProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError> {
        Ok(vec![KernelSpec {
            name: "dynrt-fn".to_string(),
            display_name: "dyn-rt fn".to_string(),
            language: "rust".to_string(),
            metadata: EntityMap::new(),
        }])
    }

    async fn launch(
        &self,
        name: &str,
        _metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ProvisionerError> {
        assert_eq!(name, "dynrt-fn");
        Ok(Box::new(FnKernelBackend::new()))
    }
}

/// One shared executor over a composed server (full client↔server↔kernel
/// pipeline) with an empty fn registry — this tour registers no hooks.
fn empty_fn_executor() -> Rc<dyn ReferenceExecutor> {
    let contents = Rc::new(InMemoryContents::new());
    contents.put(
        "demo.ipynb",
        box_reflect(entity_map! { "nbformat" => 4i64, NB_CELLS => Vec::<EntityMap>::new() }),
    );
    let server = Rc::new(ComposedServer::new(Rc::new(FnProvisioner), contents));
    let client = InProgramClient::over_server(server);
    let session = block_on(client.create_or_get_session(CreateSessionRequest {
        path: "demo.ipynb".to_string(),
        name: None,
        session_type: None,
        kernel: KernelSelection {
            name: "dynrt-fn".to_string(),
        },
    }))
    .expect("session");
    let channel = block_on(client.connect_channels(&session.kernel.id)).expect("channel");
    let ctx = ExecutionContext {
        session_id: session.id,
        notebook_metadata: EntityMap::new(),
        cell_metadata: None,
    };
    Rc::new(ChannelReferenceExecutor::new(channel, ctx))
}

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
    let segments = dyn_rt::path::parse("$.ID[0]");
    println!("path: {segments}");

    // -- reflect: runtime reflection over a native struct -------------------
    let user = User {
        id: vec![1],
        name: vec!["Alice".to_string()],
    };
    println!("reflect kind: {:?}", kind_of(&user));

    // -- schema: converter registry over path-notebook (ADR 0014/0018) ------
    // entries execute as execute_request frames through the composed server's
    // fn kernel; here an empty registry (no entries registered)
    let executor = empty_fn_executor();
    let runtime = ComposedSchemaRuntime::new(
        Box::new(dyn_rt::path_notebook::ComposedPathNotebookRuntime::new(
            executor.clone(),
        )),
        Box::new(dyn_rt::path_notebook::ComposedPathNotebookRuntime::new(
            executor.clone(),
        )),
    );
    let path = dyn_rt::path::parse("$.ID[0]");
    let has = runtime.has_converter_at(&path, false);
    println!("schema has_converter_at $.ID[0]: {has}");
    let converted = block_on(runtime.convert_at(
        &dyn_rt::path::parse("$.nope"),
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
    // the model is an EntityMap tree now (props may hold any reflected value)
    let model = entity_map! {
        core::props::GROUP_PATH_KEY => "$".to_string(),
        core::FIELDS_KEY => vec![entity_map! {
            "ID" => vec![entity_map! {
                core::props::GROUP_PATH_KEY => "$['group:fields'][*].ID[*]".to_string(),
                core::props::GROUP_IS_PRIMARY_KEY => true,
            }],
        }],
    };
    let data_path =
        core::data_path("$['group:fields'][*].ID[*]", &[], core::Cardinality::Array).unwrap();
    println!("metadatamodel data_path: {data_path}");

    let mut flattener = Flattener::new(&model).unwrap();
    block_on(flattener.flatten(&DynObject::read_only(&user))).unwrap();
    // cells are cloned reflected values now — render them stably for display
    let table: Vec<Vec<String>> = flattener
        .result()
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| dyn_rt::metadatamodel::groupindex::render_stable_string(cell.as_ref()))
                .collect()
        })
        .collect();
    println!("metadatamodel table: {table:?}");
}
