//! Data-driven suites for the metadatamodel `unflattener` subdomain
//! (ADR 0004/0009): src/unflattener/{domain,application}.rs — converting a
//! 2D table back into a nested collection (port of
//! go-metadatamodel/unflattener's unflatten_test.go), incl.
//! cardinality-aware writes (single-cardinality unwrap, multi-value error /
//! take-first) and a flatten->unflatten round-trip.

use dyn_rt_manipulation::application::{DynObject, are_equal};
use dyn_rt_metadatamodel::core::application::assign_depths;
use dyn_rt_metadatamodel::core::domain::{FIELDS_KEY, MetadataModel, props};
use dyn_rt_metadatamodel::fieldcolumns::{ExtractOptions, extract};
use dyn_rt_metadatamodel::flattener::{FlattenedTable, Flattener};
use dyn_rt_metadatamodel::rows::{RowTable, from_2d};
use dyn_rt_metadatamodel::unflattener::{SingleCellMode, Unflattener};
use dyn_rt_reflect::{EntityMap, Reflect, ReflectStruct, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Stamps the mandatory `group:depth` record (enforced at subdomain entry points).
fn stamped(mut model: MetadataModel) -> MetadataModel {
    assign_depths(&mut model).expect("assign_depths");
    model
}

/// Converts a positional case table into a row-map table, keyed by the
/// model's extracted column RowKeys in (repositioned) read order.
fn as_row_table(model: &MetadataModel, table: &FlattenedTable) -> RowTable {
    let mut column_fields = extract(model, &ExtractOptions::default()).expect("extract");
    column_fields.reposition();
    let columns: Vec<String> = column_fields
        .columns()
        .iter()
        .map(|position| position.row_key.clone())
        .collect();
    from_2d(&columns, table).expect("from_2d")
}

// ---------------------------------------------------------------------------
// destination shapes (same as the flattener suite's source shapes)
// ---------------------------------------------------------------------------

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct UserRow {
    #[reflect(rename = "ID")]
    pub id: Vec<i64>,
    #[reflect(rename = "Name")]
    pub name: Vec<String>,
    #[reflect(rename = "Email")]
    pub email: Vec<String>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct AddressRow {
    #[reflect(rename = "Street")]
    pub street: Vec<String>,
    #[reflect(rename = "City")]
    pub city: Vec<String>,
    #[reflect(rename = "ZipCode")]
    pub zip: Vec<String>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct ProfileRow {
    #[reflect(rename = "Name")]
    pub name: Vec<String>,
    #[reflect(rename = "Age")]
    pub age: Vec<i64>,
    #[reflect(rename = "Address")]
    pub address: Vec<AddressRow>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct EmployeeRow {
    #[reflect(rename = "ID")]
    pub id: Vec<i64>,
    #[reflect(rename = "Skills")]
    pub skills: Vec<String>,
    #[reflect(rename = "Profile")]
    pub profile: Vec<ProfileRow>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct UserWithBio {
    #[reflect(rename = "ID")]
    pub id: Vec<i64>,
    #[reflect(rename = "Bio")]
    pub bio: bool,
}

// ---------------------------------------------------------------------------
// sample models (same shapes as the flattener suite)
// ---------------------------------------------------------------------------

/// A field/group entry in the model: an array whose first element is the
/// props entity map.
fn fld(path_key: &str, name: &str, data_type: &str) -> Vec<EntityMap> {
    vec![entity_map! {
        props::GROUP_PATH_KEY => path_key.to_string(),
        props::GROUP_NAME => name.to_string(),
        props::FIELD_DATA_TYPE => data_type.to_string(),
    }]
}

fn fld_primary(path_key: &str, name: &str, data_type: &str) -> Vec<EntityMap> {
    vec![entity_map! {
        props::GROUP_PATH_KEY => path_key.to_string(),
        props::GROUP_NAME => name.to_string(),
        props::FIELD_DATA_TYPE => data_type.to_string(),
        props::GROUP_IS_PRIMARY_KEY => true,
    }]
}

fn fld_single(path_key: &str, name: &str, data_type: &str) -> Vec<EntityMap> {
    vec![entity_map! {
        props::GROUP_PATH_KEY => path_key.to_string(),
        props::GROUP_NAME => name.to_string(),
        props::FIELD_DATA_TYPE => data_type.to_string(),
        props::FIELD_CARDINALITY => "single".to_string(),
    }]
}

/// The `group:fields[0]` map: field-name → field/group entry.
fn fields_map(fields: Vec<(&str, Vec<EntityMap>)>) -> EntityMap {
    let mut map = EntityMap::new();
    for (key, entry) in fields {
        map.insert(key, box_reflect(entry));
    }
    map
}

fn grp(path_key: &str, name: &str, fields: Vec<(&str, Vec<EntityMap>)>) -> Vec<EntityMap> {
    vec![entity_map! {
        props::GROUP_PATH_KEY => path_key.to_string(),
        props::GROUP_NAME => name.to_string(),
        FIELDS_KEY => vec![fields_map(fields)],
    }]
}

fn user_model() -> MetadataModel {
    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        props::GROUP_NAME => "User".to_string(),
        FIELDS_KEY => vec![fields_map(vec![
            ("ID", fld_primary("$['group:fields'][*]['ID'][*]", "ID", "Number")),
            ("Name", fld("$['group:fields'][*]['Name'][*]", "Name", "Text")),
            ("Email", fld("$['group:fields'][*]['Email'][*]", "Email", "Text")),
        ])],
    }
}

fn employee_model() -> MetadataModel {
    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        props::GROUP_NAME => "Employee".to_string(),
        FIELDS_KEY => vec![fields_map(vec![
            ("ID", fld_primary("$['group:fields'][*]['ID'][*]", "ID", "Number")),
            (
                "Profile",
                grp(
                    "$['group:fields'][*]['Profile'][*]",
                    "Profile",
                    vec![
                        (
                            "Name",
                            fld(
                                "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Name'][*]",
                                "Name",
                                "Text",
                            ),
                        ),
                        (
                            "Age",
                            fld(
                                "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]",
                                "Age",
                                "Number",
                            ),
                        ),
                        (
                            "Address",
                            grp(
                                "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]",
                                "Address",
                                vec![
                                    (
                                        "Street",
                                        fld(
                                            "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['Street'][*]",
                                            "Street",
                                            "Text",
                                        ),
                                    ),
                                    (
                                        "City",
                                        fld(
                                            "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]",
                                            "City",
                                            "Text",
                                        ),
                                    ),
                                    (
                                        "ZipCode",
                                        fld(
                                            "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['ZipCode'][*]",
                                            "ZipCode",
                                            "Text",
                                        ),
                                    ),
                                ],
                            ),
                        ),
                    ],
                ),
            ),
            ("Skills", fld("$['group:fields'][*]['Skills'][*]", "Skills", "Text")),
        ])],
    }
}

fn user_bio_model() -> MetadataModel {
    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        props::GROUP_NAME => "User".to_string(),
        FIELDS_KEY => vec![fields_map(vec![
            ("ID", fld_primary("$['group:fields'][*]['ID'][*]", "ID", "Number")),
            ("Bio", fld_single("$['group:fields'][*]['Bio'][*]", "Bio", "Boolean")),
        ])],
    }
}

// ---------------------------------------------------------------------------
// table helpers (cells are boxed reflected values — native types here)
// ---------------------------------------------------------------------------

/// An i64 field's whole value (`Vec<i64>`) as a cell.
fn cells_i(values: Vec<i64>) -> Box<dyn Reflect> {
    Box::new(values)
}

/// A string field's whole value (`Vec<String>`) as a cell.
fn cells_s(values: Vec<&str>) -> Box<dyn Reflect> {
    Box::new(
        values
            .into_iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
    )
}

fn row(cells: Vec<Box<dyn Reflect>>) -> Vec<Box<dyn Reflect>> {
    cells
}

// ---------------------------------------------------------------------------
// cases
// ---------------------------------------------------------------------------

enum UnflattenOp {
    /// unflatten into Vec<UserRow>
    Users {
        table: FlattenedTable,
        expected: Vec<UserRow>,
    },
    /// unflatten into Vec<EmployeeRow>
    Employees {
        table: FlattenedTable,
        expected: Vec<EmployeeRow>,
    },
    /// unflatten into Vec<UserWithBio> (single-cardinality field)
    Bio {
        table: FlattenedTable,
        expected: Option<Vec<UserWithBio>>,
        expect_error: Option<&'static str>,
        mode: SingleCellMode,
    },
}

struct UnflattenCase {
    test_title: Option<String>,
    model: fn() -> MetadataModel,
    op: UnflattenOp,
}

macro_rules! unflatten_case {
    ($model:expr, $op:expr $(, test_title = $title:expr)?) => {
        UnflattenCase {
            test_title: None $(.or(Some($title.to_string())))?,
            model: $model,
            op: $op,
        }
    };
}

#[test]
fn unflatten_cases() {
    let test_data: Vec<UnflattenCase> = vec![
        // go case 1: simple user
        unflatten_case!(
            user_model,
            UnflattenOp::Users {
                table: vec![row(vec![
                    cells_i(vec![101]),
                    cells_s(vec!["Alice"]),
                    cells_s(vec!["alice@example.com"]),
                ])],
                expected: vec![UserRow {
                    id: vec![101],
                    name: vec!["Alice".to_string()],
                    email: vec!["alice@example.com".to_string()],
                }],
            },
            test_title = "simple user table unflattens to a one-element collection (go case 1)"
        ),
        // go case 2-like: nested employee, one row
        unflatten_case!(
            employee_model,
            UnflattenOp::Employees {
                table: vec![row(vec![
                    cells_i(vec![500]),
                    cells_s(vec!["Bob"]),
                    cells_i(vec![30]),
                    cells_s(vec!["123 Tech Ln"]),
                    cells_s(vec!["Silicon Valley"]),
                    cells_s(vec!["94000"]),
                    cells_s(vec!["Go", "Rust"]),
                ])],
                expected: vec![EmployeeRow {
                    id: vec![500],
                    skills: vec!["Go".to_string(), "Rust".to_string()],
                    profile: vec![ProfileRow {
                        name: vec!["Bob".to_string()],
                        age: vec![30],
                        address: vec![AddressRow {
                            street: vec!["123 Tech Ln".to_string()],
                            city: vec!["Silicon Valley".to_string()],
                            zip: vec!["94000".to_string()],
                        }],
                    }],
                }],
            },
            test_title = "nested employee row unflattens into nested groups (go case 2)"
        ),
        // cartesian table: rows merge into instances by signature
        unflatten_case!(
            employee_model,
            UnflattenOp::Employees {
                table: vec![
                    row(vec![
                        cells_i(vec![100]),
                        cells_s(vec!["Dev"]),
                        cells_i(vec![30]),
                        cells_s(vec!["Home St"]),
                        cells_s(vec!["Nairobi"]),
                        cells_s(vec!["00100"]),
                        cells_s(vec!["Go"]),
                    ]),
                    row(vec![
                        cells_i(vec![100]),
                        cells_s(vec!["Dev"]),
                        cells_i(vec![30]),
                        cells_s(vec!["Work Ave"]),
                        cells_s(vec!["Westlands"]),
                        cells_s(vec!["00200"]),
                        cells_s(vec!["Go"]),
                    ]),
                    row(vec![
                        cells_i(vec![200]),
                        cells_s(vec!["Admin"]),
                        cells_i(vec![40]),
                        cells_s(vec!["Office Rd"]),
                        cells_s(vec!["Mombasa"]),
                        cells_s(vec!["80100"]),
                        cells_s(vec!["Management"]),
                    ]),
                    row(vec![
                        cells_i(vec![200]),
                        cells_s(vec!["Consultant"]),
                        cells_i(vec![35]),
                        cells_s(vec!["Remote"]),
                        cells_s(vec!["Eldoret"]),
                        cells_s(vec!["30100"]),
                        cells_s(vec!["Management"]),
                    ]),
                ],
                expected: vec![
                    EmployeeRow {
                        id: vec![100],
                        skills: vec!["Go".to_string()],
                        profile: vec![ProfileRow {
                            name: vec!["Dev".to_string()],
                            age: vec![30],
                            address: vec![
                                AddressRow {
                                    street: vec!["Home St".to_string()],
                                    city: vec!["Nairobi".to_string()],
                                    zip: vec!["00100".to_string()],
                                },
                                AddressRow {
                                    street: vec!["Work Ave".to_string()],
                                    city: vec!["Westlands".to_string()],
                                    zip: vec!["00200".to_string()],
                                },
                            ],
                        }],
                    },
                    EmployeeRow {
                        id: vec![200],
                        skills: vec!["Management".to_string()],
                        profile: vec![
                            ProfileRow {
                                name: vec!["Admin".to_string()],
                                age: vec![40],
                                address: vec![AddressRow {
                                    street: vec!["Office Rd".to_string()],
                                    city: vec!["Mombasa".to_string()],
                                    zip: vec!["80100".to_string()],
                                }],
                            },
                            ProfileRow {
                                name: vec!["Consultant".to_string()],
                                age: vec![35],
                                address: vec![AddressRow {
                                    street: vec!["Remote".to_string()],
                                    city: vec!["Eldoret".to_string()],
                                    zip: vec!["30100".to_string()],
                                }],
                            },
                        ],
                    },
                ],
            },
            test_title =
                "cartesian table merges rows into instances by signature (go case 5 inverse)"
        ),
        // single-cardinality field: cell sequence unwrapped to the scalar
        unflatten_case!(
            user_bio_model,
            UnflattenOp::Bio {
                table: vec![row(vec![cells_i(vec![7]), Box::new(vec![true])])],
                expected: Some(vec![UserWithBio {
                    id: vec![7],
                    bio: true,
                }]),
                expect_error: None,
                mode: SingleCellMode::Error,
            },
            test_title = "single-cardinality field: cell sequence unwrapped to the scalar"
        ),
        // single-cardinality field with >1 values: error in strict mode
        unflatten_case!(
            user_bio_model,
            UnflattenOp::Bio {
                table: vec![row(vec![cells_i(vec![7]), Box::new(vec![true, false])])],
                expected: None,
                expect_error: Some("single-cardinality"),
                mode: SingleCellMode::Error,
            },
            test_title = "single-cardinality field with 2 values errors in strict mode"
        ),
        // same but TakeFirst
        unflatten_case!(
            user_bio_model,
            UnflattenOp::Bio {
                table: vec![row(vec![cells_i(vec![7]), Box::new(vec![true, false])])],
                expected: Some(vec![UserWithBio {
                    id: vec![7],
                    bio: true,
                }]),
                expect_error: None,
                mode: SingleCellMode::TakeFirst,
            },
            test_title = "single-cardinality field with 2 values takes the first in TakeFirst mode"
        ),
    ];

    let mut report = TestReport::new(
        "unflatten_cases",
        "unflattener: 2D table to nested collection (src/unflattener)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let model = stamped((case.model)());
        match &case.op {
            UnflattenOp::Users { table, expected } => {
                let mut dest: Vec<UserRow> = Vec::new();
                let mut unflattener = match Unflattener::new(
                    &model,
                    DynObject::new(&mut dest).with_runtime_opt(None),
                ) {
                    Ok(u) => u,
                    Err(err) => {
                        report.fail_case(format!("new failed: {err}"));
                        continue;
                    }
                };
                match block_on(unflattener.unflatten(&as_row_table(&model, table))) {
                    Ok(()) => {
                        if !are_equal(&dest, expected) {
                            report.fail_case(format!("dest: expected {expected:?}, got {dest:?}"));
                        }
                    }
                    Err(err) => report.fail_case(format!("unflatten failed: {err}")),
                }
            }
            UnflattenOp::Employees { table, expected } => {
                let mut dest: Vec<EmployeeRow> = Vec::new();
                let mut unflattener = match Unflattener::new(
                    &model,
                    DynObject::new(&mut dest).with_runtime_opt(None),
                ) {
                    Ok(u) => u,
                    Err(err) => {
                        report.fail_case(format!("new failed: {err}"));
                        continue;
                    }
                };
                match block_on(unflattener.unflatten(&as_row_table(&model, table))) {
                    Ok(()) => {
                        if !are_equal(&dest, expected) {
                            report.fail_case(format!("dest: expected {expected:?}, got {dest:?}"));
                        }
                    }
                    Err(err) => report.fail_case(format!("unflatten failed: {err}")),
                }
            }
            UnflattenOp::Bio {
                table,
                expected,
                expect_error,
                mode,
            } => {
                let mut dest: Vec<UserWithBio> = Vec::new();
                let mut unflattener = match Unflattener::new(
                    &model,
                    DynObject::new(&mut dest).with_runtime_opt(None),
                ) {
                    Ok(u) => u,
                    Err(err) => {
                        report.fail_case(format!("new failed: {err}"));
                        continue;
                    }
                };
                unflattener.single_cell_mode = *mode;
                match block_on(unflattener.unflatten(&as_row_table(&model, table))) {
                    Ok(()) => match (expected, expect_error) {
                        (Some(expected), None) => {
                            if !are_equal(&dest, expected) {
                                report.fail_case(format!(
                                    "dest: expected {expected:?}, got {dest:?}"
                                ));
                            }
                        }
                        (_, Some(needle)) => report
                            .fail_case(format!("expected error containing {needle:?}, got Ok")),
                        (None, None) => report.fail_case("expected an error but got Ok"),
                    },
                    Err(err) => match expect_error {
                        Some(needle) => {
                            if !err.to_string().contains(needle) {
                                report.fail_case(format!(
                                    "error expected to contain {needle:?}, got {err}"
                                ));
                            }
                        }
                        None => report.fail_case(format!("unexpected error: {err}")),
                    },
                }
            }
        }
    }
    report.finish();
}

/// End-to-end: flatten a Vec<EmployeeRow>, then unflatten the table back and
/// expect the original collection.
#[test]
fn flatten_unflatten_roundtrip_case() {
    let mut report = TestReport::new(
        "flatten_unflatten_roundtrip_case",
        "flatten then unflatten reproduces the source collection (src/flattener + src/unflattener)",
    );
    report.begin_case("cartesian employees round-trip");

    let model = stamped(employee_model());
    let source = vec![
        EmployeeRow {
            id: vec![100],
            skills: vec!["Go".to_string()],
            profile: vec![ProfileRow {
                name: vec!["Dev".to_string()],
                age: vec![30],
                address: vec![
                    AddressRow {
                        street: vec!["Home St".to_string()],
                        city: vec!["Nairobi".to_string()],
                        zip: vec!["00100".to_string()],
                    },
                    AddressRow {
                        street: vec!["Work Ave".to_string()],
                        city: vec!["Westlands".to_string()],
                        zip: vec!["00200".to_string()],
                    },
                ],
            }],
        },
        EmployeeRow {
            id: vec![200],
            skills: vec!["Management".to_string()],
            profile: vec![ProfileRow {
                name: vec!["Admin".to_string()],
                age: vec![40],
                address: vec![AddressRow {
                    street: vec!["Office Rd".to_string()],
                    city: vec!["Mombasa".to_string()],
                    zip: vec!["80100".to_string()],
                }],
            }],
        },
    ];

    let mut flattener = match Flattener::new(&model) {
        Ok(f) => f,
        Err(err) => {
            report.fail_case(format!("flattener new failed: {err}"));
            report.finish();
            return;
        }
    };
    if let Err(err) = block_on(flattener.flatten(&DynObject::read_only(&source))) {
        report.fail_case(format!("flatten failed: {err}"));
        report.finish();
        return;
    }

    let mut dest: Vec<EmployeeRow> = Vec::new();
    let mut unflattener =
        match Unflattener::new(&model, DynObject::new(&mut dest).with_runtime_opt(None)) {
            Ok(u) => u,
            Err(err) => {
                report.fail_case(format!("unflattener new failed: {err}"));
                report.finish();
                return;
            }
        };
    match block_on(unflattener.unflatten(flattener.result())) {
        Ok(()) => {
            if !are_equal(&dest, &source) {
                report.fail_case(format!("round-trip: expected {source:?}, got {dest:?}"));
            }
        }
        Err(err) => report.fail_case(format!("unflatten failed: {err}")),
    }
    report.finish();
}

/// Drive a future to completion with a no-op waker (std-only test helper).
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::pin::Pin;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn clone_raw(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    fn no_op(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone_raw, no_op, no_op, no_op);

    // SAFETY: the vtable functions never dereference the null data pointer.
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match Pin::new(&mut future).poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}
