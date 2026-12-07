//! Data-driven suite for src/application/kernel/invoke.rs (ADR 0004/0009):
//! `parse_lookup` over the shared `.ipynb` fixtures — explicit vs default db
//! type, op defaulting/validation, the provider-section requirement, and the
//! url-like `?dynrt=` info-string tag form.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_reference_router_kernel::application::kernel::parse_lookup;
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

/// Runs parse_lookup over a fixture's code cell: `db_type|op|format|has_key`.
fn parsed(fixture: &str, default_db: Option<&str>) -> String {
    let parser = ComrakParser::new();
    let (_cell_id, code) = code_cell_of(fixture);
    match parse_lookup(&parser, &code, default_db) {
        Ok(request) => format!(
            "{}|{}|{}|{}",
            request.db_type,
            request.op,
            request.params_format,
            request.params_raw.contains("key = \"$.refs")
        ),
        Err(err) => format!("err:{err}"),
    }
}

#[test]
fn parse_lookup_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || parsed("lookup-resolve.ipynb", None),
            "jsonpath|resolve|toml|true",
            test_title = "explicit reference_db_type, op defaults to resolve"
        ),
        case!(
            || parsed("lookup-run.ipynb", None),
            "jsonpath|run|toml|true",
            test_title = "op = run is read through"
        ),
        case!(
            || parsed("lookup-default-db.ipynb", Some("jsonpath")),
            "jsonpath|run|toml|true",
            test_title = "no reference_db_type: the kernel's default db fills in"
        ),
        case!(
            || parsed("lookup-default-db.ipynb", None),
            "err:no reference_db_type in lookup and no default db configured",
            test_title = "no reference_db_type and no default db: NoDefaultDb"
        ),
        case!(
            || parsed("unknown-db.ipynb", None),
            "sparql|resolve|sparql|false",
            test_title = "another db type parses fine (with its own provider section); the registry rejects it later"
        ),
        case!(
            || parsed("missing-section.ipynb", None),
            "err:lookup names the db type but the provider-params section 'reference-router-kernel.lookup.jsonpath' is missing",
            test_title =
                "db type named but provider-params section missing: MissingProviderSection"
        ),
        case!(
            || {
                let parser = ComrakParser::new();
                let code = "```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\nop = \"delete\"\n```\n";
                parse_lookup(&parser, code, None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: unknown op 'delete' (expected resolve|run)",
            test_title = "unknown op is rejected"
        ),
        case!(
            || {
                let parser = ComrakParser::new();
                parse_lookup(&parser, "just some prose, no snippets\n", None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: no dynrt.reference-router-kernel.lookup snippet in cell",
            test_title = "a cell without a lookup snippet is a parse error"
        ),
        case!(
            || {
                let parser = ComrakParser::new();
                let code = "```toml?dynrt=reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\n```\n\n```toml dynrt.reference-router-kernel.lookup.jsonpath\nkey = \"$.refs.add\"\n```\n";
                match parse_lookup(&parser, code, None) {
                    Ok(request) => format!(
                        "{}|{}|{}|{}",
                        request.db_type,
                        request.op,
                        request.params_format,
                        request.params_raw.contains("key = \"$.refs.add\"")
                    ),
                    Err(err) => format!("err:{err}"),
                }
            },
            "jsonpath|resolve|toml|true",
            test_title =
                "url-like info-string tag (```toml?dynrt=...) parses the same as the spaced form"
        ),
    ];
    let mut report = TestReport::new(
        "parse_lookup_cases",
        "reference-router-kernel application invoke: parse_lookup (src/application/kernel/invoke.rs)",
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
