//! Data-driven suite for src/adapters/envelope_cache.rs (ADR 0004): the
//! `dynrt.directives` envelope-metadata cache round-trip (write -> read), and
//! absent/malformed behavior.

use dyn_rt_md_directive::application::extract;
use dyn_rt_md_uri_router_kernel::adapters::envelope_cache::{cache_directives, cached_directives};
use dyn_rt_md_uri_router_kernel::domain::kernel::DIRECTIVES_CACHE_KEY;
use dyn_rt_reflect::{EntityMap, box_reflect};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::code_cell_of;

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

#[tokio::test]
async fn envelope_cache_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let (_id, code) = code_cell_of("multi-directive.ipynb");
                let set = extract(&code).unwrap();
                let mut metadata = EntityMap::new();
                cache_directives(&mut metadata, &set).unwrap();
                let raw = metadata.get_str(DIRECTIVES_CACHE_KEY).unwrap().to_string();
                let back = cached_directives(&metadata).expect("cache reads back");
                format!(
                    "raw={:?} len={} uris={:?}",
                    raw,
                    back.len(),
                    back.iter()
                        .map(|d| d.uri.to_uri_string())
                        .collect::<Vec<_>>()
                )
            },
            "raw=\"[{\\\"uri\\\":\\\"dynrt://echo/run\\\",\\\"format\\\":\\\"toml\\\",\\\"body\\\":\\\"one\\\"},{\\\"uri\\\":\\\"dynrt://ast/inspect\\\",\\\"format\\\":\\\"json\\\",\\\"body\\\":\\\"{\\\\\\\"two\\\\\\\": 2}\\\"}]\" len=2 uris=[\"dynrt://echo/run\", \"dynrt://ast/inspect\"]",
            test_title =
                "write then read round-trips the parsed directives (JSON under dynrt.directives)"
        ),
        case!(
            async {
                let metadata = EntityMap::new();
                format!("{:?}", cached_directives(&metadata).map(|s| s.len()))
            },
            "None",
            test_title = "absent key -> None (callers parse the code themselves)"
        ),
        case!(
            async {
                let mut metadata = EntityMap::new();
                metadata.insert(DIRECTIVES_CACHE_KEY, box_reflect("not json".to_string()));
                format!("{:?}", cached_directives(&metadata).map(|s| s.len()))
            },
            "None",
            test_title = "malformed JSON -> None"
        ),
    ];
    let mut report = TestReport::new(
        "envelope_cache_cases",
        "md-uri-router-kernel adapters: envelope directives cache round-trip (src/adapters/envelope_cache.rs)",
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
