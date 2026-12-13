//! Data-driven suites for the metadatamodel `core` subdomain (ADR 0004/0009):
//! src/core/domain.rs + src/core/application.rs — property getters, the
//! templated `group:path_key` post-processing (schema path vs data path),
//! and the strict cardinality rule.

use dyn_rt_metadatamodel::core::application::{
    assign_depths, cardinality_of, check_value_cardinality, data_path, data_path_model_aware,
    depth_of, fields_of, name_of, path_key_of, prop, props_of, schema_path, set_prop,
};
use dyn_rt_metadatamodel::core::domain::{Cardinality, FIELDS_KEY, MetadataModel, props};
use dyn_rt_reflect::{Reflect, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// template path cases
// ---------------------------------------------------------------------------

enum TemplateOp {
    SchemaPath {
        indices: Vec<usize>,
    },
    DataPath {
        indices: Vec<usize>,
        cardinality: Cardinality,
    },
}

struct TemplateCase {
    test_title: Option<String>,
    template: &'static str,
    op: TemplateOp,
    expected: Option<String>,
    expect_error: Option<&'static str>,
}

macro_rules! template_case {
    // note: this arm must come first — `expect_error = "..."` also parses as
    // an assignment expression and would be captured by the $expected arm
    ($template:expr, $op:expr, expect_error = $err:expr $(, test_title = $title:expr)?) => {
        TemplateCase {
            test_title: None $(.or(Some($title.to_string())))?,
            template: $template,
            op: $op,
            expected: None,
            expect_error: Some($err),
        }
    };
    ($template:expr, $op:expr, $expected:expr $(, test_title = $title:expr)?) => {
        TemplateCase {
            test_title: None $(.or(Some($title.to_string())))?,
            template: $template,
            op: $op,
            expected: Some($expected.to_string()),
            expect_error: None,
        }
    };
}

#[test]
fn template_cases() {
    let test_data: Vec<TemplateCase> = vec![
        // schema path: every [*] replaced by an index, nothing trimmed
        template_case!(
            "$['group:fields'][*]['Bio'][*]",
            TemplateOp::SchemaPath {
                indices: vec![0, 0]
            },
            "$['group:fields'][0].Bio[0]",
            test_title = "schema path of a field substitutes all wildcards"
        ),
        template_case!(
            "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
            TemplateOp::SchemaPath {
                indices: vec![0, 1, 0, 2]
            },
            "$['group:fields'][0].Site[1]['group:fields'][0].Country[2]",
            test_title = "schema path of a nested group field"
        ),
        // data path, array cardinality: group:fields + its [*] trimmed,
        // remaining [*] indexed
        template_case!(
            "$['group:fields'][*]['Bio'][*]",
            TemplateOp::DataPath {
                indices: vec![2],
                cardinality: Cardinality::Array
            },
            "$.Bio[2]",
            test_title = "data path of an array field trims group:fields and indexes the value"
        ),
        // data path, single cardinality: trailing [*] trimmed, no index
        template_case!(
            "$['group:fields'][*]['Bio'][*]",
            TemplateOp::DataPath {
                indices: vec![],
                cardinality: Cardinality::Single
            },
            "$.Bio",
            test_title = "data path of a single field trims the trailing [*]"
        ),
        template_case!(
            "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
            TemplateOp::DataPath {
                indices: vec![1, 2],
                cardinality: Cardinality::Array
            },
            "$.Site[1].Country[2]",
            test_title = "data path of a nested array field keeps group entry and value indices"
        ),
        template_case!(
            "$",
            TemplateOp::DataPath {
                indices: vec![],
                cardinality: Cardinality::Array
            },
            "$",
            test_title = "root template data path is the root"
        ),
        // go behavior: missing indices default to 0
        template_case!(
            "$['group:fields'][*]['Bio'][*]",
            TemplateOp::SchemaPath { indices: vec![0] },
            "$['group:fields'][0].Bio[0]",
            test_title = "schema path defaults missing indices to 0"
        ),
        template_case!(
            "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
            TemplateOp::DataPath {
                indices: vec![1],
                cardinality: Cardinality::Array
            },
            "$.Site[1].Country[0]",
            test_title = "data path defaults a missing trailing index to 0"
        ),
    ];

    let mut report = TestReport::new(
        "template_cases",
        "group:path_key template post-processing: schema_path / data_path (src/core/application.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let result = match &case.op {
            TemplateOp::SchemaPath { indices } => schema_path(case.template, indices),
            TemplateOp::DataPath {
                indices,
                cardinality,
            } => data_path(case.template, indices, *cardinality),
        };
        match (&case.expect_error, result) {
            (Some(fragment), Err(err)) => {
                if !err.to_string().contains(fragment) {
                    report.fail_case(format!("expected error containing {fragment:?}, got {err}"));
                }
            }
            (Some(fragment), Ok(got)) => {
                report.fail_case(format!(
                    "expected error containing {fragment:?}, got {got:?}"
                ));
            }
            (None, Err(err)) => report.fail_case(format!("unexpected error: {err}")),
            (None, Ok(got)) => {
                if Some(&got) != case.expected.as_ref() {
                    report.fail_case(format!(
                        "template {} || expected {:?}, got {:?}",
                        case.template, case.expected, got
                    ));
                }
            }
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// model property cases
// ---------------------------------------------------------------------------

/// A small metadata model: root group with fields SourceId (single) and
/// Bio (array, default), and a nested group Site with field Country.
fn sample_model() -> MetadataModel {
    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        props::GROUP_NAME => "Vector Data".to_string(),
        FIELDS_KEY => vec![entity_map! {
            "SourceId" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['SourceId'][*]".to_string(),
                props::GROUP_NAME => "source id".to_string(),
                props::FIELD_DATA_TYPE => "Number".to_string(),
                props::FIELD_CARDINALITY => "single".to_string(),
            }],
            "Bio" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['Bio'][*]".to_string(),
                props::FIELD_DATA_TYPE => "Boolean".to_string(),
            }],
            "Site" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['Site'][*]".to_string(),
                props::GROUP_CARDINALITY => "array".to_string(),
                FIELDS_KEY => vec![entity_map! {
                    "Country" => vec![entity_map! {
                        props::GROUP_PATH_KEY => "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]".to_string(),
                        props::FIELD_DATA_TYPE => "Text".to_string(),
                    }],
                }],
            }],
        }],
    }
}

enum ModelOp {
    PathKeyOf {
        expected: &'static str,
    },
    NameOf {
        default: &'static str,
        expected: String,
    },
    FieldsContain {
        field: &'static str,
    },
    PropsDataType {
        field: &'static str,
        expected: &'static str,
    },
    CardinalityOf {
        field: &'static str,
        expected: Cardinality,
    },
    CheckCardinality {
        value: Box<dyn Reflect>,
        cardinality: Cardinality,
        expect_error: Option<&'static str>,
    },
}

struct ModelCase {
    test_title: Option<String>,
    op: ModelOp,
}

macro_rules! model_case {
    ($op:expr $(, test_title = $title:expr)?) => {
        ModelCase {
            test_title: None $(.or(Some($title.to_string())))?,
            op: $op,
        }
    };
}

#[test]
fn model_cases() {
    let test_data: Vec<ModelCase> = vec![
        model_case!(
            ModelOp::PathKeyOf { expected: "$" },
            test_title = "root group path key"
        ),
        model_case!(
            ModelOp::NameOf {
                default: "",
                expected: "Vector Data".to_string()
            },
            test_title = "name from group:name"
        ),
        model_case!(
            ModelOp::FieldsContain { field: "Site" },
            test_title = "fields_of exposes the nested group"
        ),
        model_case!(
            ModelOp::PropsDataType {
                field: "SourceId",
                expected: "Number"
            },
            test_title = "props_of unwraps the field props array"
        ),
        model_case!(
            ModelOp::CardinalityOf {
                field: "SourceId",
                expected: Cardinality::Single
            },
            test_title = "explicit single cardinality"
        ),
        model_case!(
            ModelOp::CardinalityOf {
                field: "Bio",
                expected: Cardinality::Array
            },
            test_title = "cardinality defaults to array"
        ),
        model_case!(
            ModelOp::CheckCardinality {
                value: Box::new(vec![1i64]),
                cardinality: Cardinality::Array,
                expect_error: None,
            },
            test_title = "array value satisfies array cardinality"
        ),
        model_case!(
            ModelOp::CheckCardinality {
                value: Box::new(1i64),
                cardinality: Cardinality::Array,
                expect_error: Some("cardinality violation"),
            },
            test_title = "single value violates array cardinality (strict)"
        ),
        model_case!(
            ModelOp::CheckCardinality {
                value: Box::new(vec![1i64]),
                cardinality: Cardinality::Single,
                expect_error: Some("cardinality violation"),
            },
            test_title = "array value violates single cardinality (strict)"
        ),
        model_case!(
            ModelOp::CheckCardinality {
                value: Box::new("text".to_string()),
                cardinality: Cardinality::Single,
                expect_error: None,
            },
            test_title = "single value satisfies single cardinality"
        ),
    ];

    let mut report = TestReport::new(
        "model_cases",
        "model property getters + strict cardinality (src/core/application.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let model = sample_model();
        match &case.op {
            ModelOp::PathKeyOf { expected } => match path_key_of(&model) {
                Ok(got) if got == *expected => {}
                Ok(got) => report.fail_case(format!("expected {expected:?}, got {got:?}")),
                Err(err) => report.fail_case(format!("unexpected error: {err}")),
            },
            ModelOp::NameOf { default, expected } => {
                let got = name_of(&model, default);
                if got != *expected {
                    report.fail_case(format!("expected {expected:?}, got {got:?}"));
                }
            }
            ModelOp::FieldsContain { field } => {
                let fields = fields_of(&model).expect("fields_of");
                if prop(fields, field).is_none() {
                    report.fail_case(format!("fields object has no {field:?} entry"));
                }
            }
            ModelOp::PropsDataType { field, expected } => {
                let fields = fields_of(&model).expect("fields_of");
                let entry = prop(fields, field).expect("field entry");
                let props = props_of(entry).expect("props_of");
                let got =
                    prop(props, props::FIELD_DATA_TYPE).and_then(|v| v.reflect_scalar_string());
                if got.as_deref() != Some(*expected) {
                    report.fail_case(format!("expected {expected:?}, got {got:?}"));
                }
            }
            ModelOp::CardinalityOf { field, expected } => {
                let fields = fields_of(&model).expect("fields_of");
                let entry = prop(fields, field).expect("field entry");
                let props = props_of(entry).expect("props_of");
                let got = cardinality_of(props);
                if got != *expected {
                    report.fail_case(format!("expected {expected:?}, got {got:?}"));
                }
            }
            ModelOp::CheckCardinality {
                value,
                cardinality,
                expect_error,
            } => {
                let result = check_value_cardinality(value.as_ref(), *cardinality);
                match (expect_error, result) {
                    (Some(fragment), Err(err)) => {
                        if !err.to_string().contains(fragment) {
                            report.fail_case(format!(
                                "expected error containing {fragment:?}, got {err}"
                            ));
                        }
                    }
                    (Some(fragment), Ok(())) => {
                        report.fail_case(format!("expected error containing {fragment:?}, got Ok"));
                    }
                    (None, Err(err)) => report.fail_case(format!("unexpected error: {err}")),
                    (None, Ok(())) => {}
                }
            }
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// group:depth cases (mandatory tree-depth record, root = 0)
// ---------------------------------------------------------------------------

/// A nested model: root with a leaf field `Name` and a nested group
/// `Details` containing `Bio`.
fn depth_model() -> MetadataModel {
    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        FIELDS_KEY => vec![entity_map! {
            "Name" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['Name'][*]".to_string(),
            }],
            "Details" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]".to_string(),
                FIELDS_KEY => vec![entity_map! {
                    "Bio" => vec![entity_map! {
                        props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]['group:fields'][*]['Bio'][*]".to_string(),
                    }],
                }],
            }],
        }],
    }
}

fn collect_depths(group: &MetadataModel, path: &str, out: &mut Vec<(String, i64)>) {
    out.push((path.to_string(), depth_of(group).unwrap_or(-1)));
    if let Ok(fields) = fields_of(group) {
        for (key, entry) in fields.iter() {
            if let Ok(field_props) = props_of(entry) {
                collect_depths(field_props, &format!("{path}.{key}"), out);
            }
        }
    }
}

fn render_depths(model: &MetadataModel) -> String {
    let mut out = Vec::new();
    collect_depths(model, "$", &mut out);
    out.iter()
        .map(|(path, depth)| format!("{path}={depth}"))
        .collect::<Vec<_>>()
        .join(",")
}

struct DepthCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
    expected: Result<String, &'static str>,
}

macro_rules! depth_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        DepthCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn depth_cases() {
    let test_data: Vec<DepthCase> = vec![
        depth_case!(
            || {
                let mut model = depth_model();
                assign_depths(&mut model).map_err(|e| e.to_string())?;
                Ok(render_depths(&model))
            },
            Ok("$=0,$.Name=1,$.Details=1,$.Details.Bio=2".to_string()),
            test_title = "assign_depths stamps group:depth on every group/field, root = 0"
        ),
        depth_case!(
            || {
                let mut model = depth_model();
                assign_depths(&mut model).map_err(|e| e.to_string())?;
                depth_of(&model)
                    .map(|d| d.to_string())
                    .map_err(|e| e.to_string())
            },
            Ok("0".to_string()),
            test_title = "depth_of reads the stamped root depth"
        ),
        depth_case!(
            || depth_of(&depth_model())
                .map(|d| d.to_string())
                .map_err(|e| e.to_string()),
            Err("missing property"),
            test_title = "depth_of is mandatory: a missing group:depth is an error"
        ),
        depth_case!(
            || {
                let mut model = depth_model();
                set_prop(&mut model, props::GROUP_DEPTH, box_reflect(99i64));
                assign_depths(&mut model).map_err(|e| e.to_string())?;
                Ok(render_depths(&model))
            },
            Ok("$=0,$.Name=1,$.Details=1,$.Details.Bio=2".to_string()),
            test_title = "assign_depths overwrites stale depth values"
        ),
        depth_case!(
            || {
                let mut model = depth_model();
                set_prop(
                    &mut model,
                    props::GROUP_DEPTH,
                    box_reflect("deep".to_string()),
                );
                depth_of(&model)
                    .map(|d| d.to_string())
                    .map_err(|e| e.to_string())
            },
            Err("invalid metadata model"),
            test_title = "depth_of rejects a non-integer group:depth"
        ),
    ];

    let mut report = TestReport::new(
        "depth_cases",
        "Suite for src/core/application.rs: the mandatory group:depth tree-depth record (assign_depths/depth_of).",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let got = (case.run)();
        match (&case.expected, &got) {
            (Ok(want), Ok(got)) => {
                if want == got {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!("expected {want:?}, got {got:?}"));
                }
            }
            (Err(fragment), Err(message)) => {
                if message.contains(fragment) {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!(
                        "expected error containing {fragment:?}, got {message}"
                    ));
                }
            }
            _ => report.fail_case(format!("expected {:?}, got {:?}", case.expected, got)),
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// canonical template -> schema path (DynObject into the model) vs data path
// ---------------------------------------------------------------------------

/// Root with a single-cardinality group `Profile` holding a single field
/// `Age` — all path keys canonical (trailing [*] kept even for single).
fn single_nested_model(age_cardinality: &str) -> MetadataModel {
    let mut model = entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        FIELDS_KEY => vec![entity_map! {
            "Profile" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['Profile'][*]".to_string(),
                props::GROUP_CARDINALITY => "single".to_string(),
                FIELDS_KEY => vec![entity_map! {
                    "Age" => vec![entity_map! {
                        props::GROUP_PATH_KEY => "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]".to_string(),
                        props::FIELD_CARDINALITY => age_cardinality.to_string(),
                    }],
                }],
            }],
        }],
    };
    assign_depths(&mut model).unwrap();
    model
}

const AGE_TEMPLATE: &str = "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]";

struct PathCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
    expected: String,
}

macro_rules! path_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        PathCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected.to_string(),
        }
    };
}

#[test]
fn canonical_template_schema_vs_data_paths() {
    let test_data: Vec<PathCase> = vec![
        path_case!(
            || schema_path(AGE_TEMPLATE, &[3]).map_err(|e| e.to_string()),
            "$['group:fields'][3].Profile[0]['group:fields'][0].Age[0]",
            test_title = "schema_path substitutes every [*] — the DynObject path to the field's props in the model itself"
        ),
        path_case!(
            || {
                let model = single_nested_model("single");
                data_path_model_aware(AGE_TEMPLATE, &model, &[], false).map_err(|e| e.to_string())
            },
            "$.Profile.Age",
            test_title = "model-aware data path: single nodes' [*] become plain member access (.)"
        ),
        path_case!(
            || {
                let model = single_nested_model("array");
                data_path_model_aware(AGE_TEMPLATE, &model, &[4], true).map_err(|e| e.to_string())
            },
            "$.Profile.Age[4]",
            test_title =
                "model-aware data path: array leaf's [*] is indexed, single group's [*] dropped"
        ),
        path_case!(
            || {
                let model = single_nested_model("array");
                data_path_model_aware(AGE_TEMPLATE, &model, &[4], false).map_err(|e| e.to_string())
            },
            "$.Profile.Age",
            test_title = "index_last_wildcard=false reads the whole leaf value (flattener/unflattener cell reads)"
        ),
    ];

    let mut report = TestReport::new(
        "canonical_template_schema_vs_data_paths",
        "Suite for src/core/application.rs: canonical group:path_key templates — schema_path (model props via DynObject) vs data_path_model_aware (data).",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        match (case.run)() {
            Ok(got) => {
                if got == case.expected {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!("expected {:?}, got {got:?}", case.expected));
                }
            }
            Err(err) => report.fail_case(format!("unexpected error: {err}")),
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// validate_model: canonical bracket-form path keys + mandatory depth
// ---------------------------------------------------------------------------

/// A model whose field key has a space — valid because the canonical template
/// uses the bracket form: `$['group:fields'][*]['First Name'][*]`.
fn odd_key_model(dot_form: bool) -> MetadataModel {
    let key_template = if dot_form {
        "$['group:fields'][*].First Name[*]".to_string()
    } else {
        "$['group:fields'][*]['First Name'][*]".to_string()
    };
    let mut model = entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        FIELDS_KEY => vec![entity_map! {
            "First Name" => vec![entity_map! {
                props::GROUP_PATH_KEY => key_template,
            }],
        }],
    };
    assign_depths(&mut model).unwrap();
    model
}

struct ValidateCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
    expected: Result<String, &'static str>,
}

macro_rules! validate_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        ValidateCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn validate_model_cases() {
    let test_data: Vec<ValidateCase> = vec![
        validate_case!(
            || {
                dyn_rt_metadatamodel::core::application::validate_model(&odd_key_model(false))
                    .map(|_| "ok".to_string())
                    .map_err(|e| e.to_string())
            },
            Ok("ok".to_string()),
            test_title = "bracket-form name segments allow keys of any shape (e.g. 'First Name')"
        ),
        validate_case!(
            || {
                dyn_rt_metadatamodel::core::application::validate_model(&odd_key_model(true))
                    .map(|_| "ok".to_string())
                    .map_err(|e| e.to_string())
            },
            Err("not the canonical structural template"),
            test_title = "dot-form name segments are rejected (not canonical)"
        ),
        validate_case!(
            || {
                let mut model = odd_key_model(false);
                model.remove(props::GROUP_DEPTH);
                dyn_rt_metadatamodel::core::application::validate_model(&model)
                    .map(|_| "ok".to_string())
                    .map_err(|e| e.to_string())
            },
            Err("missing mandatory"),
            test_title = "missing group:depth is rejected at the gate"
        ),
    ];

    let mut report = TestReport::new(
        "validate_model_cases",
        "Suite for src/core/application.rs validate_model: canonical bracket-form group:path_key + mandatory group:depth.",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let got = (case.run)();
        match (&case.expected, &got) {
            (Ok(want), Ok(got)) => {
                if want == got {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!("expected {want:?}, got {got:?}"));
                }
            }
            (Err(fragment), Err(message)) => {
                if message.contains(fragment) {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!(
                        "expected error containing {fragment:?}, got {message}"
                    ));
                }
            }
            _ => report.fail_case(format!("expected {:?}, got {:?}", case.expected, got)),
        }
    }
    report.finish();
}
