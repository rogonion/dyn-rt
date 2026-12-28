//! Data-driven suite for src/adapters/registry.rs (ADR 0004/0009):
//! KeyRegistry/LookupRegistry — hashmap exact lookup (non-string keys too),
//! jsonpath score matching + canonicalization collisions, register modes,
//! processor hooks, custom processors.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{
    HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, LookupKey, ResolvedDirective,
};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_key_router_kernel::domain::processor::{LookupProcessor, RegisterMode, RegistryEntries};
use dyn_rt_key_router_kernel::error::KeyRouterError;
use dyn_rt_reflect::box_reflect;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{registry_with_hashmap_key, registry_with_jsonpath_ref};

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

/// A custom processor recording hook calls — proves the change hooks fire.
struct RecordingProcessor {
    registered: Arc<Mutex<Vec<String>>>,
    removed: Arc<Mutex<Vec<String>>>,
}

impl LookupProcessor for RecordingProcessor {
    fn processor_type(&self) -> &str {
        "recording"
    }
    fn canonicalize(&self, key: &LookupKey) -> Result<LookupKey, KeyRouterError> {
        Ok(key.clone())
    }
    fn on_registered(&mut self, name: &str, _key: &LookupKey) -> Result<(), KeyRouterError> {
        self.registered
            .lock()
            .unwrap()
            .push(format!("{name}:{}", _key.stable_string()));
        Ok(())
    }
    fn on_removed(&mut self, name: &str, key: &LookupKey) {
        self.removed
            .lock()
            .unwrap()
            .push(format!("{name}:{}", key.stable_string()));
    }
    fn lookup(&self, query: &LookupKey, entries: &RegistryEntries) -> Vec<LookupKey> {
        match entries.get(query) {
            Some(_) => vec![query.clone()],
            None => Vec::new(),
        }
    }
}

#[tokio::test]
async fn registry_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    format!(
                        "{}|{}",
                        registry.processor_types().join(","),
                        registry.is_empty()
                    )
                }
            },
            "hashmap,jsonpath,type|true",
            test_title = "new registry ships the hashmap (default) + jsonpath + type processors"
        ),
        case!(
            async {
                {
                    // hashmap processor: exact match on a NUMBER key
                    let registry = registry_with_hashmap_key();
                    let hit = registry
                        .lookup(HASHMAP_PROCESSOR, &LookupKey::new(42i64))
                        .unwrap();
                    let miss = registry
                        .lookup(HASHMAP_PROCESSOR, &LookupKey::new(43i64))
                        .unwrap();
                    format!("{}|{}", hit.is_some(), miss.is_none())
                }
            },
            "true|true",
            test_title = "hashmap lookup with a non-string key (42) hits; 43 misses"
        ),
        case!(
            async {
                {
                    // 42 (i64) and "42" (String) are different keys under native Hash/Eq
                    let registry = registry_with_hashmap_key();
                    let as_string = registry
                        .lookup(HASHMAP_PROCESSOR, &LookupKey::new("42".to_string()))
                        .unwrap();
                    format!("{}", as_string.is_none())
                }
            },
            "true",
            test_title = "native Hash/Eq rules: i64 42 != String \"42\""
        ),
        case!(
            async {
                {
                    // bool key
                    let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    registry
                        .register_new(
                            HASHMAP_PROCESSOR,
                            "flag",
                            LookupKey::new(true),
                            ResolvedDirective::new("toml", "dynrt://x/y", ""),
                        )
                        .unwrap();
                    let hit = registry
                        .lookup(HASHMAP_PROCESSOR, &LookupKey::new(true))
                        .unwrap();
                    let miss = registry
                        .lookup(HASHMAP_PROCESSOR, &LookupKey::new(false))
                        .unwrap();
                    format!("{}|{}", hit.is_some(), miss.is_none())
                }
            },
            "true|true",
            test_title = "hashmap lookup with a bool key"
        ),
        case!(
            async {
                {
                    // jsonpath processor: exact + wildcard score order
                    let registry = registry_with_jsonpath_ref();
                    registry
                        .register_new(
                            JSONPATH_PROCESSOR,
                            "wild",
                            LookupKey::new("$.refs.*".to_string()),
                            ResolvedDirective::new("toml", "dynrt://x/wild", ""),
                        )
                        .unwrap();
                    let best = registry
                        .lookup(
                            JSONPATH_PROCESSOR,
                            &LookupKey::new("$.refs.add".to_string()),
                        )
                        .unwrap();
                    let wild = registry
                        .lookup(
                            JSONPATH_PROCESSOR,
                            &LookupKey::new("$.refs.other".to_string()),
                        )
                        .unwrap();
                    format!("{}|{}", best.unwrap().uri, wild.unwrap().uri)
                }
            },
            "dynrt://fn-kernel/invoke|dynrt://x/wild",
            test_title = "jsonpath: exact pattern beats wildcard for '$.refs.add'; wildcard catches '$.refs.other'"
        ),
        case!(
            async {
                {
                    // canonicalization: "$['refs']['add']" and "$.refs.add" collide
                    let registry = registry_with_jsonpath_ref();
                    let dup = registry.register(
                        JSONPATH_PROCESSOR,
                        "add-ref-2",
                        LookupKey::new("$['refs']['add']".to_string()),
                        ResolvedDirective::new("toml", "dynrt://x/dup", ""),
                        RegisterMode::FailIfExists,
                    );
                    format!("{}|{}", dup.is_err(), registry.len())
                }
            },
            "true|1",
            test_title = "jsonpath canonicalize makes \"$['refs']['add']\" collide with '$.refs.add' under FailIfExists"
        ),
        case!(
            async {
                {
                    // Override replaces in place
                    let registry = registry_with_hashmap_key();
                    registry
                        .register(
                            HASHMAP_PROCESSOR,
                            "answer-ref",
                            LookupKey::new(42i64),
                            ResolvedDirective::new("toml", "dynrt://x/overridden", ""),
                            RegisterMode::Override,
                        )
                        .unwrap();
                    let hit = registry
                        .lookup(HASHMAP_PROCESSOR, &LookupKey::new(42i64))
                        .unwrap()
                        .unwrap();
                    format!("{}|{}", hit.uri, registry.names().join(","))
                }
            },
            "dynrt://x/overridden|answer-ref",
            test_title = "RegisterMode::Override replaces the directive, keeps the name"
        ),
        case!(
            async {
                {
                    // unknown processor type
                    let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    let err = registry
                        .register_new(
                            "nope",
                            "x",
                            LookupKey::new(1i64),
                            ResolvedDirective::new("toml", "dynrt://x/y", ""),
                        )
                        .unwrap_err();
                    let lookup_err = registry.lookup("nope", &LookupKey::new(1i64)).unwrap_err();
                    format!("{}|{}", err, lookup_err)
                }
            },
            "unknown lookup processor type: 'nope'|unknown lookup processor type: 'nope'",
            test_title = "unknown processor type -> UnknownProcessor on register and lookup"
        ),
        case!(
            async {
                {
                    // jsonpath processor rejects non-string keys at canonicalize
                    let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    let err = registry
                        .register_new(
                            JSONPATH_PROCESSOR,
                            "num",
                            LookupKey::new(42i64),
                            ResolvedDirective::new("toml", "dynrt://x/y", ""),
                        )
                        .unwrap_err();
                    format!("{}", err)
                }
            },
            "registry error: jsonpath processor keys must be strings, got '42'",
            test_title = "jsonpath processor canonicalize rejects non-string keys"
        ),
        case!(
            async {
                {
                    // custom processor + hooks fire on register/remove
                    let registered = Arc::new(Mutex::new(Vec::new()));
                    let removed = Arc::new(Mutex::new(Vec::new()));
                    let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    registry.register_processor(Box::new(RecordingProcessor {
                        registered: registered.clone(),
                        removed: removed.clone(),
                    }));
                    registry
                        .register_new(
                            "recording",
                            "k",
                            LookupKey::new("hello".to_string()),
                            ResolvedDirective::new("toml", "dynrt://x/y", ""),
                        )
                        .unwrap();
                    registry.remove("k");
                    let reg = registered.lock().unwrap().join(",");
                    let rem = removed.lock().unwrap().join(",");
                    format!("{}|{}|{}", reg, rem, registry.is_empty())
                }
            },
            "k:hello|k:hello|true",
            test_title = "custom processor registered; on_registered/on_removed hooks fire with the canonical key"
        ),
        case!(
            async {
                {
                    // names in insertion order; clones share the store
                    let registry = registry_with_jsonpath_ref();
                    let shared = registry.clone();
                    shared
                        .register_new(
                            HASHMAP_PROCESSOR,
                            "extra",
                            LookupKey::new("k".to_string()),
                            ResolvedDirective::new("toml", "dynrt://x/e", ""),
                        )
                        .unwrap();
                    format!("{}|{}", registry.names().join(","), registry.len())
                }
            },
            "add-ref,extra|2",
            test_title = "names() is insertion-ordered; clones share the same store"
        ),
        case!(
            async {
                {
                    // from_reflect rejects non-hashable wire values (sequences)
                    let seq = box_reflect(vec![box_reflect(1i64)]);
                    let err = LookupKey::from_reflect(seq).unwrap_err();
                    format!(
                        "{}",
                        err.to_string()
                            .starts_with("registry error: lookup key type")
                    )
                }
            },
            "true",
            test_title = "LookupKey::from_reflect rejects non-Eq/Hash wire values (a sequence)"
        ),
        case!(
            async {
                {
                    // floats are rejected (f64 is not Eq/Hash)
                    let err = LookupKey::from_reflect(box_reflect(1.5f64)).unwrap_err();
                    format!("{}", err.to_string().contains("floats are not Eq/Hash"))
                }
            },
            "true",
            test_title = "LookupKey::from_reflect rejects float keys"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_registry_cases",
        "key-router-kernel application: KeyRegistry/LookupRegistry + processors (src/application/kernel/registry.rs)",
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

// keep HashMap import used (RegistryEntries alias in the recording processor)
#[allow(unused)]
fn _entries_type(_: &HashMap<LookupKey, (String, ResolvedDirective)>) {}
