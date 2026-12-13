//! Data-driven suite for the metadatamodel `address` subdomain (ADR 0004/0009):
//! src/address/domain.rs + src/address/application.rs — node ids
//! (`<depth>.<key>`), find_by_id, linear_dive, and parent/children/next/prev
//! cursor moves.

use dyn_rt_metadatamodel::address::{
    NodeId, RowKey, children_of, field_id, find_by_id, linear_dive, next_in_dive, parent_of,
    prev_in_dive,
};
use dyn_rt_metadatamodel::core::application::assign_depths;
use dyn_rt_metadatamodel::core::domain::{FIELDS_KEY, MetadataModel, props};
use dyn_rt_reflect::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

/// Root with fields ID, Name and nested group Details (City, ZipCode) —
/// canonical bracket-form path keys + stamped depths.
fn model() -> MetadataModel {
    let mut model = entity_map! {
        props::GROUP_PATH_KEY => "$".to_string(),
        FIELDS_KEY => vec![entity_map! {
            "ID" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
            }],
            "Name" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['Name'][*]".to_string(),
            }],
            "Details" => vec![entity_map! {
                props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]".to_string(),
                FIELDS_KEY => vec![entity_map! {
                    "City" => vec![entity_map! {
                        props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]".to_string(),
                    }],
                    "ZipCode" => vec![entity_map! {
                        props::GROUP_PATH_KEY => "$['group:fields'][*]['Details'][*]['group:fields'][*]['ZipCode'][*]".to_string(),
                    }],
                }],
            }],
        }],
    };
    assign_depths(&mut model).unwrap();
    model
}

struct AddressCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
    expected: Result<String, &'static str>,
}

macro_rules! address_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        AddressCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn address_cases() {
    let test_data: Vec<AddressCase> = vec![
        address_case!(
            || Ok(field_id("Bio", 2)),
            Ok("2.Bio".to_string()),
            test_title = "field_id combines depth and key"
        ),
        address_case!(
            || Ok(NodeId::parse("2.Bio")
                .map(|id| id.to_string())
                .unwrap_or("<invalid>".to_string())),
            Ok("2.Bio".to_string()),
            test_title = "NodeId::parse round-trips"
        ),
        address_case!(
            || Ok(NodeId::parse("2.First.Name")
                .map(|id| format!("{}|{}", id.depth, id.key))
                .unwrap_or("<invalid>".to_string())),
            Ok("2|First.Name".to_string()),
            test_title = "keys may contain dots (split at the first dot)"
        ),
        address_case!(
            || Ok(NodeId::parse("Bio")
                .map(|_| "ok".to_string())
                .unwrap_or("<invalid>".to_string())),
            Ok("<invalid>".to_string()),
            test_title = "a missing depth prefix is invalid"
        ),
        address_case!(
            || {
                let m = model();
                find_by_id(&m, "2.City")
                    .map(|props| {
                        props
                            .get_str(props::GROUP_PATH_KEY)
                            .unwrap_or("<none>")
                            .to_string()
                    })
                    .map_err(|e| e.to_string())
            },
            Ok("$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]".to_string()),
            test_title = "find_by_id locates a nested field by 2.City"
        ),
        address_case!(
            || {
                let m = model();
                find_by_id(&m, "0.$")
                    .map(|props| {
                        props
                            .get_str(props::GROUP_PATH_KEY)
                            .unwrap_or("<none>")
                            .to_string()
                    })
                    .map_err(|e| e.to_string())
            },
            Ok("$".to_string()),
            test_title = "find_by_id locates the root via 0.$"
        ),
        address_case!(
            || {
                let m = model();
                find_by_id(&m, "3.Nope")
                    .map(|_| "ok".to_string())
                    .map_err(|e| e.to_string())
            },
            Err("no field/group with id"),
            test_title = "find_by_id of an unknown id is an Address error"
        ),
        address_case!(
            || {
                let m = model();
                linear_dive(&m)
                    .map(|entries| {
                        entries
                            .iter()
                            .map(|(id, _)| id.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .map_err(|e| e.to_string())
            },
            Ok("0.$,1.ID,1.Name,1.Details,2.City,2.ZipCode".to_string()),
            test_title = "linear_dive is depth-first in read order, root first"
        ),
        address_case!(
            || {
                let m = model();
                parent_of(&m, "2.City")
                    .map(|p| p.map(|id| id.to_string()).unwrap_or("<root>".to_string()))
                    .map_err(|e| e.to_string())
            },
            Ok("1.Details".to_string()),
            test_title = "parent_of walks up one level"
        ),
        address_case!(
            || {
                let m = model();
                parent_of(&m, "0.$")
                    .map(|p| p.map(|id| id.to_string()).unwrap_or("<root>".to_string()))
                    .map_err(|e| e.to_string())
            },
            Ok("<root>".to_string()),
            test_title = "parent_of the root is None"
        ),
        address_case!(
            || {
                let m = model();
                children_of(&m, "1.Details")
                    .map(|ids| {
                        ids.iter()
                            .map(|id| id.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .map_err(|e| e.to_string())
            },
            Ok("2.City,2.ZipCode".to_string()),
            test_title = "children_of lists direct children in read order"
        ),
        address_case!(
            || {
                let m = model();
                children_of(&m, "1.Name")
                    .map(|ids| ids.len().to_string())
                    .map_err(|e| e.to_string())
            },
            Ok("0".to_string()),
            test_title = "children_of a leaf field is empty"
        ),
        address_case!(
            || {
                let m = model();
                next_in_dive(&m, "1.Name")
                    .map(|n| n.map(|id| id.to_string()).unwrap_or("<end>".to_string()))
                    .map_err(|e| e.to_string())
            },
            Ok("1.Details".to_string()),
            test_title = "next_in_dive moves the cursor forward in the dive"
        ),
        address_case!(
            || {
                let m = model();
                prev_in_dive(&m, "2.City")
                    .map(|n| n.map(|id| id.to_string()).unwrap_or("<start>".to_string()))
                    .map_err(|e| e.to_string())
            },
            Ok("1.Details".to_string()),
            test_title = "prev_in_dive moves the cursor back (into the parent group)"
        ),
        address_case!(
            || {
                let m = model();
                next_in_dive(&m, "2.ZipCode")
                    .map(|n| n.map(|id| id.to_string()).unwrap_or("<end>".to_string()))
                    .map_err(|e| e.to_string())
            },
            Ok("<end>".to_string()),
            test_title = "next_in_dive at the last node is None"
        ),
    ];

    let mut report = TestReport::new(
        "address_cases",
        "Suite for src/address: node ids (<depth>.<key>) + find/walk (find_by_id, linear_dive, parent/children/next/prev).",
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
// RowKey cases: the flattened row-key grammar (quoted tree id + view indices)
// ---------------------------------------------------------------------------

struct RowKeyCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
    expected: Result<String, &'static str>,
}

macro_rules! rowkey_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        RowKeyCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

fn roundtrip(key: RowKey) -> Result<String, String> {
    let rendered = key.to_string();
    match RowKey::parse(&rendered) {
        Some(parsed) if parsed == key => Ok(rendered),
        Some(parsed) => Ok(format!("MISMATCH {rendered:?} -> {parsed:?}")),
        None => Ok(format!("PARSE-FAIL {rendered:?}")),
    }
}

#[test]
fn rowkey_cases() {
    let test_data: Vec<RowKeyCase> = vec![
        rowkey_case!(
            || roundtrip(RowKey::new(NodeId::new("Name", 1))),
            Ok("'1.Name'".to_string()),
            test_title = "plain field row key"
        ),
        rowkey_case!(
            || roundtrip(RowKey::with_field_index(NodeId::new("Skills", 1), 0)),
            Ok("'1.Skills'@0".to_string()),
            test_title = "field in separate columns: 0-based header index"
        ),
        rowkey_case!(
            || roundtrip(RowKey {
                id: NodeId::new("latitude", 4),
                field_index: None,
                groups: vec![(NodeId::new("Coords", 3), 0)],
            }),
            Ok("'4.latitude'='3.Coords'@0".to_string()),
            test_title = "1-depth group in separate columns: innermost group first"
        ),
        rowkey_case!(
            || roundtrip(RowKey {
                id: NodeId::new("X", 4),
                field_index: Some(2),
                groups: vec![(NodeId::new("G", 3), 0), (NodeId::new("Coords", 1), 2)],
            }),
            Ok("'4.X'@2='3.G'@0|'1.Coords'@2".to_string()),
            test_title = "n-depth group view: field index then group chain separated by |"
        ),
        rowkey_case!(
            || roundtrip(RowKey::new(NodeId::new("a'b", 1))),
            Ok("'1.a''b'".to_string()),
            test_title = "single quotes are escaped by doubling, unconditionally"
        ),
        rowkey_case!(
            || roundtrip(RowKey::new(NodeId::new("a@b=c|d.e", 2))),
            Ok("'2.a@b=c|d.e'".to_string()),
            test_title = "separator symbols and dots inside a key are inert within quotes"
        ),
        rowkey_case!(
            || roundtrip(RowKey::new(NodeId::new("First.Name", 2))),
            Ok("'2.First.Name'".to_string()),
            test_title = "dotted key: depth parsed up to the first dot, key keeps the rest"
        ),
        rowkey_case!(
            || roundtrip(RowKey::new(NodeId::new("名前", 1))),
            Ok("'1.名前'".to_string()),
            test_title = "non-ASCII keys round-trip"
        ),
        rowkey_case!(
            || Ok(RowKey::parse("1.Name")
                .map(|k| k.to_string())
                .unwrap_or("<invalid>".to_string())),
            Ok("<invalid>".to_string()),
            test_title = "unquoted id is invalid"
        ),
        rowkey_case!(
            || Ok(RowKey::parse("'1.Name'@x")
                .map(|k| k.to_string())
                .unwrap_or("<invalid>".to_string())),
            Ok("<invalid>".to_string()),
            test_title = "non-numeric index is invalid"
        ),
        rowkey_case!(
            || Ok(RowKey::parse("'1.Name'@0junk")
                .map(|k| k.to_string())
                .unwrap_or("<invalid>".to_string())),
            Ok("<invalid>".to_string()),
            test_title = "trailing garbage is invalid"
        ),
        rowkey_case!(
            || Ok(RowKey::parse("'1.Name'=")
                .map(|k| k.to_string())
                .unwrap_or("<invalid>".to_string())),
            Ok("<invalid>".to_string()),
            test_title = "dangling group separator is invalid"
        ),
    ];

    let mut report = TestReport::new(
        "rowkey_cases",
        "Suite for src/address/domain.rs RowKey: the flattened row-key grammar (quoted tree id + view indices).",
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
