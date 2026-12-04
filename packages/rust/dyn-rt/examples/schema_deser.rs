//! 2-step deserialization demo (ADR 0014): parse JSON/YAML/TOML text into a
//! reflect-able value (deser adapters), then convert it into a typed struct
//! through the converter registry (a root-level entry executed by the fn
//! kernel) via `convert_tree`.
//!
//! Run: cargo run -p dyn-rt --example schema_deser --features deser,schema-rust-fn,jsonpath-notebook

use dyn_rt::jsonpath::SetMode;
use dyn_rt::jsonpath_notebook::ComposedPathContentsService;
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt::reflect::{Reflect, ReflectRef, ReflectStruct, box_reflect, entity_map};
use dyn_rt::rust_fn::FnSource;
use dyn_rt::schema::ComposedSchemaRuntime;
use dyn_rt::schema::deser::{from_json_str, from_toml_str, from_yaml_str};
use dyn_rt::schema::{ConvertOptions, SchemaRuntime};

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

/// The root-level converter entry: parsed object -> User.
fn to_user() -> Box<dyn dyn_rt::notebook_runtime::adapters::runtimes::Handler> {
    handler(|_ctx, args| {
        let value = args.get("value").expect("value arg");
        let ReflectRef::Map(map) = value.reflect_ref() else {
            return Err(dyn_rt::notebook_runtime::domain::KernelError::Execute(
                "expected an object".to_string(),
            ));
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

fn main() {
    // the converter registry: one root-level `$` entry running the fn handler
    let kernel = FnSource::new().register("to_user", &["value"], to_user());
    let converters = ComposedPathContentsService::new(kernel, dyn_rt::rust_fn::FnKernel::new());
    converters
        .register_ref(
            "root_user",
            "$",
            fn_ref("to_user", entity_map! {}),
            SetMode::FailIfExists,
        )
        .expect("register_ref");
    let validators =
        ComposedPathContentsService::new(FnSource::new(), dyn_rt::rust_fn::FnKernel::new());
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
        // step 1: text -> reflect-able value. native = false normalizes every
        // format into serde_json::Value (via the serde-json adapter in
        // dyn-rt-reflect) so all formats share one tree shape
        let parsed: Box<dyn Reflect> = match format {
            "json" => from_json_str(text),
            "yaml" => from_yaml_str(text, false),
            "toml" => from_toml_str(text, false),
            _ => unreachable!(),
        }
        .expect("parse");

        // step 2: registry-driven conversion into the typed target (the `$`
        // entry runs at the root concrete path)
        let root = dyn_rt::jsonpath::parse("$");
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

    // native = true keeps the format's own tree (here toml::Value via the
    // serde-toml adapter), so a TOML datetime stays a real datetime instead
    // of toml's opaque marker map in the normalized json tree
    let native = from_toml_str("when = 1979-05-27\n", true).expect("parse native");
    let when = dyn_rt::reflect::as_map(native.as_ref())
        .and_then(|map| map.reflect_get(&box_reflect("when".to_string())))
        .expect("key when")
        .reflect_clone();
    println!(
        "toml native tree: 'when' parses as '{}'",
        when.reflect_type_name()
    );
    assert_eq!(when.reflect_type_name(), "datetime");
}
