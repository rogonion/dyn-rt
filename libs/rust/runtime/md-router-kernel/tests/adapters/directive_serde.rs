//! Data-driven suite for src/adapters/directive_serde.rs (ADR 0004/0009):
//! constructing DirectiveKernelRequest definitions and serializing to/from
//! their directive markdown (toml primary, json/yaml via features, both tag
//! forms), plus round-trips over the shared .ipynb fixtures.

use dyn_rt_md_router_kernel::adapters::directive_serde::{
    from_cell, from_payload, to_fence, to_fence_url, to_payload,
};
use dyn_rt_md_router_kernel::domain::kernel::{DirectiveKernelRequest, KERNEL_CONFIG_KEY};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::code_cell_of;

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

fn def() -> DirectiveKernelRequest {
    DirectiveKernelRequest {
        name: Some("rust-fn".to_string()),
        tags: vec!["fn".to_string(), "local".to_string()],
        capabilities: vec!["stream".to_string()],
        format: "toml".to_string(),
        raw: String::new(),
    }
}

/// Compares two defs on their serde-relevant fields (format/raw are provenance).
fn same_def(a: &DirectiveKernelRequest, b: &DirectiveKernelRequest) -> bool {
    a.name == b.name && a.tags == b.tags && a.capabilities == b.capabilities
}

#[test]
fn directive_serde_cases() {
    let mut test_data: Vec<Case> = vec![
        case!(
            || to_fence(KERNEL_CONFIG_KEY, &def(), "toml").unwrap(),
            "```toml dynrt.md-router-kernel.config\nname = \"rust-fn\"\ntags = [\"fn\", \"local\"]\ncapabilities = [\"stream\"]\n```\n",
            test_title = "to_fence renders the toml config directive (spaced tag form)"
        ),
        case!(
            || to_fence_url(KERNEL_CONFIG_KEY, &def(), "toml").unwrap(),
            "```toml?dynrt=md-router-kernel.config\nname = \"rust-fn\"\ntags = [\"fn\", \"local\"]\ncapabilities = [\"stream\"]\n```\n",
            test_title = "to_fence_url renders the url-like tag form"
        ),
        case!(
            || {
                let fence = to_fence(KERNEL_CONFIG_KEY, &def(), "toml").unwrap();
                let back = from_cell::<DirectiveKernelRequest>(&fence, KERNEL_CONFIG_KEY)
                    .unwrap()
                    .unwrap();
                same_def(&def(), &back).to_string()
            },
            "true",
            test_title = "round-trip toml: def -> fence -> from_cell -> same def"
        ),
        case!(
            || {
                let fence = to_fence_url(KERNEL_CONFIG_KEY, &def(), "toml").unwrap();
                let back = from_cell::<DirectiveKernelRequest>(&fence, KERNEL_CONFIG_KEY)
                    .unwrap()
                    .unwrap();
                same_def(&def(), &back).to_string()
            },
            "true",
            test_title = "round-trip url-like tag form parses identically"
        ),
        case!(
            || {
                // empty tags/capabilities are skipped in the payload
                let sparse = DirectiveKernelRequest {
                    name: Some("dynrt".to_string()),
                    ..Default::default()
                };
                to_payload(&sparse, "toml").unwrap()
            },
            "name = \"dynrt\"\n",
            test_title = "empty tags/capabilities are omitted from the payload"
        ),
        case!(
            || {
                let code = "```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n```\n";
                from_cell::<DirectiveKernelRequest>(code, KERNEL_CONFIG_KEY)
                    .unwrap()
                    .is_none()
                    .to_string()
            },
            "true",
            test_title = "from_cell with a different key present returns None"
        ),
        case!(
            || {
                let code = "no snippets at all\n";
                from_cell::<DirectiveKernelRequest>(code, KERNEL_CONFIG_KEY)
                    .unwrap()
                    .is_none()
                    .to_string()
            },
            "true",
            test_title = "from_cell with no directives returns None"
        ),
        case!(
            || {
                let code = "```toml dynrt.md-router-kernel.config\nname = \n```\n";
                from_cell::<DirectiveKernelRequest>(code, KERNEL_CONFIG_KEY)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
                    .contains("kernel config parse error (toml)")
                    .to_string()
            },
            "true",
            test_title = "malformed payload is a ConfigParse error naming the format"
        ),
        case!(
            || {
                // fixture round-trip: parse the shared ipynb cell, re-render, re-parse
                let (_id, code) = code_cell_of("echo-by-tags.ipynb");
                let first = from_cell::<DirectiveKernelRequest>(&code, KERNEL_CONFIG_KEY)
                    .unwrap()
                    .unwrap();
                let fence = to_fence(KERNEL_CONFIG_KEY, &first, "toml").unwrap();
                let second = from_cell::<DirectiveKernelRequest>(&fence, KERNEL_CONFIG_KEY)
                    .unwrap()
                    .unwrap();
                format!("{}|{}", first.tags.join(","), same_def(&first, &second))
            },
            "demo|true",
            test_title =
                "fixture cell (echo-by-tags.ipynb) parses, re-renders, re-parses identically"
        ),
    ];
    #[cfg(feature = "json")]
    test_data.push(case!(
        || {
            let payload = to_payload(&def(), "json").unwrap();
            let back = from_payload::<DirectiveKernelRequest>("json", &payload).unwrap();
            same_def(&def(), &back).to_string()
        },
        "true",
        test_title = "round-trip json payload (feature json)"
    ));
    #[cfg(feature = "json")]
    test_data.push(case!(
        || {
            // def as plain data (serde_json::Value) and back — the "directive
            // definition as props" direction
            let value = serde_json::to_value(def()).unwrap();
            let back: DirectiveKernelRequest = serde_json::from_value(value).unwrap();
            same_def(&def(), &back).to_string()
        },
        "true",
        test_title = "round-trip via serde_json::Value (def as data, not markdown)"
    ));
    #[cfg(feature = "yaml")]
    test_data.push(case!(
        || {
            let fence = to_fence(KERNEL_CONFIG_KEY, &def(), "yaml").unwrap();
            let back = from_cell::<DirectiveKernelRequest>(&fence, KERNEL_CONFIG_KEY)
                .unwrap()
                .unwrap();
            same_def(&def(), &back).to_string()
        },
        "true",
        test_title = "round-trip yaml fence (feature yaml)"
    ));
    let mut report = TestReport::new(
        "directive_serde_cases",
        "md-router-kernel adapters directive_serde: DirectiveKernelRequest <-> directive markdown (src/adapters/directive_serde.rs)",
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
