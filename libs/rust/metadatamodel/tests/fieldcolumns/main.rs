//! Data-driven suites for the metadatamodel `fieldcolumns` subdomain
//! (ADR 0004/0009): src/fieldcolumns/{domain,application}.rs — extraction
//! of model fields as flat 2D columns, skip, and reposition.

use dyn_rt_metadatamodel::core::application::assign_depths;
use dyn_rt_metadatamodel::core::application::{fields_of_mut, props_of_mut, set_prop};
use dyn_rt_metadatamodel::core::domain::{FIELDS_KEY, MetadataModel, props};
use dyn_rt_metadatamodel::fieldcolumns::{ColumnFields, ExtractOptions, PropMatch, extract};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Stamps the mandatory `group:depth` record (enforced at subdomain entry points).
fn stamped(mut model: MetadataModel) -> MetadataModel {
    assign_depths(&mut model).expect("assign_depths");
    model
}

// ---------------------------------------------------------------------------
// sample model
// ---------------------------------------------------------------------------

/// The props map of a plain field.
fn field_props(path_key: &str, name: &str, data_type: &str) -> EntityMap {
    entity_map! {
        props::GROUP_PATH_KEY => path_key.to_string(),
        props::GROUP_NAME => name.to_string(),
        props::FIELD_DATA_TYPE => data_type.to_string(),
    }
}

/// A field entry: an array whose first element is the props map.
fn field(path_key: &str, name: &str, data_type: &str) -> Vec<EntityMap> {
    vec![field_props(path_key, name, data_type)]
}

/// Root group with read order [SourceId, Bio, Skills, Site, Geo]:
/// - SourceId: plain field
/// - Bio: plain field with view:column_position before SourceId
/// - Skills: field with 2 separate columns (header format "skill [*]")
/// - Site: nested group with fields Country, City
/// - Geo: non-nested group expanded into 2 separate columns (Lat, Lng)
fn sample_model() -> MetadataModel {
    let source_id = field("$['group:fields'][*]['SourceId'][*]", "source id", "Number");

    let mut bio_props = field_props("$['group:fields'][*]['Bio'][*]", "bio", "Boolean");
    bio_props.insert(
        props::VIEW_COLUMN_POSITION,
        box_reflect(entity_map! {
            props::GROUP_PATH_KEY => "$['group:fields'][*]['SourceId'][*]".to_string(),
            props::VIEW_POSITION_BEFORE => true,
        }),
    );
    let bio = vec![bio_props];

    let mut skills_props = field_props("$['group:fields'][*]['Skills'][*]", "skill", "Text");
    skills_props.insert(props::VIEW_VALUES_IN_SEPARATE_COLUMNS, box_reflect(true));
    skills_props.insert(
        props::VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS,
        box_reflect(2i64),
    );
    skills_props.insert(
        props::VIEW_SEPARATE_COLUMNS_HEADER_FORMAT,
        box_reflect("skill [*]".to_string()),
    );
    let skills = vec![skills_props];

    let site = vec![entity_map! {
        props::GROUP_PATH_KEY => "$['group:fields'][*]['Site'][*]".to_string(),
        props::GROUP_NAME => "site".to_string(),
        FIELDS_KEY => vec![entity_map! {
            "Country" => field(
                "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
                "country",
                "Text",
            ),
            "City" => field(
                "$['group:fields'][*]['Site'][*]['group:fields'][*]['City'][*]",
                "city",
                "Text",
            ),
        }],
    }];

    let geo_inner = entity_map! {
        props::GROUP_PATH_KEY => "$['group:fields'][*]['Geo'][*]".to_string(),
        props::GROUP_NAME => "geo".to_string(),
        props::VIEW_VALUES_IN_SEPARATE_COLUMNS => true,
        props::VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS => 2i64,
        FIELDS_KEY => vec![entity_map! {
            "Lat" => field(
                "$['group:fields'][*]['Geo'][*]['group:fields'][*]['Lat'][*]",
                "lat",
                "Number",
            ),
            "Lng" => field(
                "$['group:fields'][*]['Geo'][*]['group:fields'][*]['Lng'][*]",
                "lng",
                "Number",
            ),
        }],
    };
    let geo = vec![geo_inner];

    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        props::GROUP_NAME => "root".to_string(),
        props::GROUP_READ_ORDER_OF_FIELDS => vec![
            "SourceId".to_string(),
            "Bio".to_string(),
            "Skills".to_string(),
            "Site".to_string(),
            "Geo".to_string(),
        ],
        FIELDS_KEY => vec![entity_map! {
            "SourceId" => source_id,
            "Bio" => bio,
            "Skills" => skills,
            "Site" => site,
            "Geo" => geo,
        }],
    }
}

// ---------------------------------------------------------------------------
// cases
// ---------------------------------------------------------------------------

enum FieldColumnsOp {
    /// extract and check column keys + names in read order
    Extract {
        expected_keys: Vec<&'static str>,
        expected_names: Vec<&'static str>,
    },
    /// extract, then skip columns whose props match, check remaining keys
    ExtractSkip {
        skip: PropMatch,
        expected_keys: Vec<&'static str>,
    },
    /// extract, then reposition, check the current order of column keys
    ExtractReposition { expected_keys: Vec<&'static str> },
}

struct FieldColumnsCase {
    test_title: Option<String>,
    op: FieldColumnsOp,
}

macro_rules! fc_case {
    ($op:expr $(, test_title = $title:expr)?) => {
        FieldColumnsCase {
            test_title: None $(.or(Some($title.to_string())))?,
            op: $op,
        }
    };
}

fn column_keys(fields: &ColumnFields, order: &[usize]) -> Vec<String> {
    order
        .iter()
        .map(|original| fields.read_order[*original].column_key())
        .collect()
}

fn column_names(fields: &ColumnFields, order: &[usize]) -> Vec<String> {
    order
        .iter()
        .map(|original| {
            fields
                .get_by_index_in_original_read_order(*original)
                .and_then(|f| f.props.get_str(props::GROUP_NAME))
                .unwrap_or("<missing>")
                .to_string()
        })
        .collect()
}

#[test]
fn fieldcolumns_cases() {
    let test_data: Vec<FieldColumnsCase> = vec![
        fc_case!(
            FieldColumnsOp::Extract {
                expected_keys: vec![
                    "$['group:fields'][*]['SourceId'][*]",
                    "$['group:fields'][*]['Bio'][*]",
                    "$['group:fields'][*]['Skills'][*][0]",
                    "$['group:fields'][*]['Skills'][*][1]",
                    "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
                    "$['group:fields'][*]['Site'][*]['group:fields'][*]['City'][*]",
                    "$['group:fields'][*]['Geo'][*][0].Lat",
                    "$['group:fields'][*]['Geo'][*][0].Lng",
                    "$['group:fields'][*]['Geo'][*][1].Lat",
                    "$['group:fields'][*]['Geo'][*][1].Lng",
                ],
                expected_names: vec![
                    "source id",
                    "bio",
                    "skill 1",
                    "skill 2",
                    "country",
                    "city",
                    "lat 1",
                    "lng 1",
                    "lat 2",
                    "lng 2",
                ],
            },
            test_title =
                "extract: plain fields, separate-column field, nested group, group-as-columns"
        ),
        fc_case!(
            FieldColumnsOp::ExtractSkip {
                skip: PropMatch {
                    entries: vec![(
                        props::GROUP_NAME.to_string(),
                        box_reflect("bio".to_string()),
                    )],
                },
                expected_keys: vec![
                    "$['group:fields'][*]['SourceId'][*]",
                    "$['group:fields'][*]['Skills'][*][0]",
                    "$['group:fields'][*]['Skills'][*][1]",
                    "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
                    "$['group:fields'][*]['Site'][*]['group:fields'][*]['City'][*]",
                    "$['group:fields'][*]['Geo'][*][0].Lat",
                    "$['group:fields'][*]['Geo'][*][0].Lng",
                    "$['group:fields'][*]['Geo'][*][1].Lat",
                    "$['group:fields'][*]['Geo'][*][1].Lng",
                ],
            },
            test_title = "skip removes matching columns from the current read order"
        ),
        fc_case!(
            FieldColumnsOp::ExtractReposition {
                expected_keys: vec![
                    "$['group:fields'][*]['Bio'][*]",
                    "$['group:fields'][*]['SourceId'][*]",
                    "$['group:fields'][*]['Skills'][*][0]",
                    "$['group:fields'][*]['Skills'][*][1]",
                    "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
                    "$['group:fields'][*]['Site'][*]['group:fields'][*]['City'][*]",
                    "$['group:fields'][*]['Geo'][*][0].Lat",
                    "$['group:fields'][*]['Geo'][*][0].Lng",
                    "$['group:fields'][*]['Geo'][*][1].Lat",
                    "$['group:fields'][*]['Geo'][*][1].Lng",
                ],
            },
            test_title = "view:column_position with position_before moves bio before source id"
        ),
    ];

    let mut report = TestReport::new(
        "fieldcolumns_cases",
        "fieldcolumns extraction / skip / reposition (src/fieldcolumns)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let model = stamped(sample_model());
        let options = ExtractOptions::default();
        let result = extract(&model, &options);
        let mut fields = match result {
            Ok(fields) => fields,
            Err(err) => {
                report.fail_case(format!("unexpected error: {err}"));
                continue;
            }
        };
        match &case.op {
            FieldColumnsOp::Extract {
                expected_keys,
                expected_names,
            } => {
                let keys = column_keys(&fields, &fields.current.clone());
                if keys
                    != expected_keys
                        .iter()
                        .map(|s| s.to_string())
                        .collect::<Vec<_>>()
                {
                    report.fail_case(format!("keys: expected {expected_keys:?}, got {keys:?}"));
                }
                let names = column_names(&fields, &fields.current.clone());
                if names
                    != expected_names
                        .iter()
                        .map(|s| s.to_string())
                        .collect::<Vec<_>>()
                {
                    report.fail_case(format!("names: expected {expected_names:?}, got {names:?}"));
                }
            }
            FieldColumnsOp::ExtractSkip {
                skip,
                expected_keys,
            } => {
                fields.skip(Some(skip), None);
                let order = fields.current_read_order();
                let keys = column_keys(&fields, &order);
                if keys
                    != expected_keys
                        .iter()
                        .map(|s| s.to_string())
                        .collect::<Vec<_>>()
                {
                    report.fail_case(format!("keys: expected {expected_keys:?}, got {keys:?}"));
                }
            }
            FieldColumnsOp::ExtractReposition { expected_keys } => {
                fields.reposition();
                fields.update_index_in_repositioned();
                let keys = column_keys(&fields, &fields.current.clone());
                if keys
                    != expected_keys
                        .iter()
                        .map(|s| s.to_string())
                        .collect::<Vec<_>>()
                {
                    report.fail_case(format!("keys: expected {expected_keys:?}, got {keys:?}"));
                }
            }
        }
    }
    report.finish();
}

/// The mandatory `group:depth` record is enforced at entry points: `extract`
/// rejects a model without it (or with a wrong depth).
#[test]
fn extract_enforces_group_depth() {
    let mut report = TestReport::new(
        "extract_enforces_group_depth",
        "Entry-point enforcement of the mandatory group:depth record (src/fieldcolumns extract).",
    );

    report.begin_case(new_test_title!(None::<String>));
    let unstamped = sample_model();
    let result = extract(&unstamped, &ExtractOptions::default());
    match result {
        Err(err) if err.to_string().contains("missing mandatory") => {
            report.pass(new_test_title!(None::<String>))
        }
        other => report.fail_case(format!("expected missing-mandatory error, got {other:?}")),
    }

    report.begin_case(new_test_title!(None::<String>));
    let mut wrong = stamped(sample_model());
    set_prop(&mut wrong, props::GROUP_DEPTH, box_reflect(7i64));
    let result = extract(&wrong, &ExtractOptions::default());
    match result {
        Err(err) if err.to_string().contains("expected 0") => {
            report.pass(new_test_title!(None::<String>))
        }
        other => report.fail_case(format!("expected wrong-depth error, got {other:?}")),
    }

    report.begin_case(new_test_title!(None::<String>));
    // a short data-path form is NOT a valid stored group:path_key template
    let mut short_key = stamped(sample_model());
    if let Ok(fields) = fields_of_mut(&mut short_key)
        && let Some(entry) = fields.get_mut("SourceId")
        && let Ok(props) = props_of_mut(entry)
    {
        set_prop(
            &mut *props,
            props::GROUP_PATH_KEY,
            box_reflect("$.SourceId[*]".to_string()),
        );
    }
    let result = extract(&short_key, &ExtractOptions::default());
    match result {
        Err(err)
            if err
                .to_string()
                .contains("not the canonical structural template") =>
        {
            report.pass(new_test_title!(None::<String>))
        }
        other => report.fail_case(format!("expected canonical-template error, got {other:?}")),
    }

    report.finish();
}
