//! 2-step deserialization demo (ADR 0014/0018): parse JSON/YAML/TOML text into a
//! reflect-able value (deser adapters), then convert it into a typed struct
//! through the converter registry — a root-level `$` entry executed as an
//! `execute_request` frame through the composed server to the fn kernel.
//!
//! Run: cargo run -p dyn-rt --example schema_deser --features deser,schema-fn,path-notebook

use std::rc::Rc;

use dyn_rt::jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt::jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt::jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt::jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt::jupyter_notebook_runtime::async_trait;
use dyn_rt::jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt::jupyter_notebook_runtime::domain::extensions::{FnHandler, FnRegistry};
use dyn_rt::jupyter_notebook_runtime::domain::kernel::{
    KernelBackend, KernelProvisioner, ProvisionerError,
};
use dyn_rt::jupyter_notebook_runtime::domain::models::{
    CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec,
};
use dyn_rt::jupyter_notebook_runtime::domain::wire::*;
use dyn_rt::path::SetMode;
use dyn_rt::path_notebook::adapters::{ChannelReferenceExecutor, ComposedPathNotebookRuntime};
use dyn_rt::path_notebook::domain::{REF_FN, REFERENCE_SCHEME, SCHEME_FN};
use dyn_rt::reflect::{EntityMap, Reflect, ReflectRef, ReflectStruct, box_reflect, entity_map};
use dyn_rt::schema::deser::{from_json_str, from_toml_str, from_yaml_str};
use dyn_rt::schema::{ComposedSchemaRuntime, ConvertOptions, SchemaRuntime};

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
struct User {
    #[reflect(rename = "ID")]
    id: i64,
    #[reflect(rename = "Name")]
    name: String,
    #[reflect(rename = "Email")]
    email: String,
}

/// The root-level converter entry: parsed object -> User (an fn in the
/// kernel's registry, invoked by slug over the wire).
fn to_user() -> FnHandler {
    Rc::new(|args| {
        let value = args.get("value").expect("value arg");
        let ReflectRef::Map(map) = value.reflect_ref() else {
            return Err("expected an object".to_string());
        };
        let mut id = 0i64;
        let mut name = String::new();
        let mut email = String::new();
        for (key, val) in map.reflect_iter() {
            let Some(key) = key.reflect_as_any().downcast_ref::<String>() else {
                continue;
            };
            match key.as_str() {
                "ID" => id = val.reflect_scalar_i64().unwrap_or(0),
                "Name" => name = val.reflect_scalar_string().unwrap_or_default(),
                "Email" => email = val.reflect_scalar_string().unwrap_or_default(),
                _ => {}
            }
        }
        Ok(entity_map! { "value" => box_reflect(User { id, name, email }) })
    })
}

/// A provisioner that launches the fn kernel with `to_user` registered.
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
        let backend = FnKernelBackend::new();
        backend
            .register_fn("to_user", vec!["value".to_string()], to_user())
            .map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        Ok(Box::new(backend))
    }
}

fn main() {
    // the composed server: contents + fn provisioner; the client drives it
    // over the hub (full client↔server↔kernel pipeline)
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
    let executor = Rc::new(ChannelReferenceExecutor::new(channel, ctx));

    // the converter registry: one root-level `$` entry running the fn handler
    let mut converters = ComposedPathNotebookRuntime::new(executor.clone());
    converters
        .register_ref(
            "root_user",
            "$",
            entity_map! { REFERENCE_SCHEME => SCHEME_FN.to_string(), REF_FN => "to_user".to_string() },
            SetMode::FailIfExists,
        )
        .expect("register_ref");
    let validators = ComposedPathNotebookRuntime::new(executor.clone());
    let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

    let texts = [
        (
            "json",
            r#"{"ID": 1, "Name": "amy", "Email": "amy@example.com"}"#,
        ),
        ("yaml", "ID: 1\nName: amy\nEmail: amy@example.com\n"),
        (
            "toml",
            "ID = 1\nName = \"amy\"\nEmail = \"amy@example.com\"\n",
        ),
    ];

    for (format, text) in texts {
        // step 1: text -> reflect-able serde value (serde_json::Value under
        // the hood, via the serde-json adapter in dyn-rt-reflect)
        let parsed: Box<dyn Reflect> = match format {
            "json" => from_json_str(text),
            "yaml" => from_yaml_str(text),
            "toml" => from_toml_str(text),
            _ => unreachable!(),
        }
        .expect("parse");

        // step 2: registry-driven conversion into the typed target (the `$`
        // entry runs at the root concrete path, as a frame to the fn kernel)
        let root = dyn_rt::path::parse("$");
        let options = ConvertOptions::new();
        let converted =
            block_on(runtime.convert_at(&root, parsed.as_ref(), &options)).expect("convert");
        let user = converted
            .reflect_as_any()
            .downcast_ref::<User>()
            .expect("converted to User")
            .clone();

        println!(
            "{format}: parsed as '{}' then converted -> {user:?}",
            parsed.reflect_type_name()
        );
        assert_eq!(
            user,
            User {
                id: 1,
                name: "amy".to_string(),
                email: "amy@example.com".to_string()
            }
        );
    }
    println!("all formats deserialized and converted into User");
}
