//! Data-driven suite for src/application/kernel/pattern_uri_kernel_registry.rs
//! (ADR 0004): the default UriKernelRegistry — registration (uri patterns,
//! formats, both), XOR within a dimension, AND across dimensions, first-match
//! wins, and the typed errors for invalid patterns / empty registrations.


use std::sync::Arc;

use dyn_rt_md_uri_router_kernel::application::kernel::PatternUriKernelRegistry;
use dyn_rt_md_uri_router_kernel::domain::kernel::UriKernelRegistry;
use dyn_rt_md_uri_router_kernel::error::MdUriRouterKernelError;
use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::{Uri, UriReference};

fn uri(input: &str) -> Uri {
    match parse(input).expect("test uri") {
        UriReference::Absolute(u) => u,
        _ => panic!("absolute"),
    }
}

/// find() as an Option<String> rendered for comparison.
fn find<R: UriKernelRegistry + ?Sized>(registry: &R, input: &str, format: &str) -> String {
    registry
        .find(&uri(input), format)
        .unwrap_or_else(|| "<none>".to_string())
}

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

#[test]
fn registry_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry.register_uri("dynrt://echo/**", "echo").unwrap();
                format!(
                    "{}|{}|{}",
                    find(&*registry, "dynrt://echo/run", "toml"),
                    find(&*registry, "dynrt://echo/a/b", "json"),
                    find(&*registry, "dynrt://ast/inspect", "toml")
                )
            },
            "echo|echo|<none>",
            test_title = "register_uri: ** pattern matches any depth under the authority"
        ),
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry.register_uri("dynrt://echo/run", "echo").unwrap();
                // absent ?query/#frag in the pattern = wildcard: any query/fragment matches
                format!(
                    "{}|{}|{}",
                    find(&*registry, "dynrt://echo/run", "toml"),
                    find(&*registry, "dynrt://echo/run?op=run#frag", "toml"),
                    find(&*registry, "dynrt://echo/run?op=stop", "toml")
                )
            },
            "echo|echo|echo",
            test_title = "pattern with only authority+path accepts ANY query+fragment (wildcard)"
        ),
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry
                    .register_uri("dynrt://echo/run?op=run", "echo")
                    .unwrap();
                format!(
                    "{}|{}",
                    find(&*registry, "dynrt://echo/run?op=run", "toml"),
                    find(&*registry, "dynrt://echo/run?op=stop", "toml")
                )
            },
            "echo|<none>",
            test_title = "pattern with ?query matches exactly when present"
        ),
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry.register_format("yaml", "yamlk").unwrap();
                format!(
                    "{}|{}",
                    find(&*registry, "dynrt://misc/note", "yaml"),
                    find(&*registry, "dynrt://misc/note", "toml")
                )
            },
            "yamlk|<none>",
            test_title = "register_format: format membership, any uri"
        ),
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry
                    .register(&["dynrt://ast/**"], &["toml"], "ast")
                    .unwrap();
                format!(
                    "{}|{}|{}",
                    find(&*registry, "dynrt://ast/inspect", "toml"),
                    find(&*registry, "dynrt://ast/inspect", "json"),
                    find(&*registry, "dynrt://echo/run", "toml")
                )
            },
            "ast|<none>|<none>",
            test_title = "both dimensions declared: AND across (uri pattern AND format)"
        ),
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry
                    .register(&["dynrt://a/x", "dynrt://b/y"], &[], "multi")
                    .unwrap();
                format!(
                    "{}|{}",
                    find(&*registry, "dynrt://a/x", "toml"),
                    find(&*registry, "dynrt://b/y", "json")
                )
            },
            "multi|multi",
            test_title = "XOR within uri_patterns: any one pattern matches"
        ),
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry.register(&[], &["toml", "json"], "fmt").unwrap();
                format!(
                    "{}|{}|{}",
                    find(&*registry, "dynrt://x/1", "toml"),
                    find(&*registry, "dynrt://x/2", "json"),
                    find(&*registry, "dynrt://x/3", "yaml")
                )
            },
            "fmt|fmt|<none>",
            test_title = "XOR within formats: membership"
        ),
        case!(
            || {
                let registry = Arc::new(PatternUriKernelRegistry::new());
                registry.register_uri("dynrt://h/**", "first").unwrap();
                registry
                    .register_uri("dynrt://h/special", "second")
                    .unwrap();
                format!(
                    "{}|{}",
                    find(&*registry, "dynrt://h/special", "toml"),
                    find(&*registry, "dynrt://h/other", "toml")
                )
            },
            "first|first",
            test_title = "first matching entry wins (registration order)"
        ),
        case!(
            || {
                let registry = PatternUriKernelRegistry::new();
                registry
                    .register_uri("1bad://x", "k")
                    .err()
                    .map(|e| match e {
                        MdUriRouterKernelError::InvalidPattern { value, .. } => {
                            format!("InvalidPattern:{value}")
                        }
                        other => format!("other:{other}"),
                    })
                    .unwrap_or_else(|| "no error".to_string())
            },
            "InvalidPattern:1bad://x",
            test_title = "invalid pattern string -> InvalidPattern with the value"
        ),
        case!(
            || {
                let registry = PatternUriKernelRegistry::new();
                registry
                    .register(&[], &[], "k")
                    .err()
                    .map(|e| match e {
                        MdUriRouterKernelError::InvalidRegistration { .. } => {
                            "InvalidRegistration".to_string()
                        }
                        other => format!("other:{other}"),
                    })
                    .unwrap_or_else(|| "no error".to_string())
            },
            "InvalidRegistration",
            test_title = "empty registration (no pattern, no format) -> InvalidRegistration"
        ),
        case!(
            || {
                let registry = PatternUriKernelRegistry::new();
                registry.register_uri("dynrt://echo/**", "echo").unwrap();
                format!("{}|{}", registry.len(), registry.is_empty())
            },
            "1|false",
            test_title = "len/is_empty"
        ),
    ];
    let mut report = TestReport::new(
        "registry_cases",
        "md-uri-router-kernel application: PatternUriKernelRegistry register/find (src/application/kernel/pattern_uri_kernel_registry.rs)",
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
