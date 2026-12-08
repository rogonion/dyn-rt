//! Data-driven suite for the DirectiveKernelRequest data shape's (de)serialization
//! through the GENERIC directive machinery of dyn-rt-md-directive-old
//! (`dyn_rt_md_directive_old::adapters::directive_serde`): constructing the def and
//! serializing to/from directive markdown (toml primary, json/yaml via features,
//! both tag forms), plus round-trips over the shared .ipynb fixtures. The
//! md-router-kernel crate itself owns only the DirectiveKernelRequest shape and
//! the KERNEL_CONFIG_KEY.

#[cfg(feature = "json")]
use dyn_rt_md_directive_old::adapters::directive_serde::from_payload;
use dyn_rt_md_directive_old::adapters::directive_serde::{
    DirectiveExt, extract_first, fence_of, fence_url_of, to_payload,
};
use dyn_rt_md_directive_old::application::DirectiveManager;
use dyn_rt_md_directive_old::domain::DirectiveKey;
use dyn_rt_md_router_kernel_old::domain::kernel::{DirectiveKernelRequest, KERNEL_CONFIG_KEY};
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

fn config_key() -> DirectiveKey {
    DirectiveKey::parse(KERNEL_CONFIG_KEY).expect("valid key")
}

/// Parses cell markdown and extracts the first KERNEL_CONFIG_KEY directive cast
/// to DirectiveKernelRequest (the from_cell equivalent via md-directive-old).
fn from_cell(
    code: &str,
) -> Result<Option<DirectiveKernelRequest>, dyn_rt_md_directive_old::MdDirectivesError> {
    let manager = DirectiveManager::from_code(code)?;
    extract_first(&manager, KERNEL_CONFIG_KEY)
}

/// Compares two defs on their serde-relevant fields (format/raw are provenance).
fn same_def(a: &DirectiveKernelRequest, b: &DirectiveKernelRequest) -> bool {
    a.name == b.name && a.tags == b.tags && a.capabilities == b.capabilities
}

#[test]
fn directive_serde_cases() {
    #[allow(unused_mut)]
    let mut test_data: Vec<Case> = vec![
        case!(
            || fence_of(&config_key(), &def(), "toml").unwrap(),
            "```toml dynrt.md-router-kernel.config\nname = \"rust-fn\"\ntags = [\"fn\", \"local\"]\ncapabilities = [\"stream\"]\n```\n",
            test_title = "fence_of renders the toml config directive (spaced tag form)"
        ),
        case!(
            || fence_url_of(&config_key(), &def(), "toml").unwrap(),
            "```toml?dynrt=md-router-kernel.config\nname = \"rust-fn\"\ntags = [\"fn\", \"local\"]\ncapabilities = [\"stream\"]\n```\n",
            test_title = "fence_url_of renders the url-like tag form"
        ),
        case!(
            || {
                let fence = fence_of(&config_key(), &def(), "toml").unwrap();
                let back = from_cell(&fence).unwrap().unwrap();
                same_def(&def(), &back).to_string()
            },
            "true",
            test_title = "round-trip toml: def -> fence -> from_cell -> same def"
        ),
        case!(
            || {
                let fence = fence_url_of(&config_key(), &def(), "toml").unwrap();
                let back = from_cell(&fence).unwrap().unwrap();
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
                from_cell(code).unwrap().is_none().to_string()
            },
            "true",
            test_title = "from_cell with a different key present returns None"
        ),
        case!(
            || {
                let code = "no snippets at all\n";
                from_cell(code).unwrap().is_none().to_string()
            },
            "true",
            test_title = "from_cell with no directives returns None"
        ),
        case!(
            || {
                let code = "```toml dynrt.md-router-kernel.config\nname = \n```\n";
                from_cell(code)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
                    .contains("payload parse error (toml)")
                    .to_string()
            },
            "true",
            test_title = "malformed payload is a PayloadParse error naming the format"
        ),
        case!(
            || {
                // fixture round-trip: parse the shared ipynb cell, re-render, re-parse
                let (_id, code) = code_cell_of("echo-by-tags.ipynb");
                let first = from_cell(&code).unwrap().unwrap();
                let fence = fence_of(&config_key(), &first, "toml").unwrap();
                let second = from_cell(&fence).unwrap().unwrap();
                format!("{}|{}", first.tags.join(","), same_def(&first, &second))
            },
            "demo|true",
            test_title =
                "fixture cell (echo-by-tags.ipynb) parses, re-renders, re-parses identically"
        ),
        case!(
            || {
                // cast() on a directive extracted from a fixture cell, and the
                // manager query used by the kernel (first config snippet wins)
                let (_id, code) = code_cell_of("echo-by-name.ipynb");
                let manager = DirectiveManager::from_code(&code).unwrap();
                let req: DirectiveKernelRequest = manager
                    .get(KERNEL_CONFIG_KEY)
                    .expect("config directive")
                    .cast()
                    .expect("cast");
                format!("{}|{}", req.name.unwrap(), req.capabilities.join(","))
            },
            "echo|stream",
            test_title = "fixture echo-by-name.ipynb: manager.get(config key).cast::<DirectiveKernelRequest>()"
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
            let fence = fence_of(&config_key(), &def(), "yaml").unwrap();
            let back = from_cell(&fence).unwrap().unwrap();
            same_def(&def(), &back).to_string()
        },
        "true",
        test_title = "round-trip yaml fence (feature yaml)"
    ));
    let mut report = TestReport::new(
        "directive_serde_cases",
        "md-router-kernel DirectiveKernelRequest <-> directive markdown via dyn-rt-md-directive-old' adapters::directive_serde (shape: src/domain/kernel.rs)",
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
