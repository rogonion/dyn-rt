//! Data-driven suites for the metadatamodel `flattener` subdomain
//! (ADR 0004/0009): src/flattener/{domain,application}.rs — converting
//! nested objects/collections into a 2D table (port of
//! go-metadatamodel/flattener's flatten_test.go), incl. single-cardinality
//! fields/groups and WriteToDestination.

use dyn_rt_manipulation::application::{DynObject, are_equal};
use dyn_rt_metadatamodel::core::application::assign_depths;
use dyn_rt_metadatamodel::core::domain::{FIELDS_KEY, MetadataModel, props};
use dyn_rt_metadatamodel::flattener::{FlattenedTable, Flattener};
use dyn_rt_metadatamodel::groupindex::render_stable_string;
use dyn_rt_reflect::{EntityMap, Reflect, ReflectStruct, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Stamps the mandatory `group:depth` record (enforced at subdomain entry points).
fn stamped(mut model: MetadataModel) -> MetadataModel {
    assign_depths(&mut model).expect("assign_depths");
    model
}
use serde_json::json;

// ---------------------------------------------------------------------------
// source data shapes (go's testdata.User/Product/Employee with slice fields)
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
pub struct ProductRow {
    #[reflect(rename = "ID")]
    pub id: Vec<i64>,
    #[reflect(rename = "Name")]
    pub name: Vec<String>,
    #[reflect(rename = "Price")]
    pub price: Vec<f64>,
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

/// Employee whose Profile group is a single object (group:cardinality single).
#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct EmployeeSingleProfile {
    #[reflect(rename = "ID")]
    pub id: Vec<i64>,
    #[reflect(rename = "Profile")]
    pub profile: ProfileRow,
}

/// User with a single-cardinality scalar field Bio.
#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
pub struct UserWithBio {
    #[reflect(rename = "ID")]
    pub id: Vec<i64>,
    #[reflect(rename = "Bio")]
    pub bio: bool,
}

// ---------------------------------------------------------------------------
// sample models (section:key props, fields-as-arrays, [*] templates)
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

fn grp_single(path_key: &str, name: &str, fields: Vec<(&str, Vec<EntityMap>)>) -> Vec<EntityMap> {
    vec![entity_map! {
        props::GROUP_PATH_KEY => path_key.to_string(),
        props::GROUP_NAME => name.to_string(),
        props::GROUP_CARDINALITY => "single".to_string(),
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

fn product_model() -> MetadataModel {
    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        props::GROUP_NAME => "Product".to_string(),
        FIELDS_KEY => vec![fields_map(vec![
            ("ID", fld_primary("$['group:fields'][*]['ID'][*]", "ID", "Number")),
            ("Name", fld("$['group:fields'][*]['Name'][*]", "Name", "Text")),
            ("Price", fld("$['group:fields'][*]['Price'][*]", "Price", "Number")),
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

/// User model with a single-cardinality Bio field.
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

/// Employee model with a single-cardinality Profile group.
fn employee_single_profile_model() -> MetadataModel {
    entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        props::GROUP_NAME => "Employee".to_string(),
        FIELDS_KEY => vec![fields_map(vec![
            ("ID", fld_primary("$['group:fields'][*]['ID'][*]", "ID", "Number")),
            (
                "Profile",
                grp_single(
                    "$['group:fields'][*]['Profile'][*]",
                    "Profile",
                    vec![(
                        "Name",
                        fld(
                            "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Name'][*]",
                            "Name",
                            "Text",
                        ),
                    )],
                ),
            ),
        ])],
    }
}

// ---------------------------------------------------------------------------
// source data
// ---------------------------------------------------------------------------

fn user_alice() -> Box<dyn Reflect> {
    Box::new(UserRow {
        id: vec![101],
        name: vec!["Alice".to_string()],
        email: vec!["alice@example.com".to_string()],
    })
}

fn employee_bob() -> Box<dyn Reflect> {
    Box::new(EmployeeRow {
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
    })
}

fn products() -> Box<dyn Reflect> {
    Box::new(vec![
        ProductRow {
            id: vec![1],
            name: vec!["Laptop".to_string()],
            price: vec![999.99],
        },
        ProductRow {
            id: vec![2],
            name: vec!["Mouse".to_string()],
            price: vec![25.50],
        },
    ])
}

fn cartesian_employees() -> Box<dyn Reflect> {
    Box::new(vec![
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
    ])
}

fn user_with_bio() -> Box<dyn Reflect> {
    Box::new(UserWithBio {
        id: vec![7],
        bio: true,
    })
}

fn employee_single_profile() -> Box<dyn Reflect> {
    Box::new(EmployeeSingleProfile {
        id: vec![9],
        profile: ProfileRow {
            name: vec!["Solo".to_string()],
            ..Default::default()
        },
    })
}

// ---------------------------------------------------------------------------
// expected-table helpers (cells are cloned reflected source values — native
// types here; compared with `are_equal` against the flattener's result table)
// ---------------------------------------------------------------------------

/// Box a native value as a table cell.
fn cell<T: Reflect + 'static>(value: T) -> Box<dyn Reflect> {
    Box::new(value)
}

/// An i64 field's whole value (`Vec<i64>`) as a cell.
fn cells(values: Vec<i64>) -> Box<dyn Reflect> {
    cell(values)
}

/// A string field's whole value (`Vec<String>`) as a cell.
fn str_cells(values: Vec<&str>) -> Box<dyn Reflect> {
    cell(
        values
            .into_iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
    )
}

fn table(rows: Vec<Vec<Box<dyn Reflect>>>) -> FlattenedTable {
    rows
}

/// Renders a table for failure messages (each cell via the groupindex
/// stable-string renderer).
fn render_table(table: &FlattenedTable) -> String {
    let rows: Vec<String> = table
        .iter()
        .map(|row| {
            let cells: Vec<String> = row
                .iter()
                .map(|cell| render_stable_string(cell.as_ref()))
                .collect();
            format!("[{}]", cells.join(", "))
        })
        .collect();
    format!("[{}]", rows.join(", "))
}

// ---------------------------------------------------------------------------
// cases
// ---------------------------------------------------------------------------

struct FlattenCase {
    test_title: Option<String>,
    model: fn() -> MetadataModel,
    source: fn() -> Box<dyn Reflect>,
    expected: FlattenedTable,
}

macro_rules! flatten_case {
    ($model:expr, $source:expr, $expected:expr $(, test_title = $title:expr)?) => {
        FlattenCase {
            test_title: None $(.or(Some($title.to_string())))?,
            model: $model,
            source: $source,
            expected: $expected,
        }
    };
}

#[test]
fn flatten_cases() {
    let test_data: Vec<FlattenCase> = vec![
        // go case 1: simple flat user
        flatten_case!(
            user_model,
            user_alice,
            table(vec![vec![
                cells(vec![101]),
                str_cells(vec!["Alice"]),
                str_cells(vec!["alice@example.com"]),
            ]]),
            test_title = "simple user flattens to one row of array cells (go case 1)"
        ),
        // go case 2: deep nested employee
        flatten_case!(
            employee_model,
            employee_bob,
            table(vec![vec![
                cells(vec![500]),
                str_cells(vec!["Bob"]),
                cells(vec![30]),
                str_cells(vec!["123 Tech Ln"]),
                str_cells(vec!["Silicon Valley"]),
                str_cells(vec!["94000"]),
                str_cells(vec!["Go", "Rust"]),
            ]]),
            test_title = "deep nested employee flattens to one row, 7 columns (go case 2)"
        ),
        // go case 3: array of products
        flatten_case!(
            product_model,
            products,
            table(vec![
                vec![
                    cells(vec![1]),
                    str_cells(vec!["Laptop"]),
                    cell(vec![999.99f64])
                ],
                vec![
                    cells(vec![2]),
                    str_cells(vec!["Mouse"]),
                    cell(vec![25.50f64])
                ],
            ]),
            test_title = "array of products flattens to one row per product (go case 3)"
        ),
        // go case 5: cartesian product across profiles and addresses
        flatten_case!(
            employee_model,
            cartesian_employees,
            table(vec![
                vec![
                    cells(vec![100]),
                    str_cells(vec!["Dev"]),
                    cells(vec![30]),
                    str_cells(vec!["Home St"]),
                    str_cells(vec!["Nairobi"]),
                    str_cells(vec!["00100"]),
                    str_cells(vec!["Go"]),
                ],
                vec![
                    cells(vec![100]),
                    str_cells(vec!["Dev"]),
                    cells(vec![30]),
                    str_cells(vec!["Work Ave"]),
                    str_cells(vec!["Westlands"]),
                    str_cells(vec!["00200"]),
                    str_cells(vec!["Go"]),
                ],
                vec![
                    cells(vec![200]),
                    str_cells(vec!["Admin"]),
                    cells(vec![40]),
                    str_cells(vec!["Office Rd"]),
                    str_cells(vec!["Mombasa"]),
                    str_cells(vec!["80100"]),
                    str_cells(vec!["Management"]),
                ],
                vec![
                    cells(vec![200]),
                    str_cells(vec!["Consultant"]),
                    cells(vec![35]),
                    str_cells(vec!["Remote"]),
                    str_cells(vec!["Eldoret"]),
                    str_cells(vec!["30100"]),
                    str_cells(vec!["Management"]),
                ],
            ]),
            test_title = "multiple employees/profiles/addresses produce the cartesian product of 4 rows (go case 5)"
        ),
        // single-cardinality scalar field: the cell is the cloned scalar itself
        flatten_case!(
            user_bio_model,
            user_with_bio,
            table(vec![vec![cells(vec![7]), cell(true)]]),
            test_title = "single-cardinality field reads the scalar as the cell"
        ),
        // single-cardinality group: no array branching, children read under the object
        flatten_case!(
            employee_single_profile_model,
            employee_single_profile,
            table(vec![vec![cells(vec![9]), str_cells(vec!["Solo"])]]),
            test_title = "single-cardinality group flattens without branching (group [*] dropped)"
        ),
    ];

    let mut report = TestReport::new(
        "flatten_cases",
        "flattener: objects/collections to 2D table (src/flattener)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let model = stamped((case.model)());
        let source = (case.source)();
        match Flattener::new(&model) {
            Ok(mut flattener) => {
                match block_on(flattener.flatten(&DynObject::read_only(source.as_ref()))) {
                    Ok(()) => {
                        let got = flattener.to_2d();
                        if !are_equal(&got, &case.expected) {
                            report.fail_case(format!(
                                "table: expected {}, got {}",
                                render_table(&case.expected),
                                render_table(&got)
                            ));
                        }
                    }
                    Err(err) => report.fail_case(format!("flatten failed: {err}")),
                }
            }
            Err(err) => report.fail_case(format!("new failed: {err}")),
        }
    }
    report.finish();
}

#[test]
fn write_to_destination_case() {
    let mut report = TestReport::new(
        "write_to_destination_case",
        "flattener write_to_destination honors the unskipped column read order (src/flattener)",
    );
    report.begin_case("products table writes into a pre-sized 2D destination");

    let model = stamped(product_model());
    // JSON source: the flattener clones the source values, so the cells are
    // serde_json::Value and a serde_json 2D destination takes them via the
    // same-concrete-type clone path.
    let source = json!([
        {"ID": [1], "Name": ["Laptop"], "Price": [999.99]},
        {"ID": [2], "Name": ["Mouse"], "Price": [25.50]}
    ]);
    let mut flattener = match Flattener::new(&model) {
        Ok(f) => f,
        Err(err) => {
            report.fail_case(format!("new failed: {err}"));
            report.finish();
            return;
        }
    };
    if let Err(err) = block_on(flattener.flatten(&DynObject::read_only(&source))) {
        report.fail_case(format!("flatten failed: {err}"));
        report.finish();
        return;
    }

    // pre-size the destination 2 rows x 3 cols
    let mut destination = json!([[null, null, null], [null, null, null]]);
    if let Err(err) =
        block_on(flattener.write_to_destination(&mut DynObject::new(&mut destination)))
    {
        report.fail_case(format!("write_to_destination failed: {err}"));
    } else {
        let expected = json!([[[1], ["Laptop"], [999.99]], [[2], ["Mouse"], [25.50]]]);
        if !are_equal(&destination, &expected) {
            report.fail_case(format!(
                "destination: expected {}, got {}",
                render_stable_string(&expected),
                render_stable_string(&destination)
            ));
        }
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
