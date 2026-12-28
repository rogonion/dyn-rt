//! Data-driven suite for src/adapters/processors.rs (ADR 0004/0009):
//! the built-in LookupProcessor implementations — hashmap (identity
//! canonicalize, exact lookup) and jsonpath (canonicalize via PathPattern,
//! hook-fed index, score-ordered lookup).

use std::collections::HashMap;

use dyn_rt_key_router_kernel::adapters::processors::{
    HashmapLookupProcessor, JsonpathLookupProcessor, TypeLookupProcessor,
};
use dyn_rt_key_router_kernel::domain::kernel::{LookupKey, ResolvedDirective, type_key_of};
use dyn_rt_key_router_kernel::domain::processor::{LookupProcessor, RegistryEntries};
use dyn_rt_reflect::{box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

struct Case {
    test_title: Option<String>,
    run: Box<dyn Fn() -> Pin<Box<dyn Future<Output = String>>>>,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: Box::new(|| Box::pin($run)),
            expected: $expected,
        }
    };
}

fn entries_with(key: LookupKey, name: &str) -> RegistryEntries {
    let mut entries: RegistryEntries = HashMap::new();
    entries.insert(
        key,
        (
            name.to_string(),
            ResolvedDirective::new("toml", "dynrt://x/y", ""),
        ),
    );
    entries
}

#[tokio::test]
async fn processor_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let p = HashmapLookupProcessor::new();
                    let key = LookupKey::new(7i64);
                    let canon = p.canonicalize(&key).unwrap();
                    let entries = entries_with(canon.clone(), "seven");
                    let hits = p.lookup(&LookupKey::new(7i64), &entries);
                    let misses = p.lookup(&LookupKey::new(8i64), &entries);
                    format!(
                        "{}|{}|{}|{}",
                        p.processor_type(),
                        canon == key,
                        hits.len(),
                        misses.len()
                    )
                }
            },
            "hashmap|true|1|0",
            test_title = "hashmap: identity canonicalize; exact lookup hits only on full equality"
        ),
        case!(
            async {
                {
                    let p = JsonpathLookupProcessor::new();
                    // canonicalize: bracket form -> canonical dot form
                    let canon = p
                        .canonicalize(&LookupKey::new("$['a']['b']".to_string()))
                        .unwrap();
                    format!("{}|{}", p.processor_type(), canon.stable_string())
                }
            },
            "jsonpath|$.a.b",
            test_title = "jsonpath canonicalize: \"$['a']['b']\" -> canonical '$.a.b'"
        ),
        case!(
            async {
                {
                    // non-string key rejected
                    let p = JsonpathLookupProcessor::new();
                    let err = p.canonicalize(&LookupKey::new(1i64)).unwrap_err();
                    format!("{}", err)
                }
            },
            "registry error: jsonpath processor keys must be strings, got '1'",
            test_title = "jsonpath canonicalize rejects non-string keys"
        ),
        case!(
            async {
                {
                    // index fed by hooks; lookup score-orders exact < wildcard
                    let mut p = JsonpathLookupProcessor::new();
                    let exact = p
                        .canonicalize(&LookupKey::new("$.a.b".to_string()))
                        .unwrap();
                    let wild = p
                        .canonicalize(&LookupKey::new("$.a.*".to_string()))
                        .unwrap();
                    p.on_registered("exact", &exact).unwrap();
                    p.on_registered("wild", &wild).unwrap();
                    let hits = p.lookup(&LookupKey::new("$.a.b".to_string()), &HashMap::new());
                    let names: Vec<String> = hits.iter().map(|k| k.stable_string()).collect();
                    // remove hook updates the index
                    p.on_removed("exact", &exact);
                    let hits2 = p.lookup(&LookupKey::new("$.a.b".to_string()), &HashMap::new());
                    format!("{}|{}", names.join(","), hits2.len())
                }
            },
            "$.a.b,$.a.*|1",
            test_title = "jsonpath: hooks feed the index; lookup returns exact before wildcard; on_removed updates it"
        ),
        case!(
            async {
                {
                    // invalid path rejected at canonicalize
                    let p = JsonpathLookupProcessor::new();
                    let err = p
                        .canonicalize(&LookupKey::new("not-a-path".to_string()))
                        .unwrap_err();
                    format!(
                        "{}",
                        err.to_string().starts_with("registry error: invalid path:")
                    )
                }
            },
            "true",
            test_title = "jsonpath canonicalize rejects invalid paths"
        ),
        case!(
            async {
                {
                    let p = TypeLookupProcessor::new();
                    let key = LookupKey::new("i64".to_string());
                    let canon = p.canonicalize(&key).unwrap();
                    let entries = entries_with(canon.clone(), "i64-rule");
                    let hits = p.lookup(&LookupKey::new("i64".to_string()), &entries);
                    let misses = p.lookup(&LookupKey::new("string".to_string()), &entries);
                    let num_rejected = p.canonicalize(&LookupKey::new(1i64)).is_err();
                    format!(
                        "{}|{}|{}|{}|{}",
                        p.processor_type(),
                        canon == key,
                        hits.len(),
                        misses.len(),
                        num_rejected
                    )
                }
            },
            "type|true|1|0|true",
            test_title = "type: identity canonicalize of string type keys; exact lookup; non-string keys rejected"
        ),
        case!(
            async {
                {
                    // type_key_of: scalars by type name, containers by kind
                    let map = entity_map! { "a" => 1i64 };
                    format!(
                        "{}|{}|{}|{}",
                        type_key_of(&box_reflect(42i64)),
                        type_key_of(&box_reflect("s".to_string())),
                        type_key_of(&box_reflect(vec![box_reflect(1i64)])),
                        type_key_of(&map)
                    )
                }
            },
            "i64|string|sequence|map",
            test_title = "type_key_of: scalar type name; containers by kind (sequence/map)"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_processor_cases",
        "key-router-kernel application: built-in lookup processors (src/application/kernel/processors.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)().await;
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
