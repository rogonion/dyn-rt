//! Data-driven suite for src/application/kernel/registry.rs (ADR 0004/0009):
//! the standalone ReferenceRegistry — register/provider/db_types/resolve, the
//! UnknownDbType error, and a bespoke provider (kafka-style) proving the
//! router hands providers the ENTIRE raw cell markdown, not a parsed section.

use std::sync::Mutex;

use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::sample_registry;

struct Case {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

/// A bespoke reference db (kafka-style): db_type `kafka`, its own grammar — a
/// `dynrt.kafka-stub.events` fence with `topic = "..."` — and it records the
/// raw code it was handed so tests can prove the boundary.
struct KafkaStub {
    received: Mutex<Option<String>>,
}

impl KafkaStub {
    fn new() -> Self {
        KafkaStub {
            received: Mutex::new(None),
        }
    }
}

impl ReferenceProvider for KafkaStub {
    fn db_type(&self) -> &str {
        "kafka"
    }

    fn find(&self, code: &str) -> Result<Option<Reference>, ReferenceRouterError> {
        *self.received.lock().expect("received lock") = Some(code.to_string());
        // own grammar, parsed here — the router never sees it
        if code.contains("topic = \"orders\"") {
            Ok(Some(Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some("kafka-consumer-code".to_string()),
                ..Default::default()
            }))
        } else {
            Ok(None)
        }
    }
}

#[test]
fn registry_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let registry = ReferenceRegistry::new();
                format!("{:?}", registry.db_types())
            },
            "[]",
            test_title = "a fresh registry has no db types"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                format!(
                    "{:?}|{}|{}",
                    registry.db_types(),
                    registry.provider("jsonpath").is_some(),
                    registry.provider("sparql").is_some()
                )
            },
            "[\"jsonpath\"]|true|false",
            test_title = "register_provider exposes the provider under its db_type"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                registry
                    .resolve("sparql", "anything")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown reference_db_type 'sparql' (registered: [\"jsonpath\"])",
            test_title = "resolve on an unregistered db type: UnknownDbType with the known types"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                let code =
                    "```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n```\n";
                match registry.resolve("jsonpath", code) {
                    Ok(Some(reference)) => format!(
                        "{}|{}",
                        reference.kernel.as_deref().unwrap_or("?"),
                        reference.code.is_some()
                    ),
                    Ok(None) => "none".to_string(),
                    Err(err) => format!("err:{err}"),
                }
            },
            "rust-fn|true",
            test_title = "resolve jsonpath $.refs.add returns the registered reference"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                let code = "```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.missing\"\n```\n";
                match registry.resolve("jsonpath", code) {
                    Ok(None) => "none".to_string(),
                    Ok(Some(_)) => "unexpected hit".to_string(),
                    Err(err) => format!("err:{err}"),
                }
            },
            "none",
            test_title = "resolve with an unmatched key is Ok(None) — the kernel turns it into UnknownReference"
        ),
        case!(
            || {
                // a bespoke db registers under its own db_type; the router hands
                // it the ENTIRE raw markdown (config snippet included)
                let registry = ReferenceRegistry::new();
                let kafka = std::sync::Arc::new(KafkaStub::new());
                let received = kafka.clone();
                registry.register_provider(kafka);
                let code = "```toml dynrt.md-router-kernel.config\nname = \"reference-router\"\n```\n\n```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"kafka\"\n```\n\n```toml dynrt.kafka-stub.events\ntopic = \"orders\"\n```\n";
                let hit = registry.resolve("kafka", code).unwrap().unwrap();
                let got_raw = received.received.lock().expect("received").clone().unwrap();
                format!(
                    "{}|{}|{}|{}",
                    registry.db_types().join(","),
                    hit.code.as_deref().unwrap_or("?"),
                    got_raw == code,
                    got_raw.contains("md-router-kernel.config")
                )
            },
            "kafka|kafka-consumer-code|true|true",
            test_title = "bespoke provider (kafka): receives the FULL raw cell markdown, own grammar, own db_type"
        ),
    ];
    let mut report = TestReport::new(
        "registry_cases",
        "reference-router-kernel application registry: ReferenceRegistry (src/application/kernel/registry.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
