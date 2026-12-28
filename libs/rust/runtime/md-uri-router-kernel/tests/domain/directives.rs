//! Data-driven suite for src/domain/directives.rs (ADR 0004/0009):
//! extraction, stamp building/reading, first-un-stamped selection, AST stamp
//! insertion + re-render, and strip_stamped. Fixtures live in
//! `libs/testdata/md-uri-router-kernel/` (ADR 0004 tier 2).

use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_directive::domain::same_target;
use dyn_rt_md_uri_router_kernel::domain::directives::{
    all_stamped, extract_cell, first_unstamped, insert_stamp, render_cell, stamp_chains,
    stamp_directive, stamp_targets, stamped_directives, stamped_matching, strip_stamped, unstamped,
    unstamped_matching,
};
use dyn_rt_md_uri_router_kernel::domain::kernel::{
    STAMP_END_COMMENT, STAMP_START_COMMENT, stamp_uri,
};
use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::UriReference;
use std::future::Future;
use std::pin::Pin;

use crate::common::{code_cell_of, parser};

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

/// Parses a cell's code into a Directives set via extract_cell.
fn cell_of(fixture: &str) -> String {
    let (_id, code) = code_cell_of(fixture);
    let set = extract_cell(&parser(), &code).expect("extract");
    format!(
        "len={} uris={:?} formats={:?}",
        set.len(),
        set.iter()
            .map(|d| d.uri.to_uri_string())
            .collect::<Vec<_>>(),
        set.iter().map(|d| d.format.clone()).collect::<Vec<_>>()
    )
}

/// Stamps the first un-stamped directive of a fixture's cell and re-renders it.
fn stamped_render(fixture: &str, chain: &[&str]) -> String {
    let (_id, code) = code_cell_of(fixture);
    let p = parser();
    let arena: Arena<AstNode> = Arena::new();
    let mut collector = dyn_rt_md_directive::application::DirectiveCollector::default();
    let root =
        dyn_rt_comrak_markdown::application::parse_with(&p, &arena, &code, &mut [&mut collector])
            .expect("parse");
    let set = dyn_rt_md_directive::application::Directives::from_directives(collector.directives);
    let first = first_unstamped(&set).expect("first").clone();
    let chain: Vec<String> = chain.iter().map(|s| s.to_string()).collect();
    let stamp = stamp_directive(&chain, &first.uri);
    insert_stamp(&arena, root, &first, &stamp).expect("insert");
    render_cell(&p, &arena, root).expect("render")
}

#[tokio::test]
async fn extraction_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async { cell_of("echo-by-uri.ipynb") },
            "len=1 uris=[\"dynrt://echo/run\"] formats=[\"toml\"]",
            test_title = "fixture echo-by-uri: one toml directive at dynrt://echo/run"
        ),
        case!(
            async { cell_of("plain.ipynb") },
            "len=0 uris=[] formats=[]",
            test_title = "fixture plain: no directives"
        ),
        case!(
            async { cell_of("multi-directive.ipynb") },
            "len=2 uris=[\"dynrt://echo/run\", \"dynrt://ast/inspect\"] formats=[\"toml\", \"json\"]",
            test_title = "fixture multi-directive: two directives in document order"
        ),
        case!(
            async {
                let (_id, code) = code_cell_of("echo-by-uri.ipynb");
                let set = extract(&code).unwrap();
                let d = set.iter().next().unwrap();
                format!("has_body={} body={:?}", d.has_body(), d.body)
            },
            "has_body=true body=Some(\"payload = \\\"hello echo\\\"\")",
            test_title = "directive body is the fenced literal (trimmed)"
        ),
    ];
    let mut report = TestReport::new(
        "extraction_cases",
        "md-uri-router-kernel domain: extract_cell over ipynb fixtures (src/domain/directives.rs)",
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

#[tokio::test]
async fn stamp_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let target = match parse("dynrt://echo/run").unwrap() {
                    UriReference::Absolute(u) => u,
                    _ => panic!(),
                };
                let stamp = stamp_directive(&["inst-1".to_string(), "inst-2".to_string()], &target);
                let fence = stamp.to_fence();
                // round-trip: the rendered fence parses back to the same stamp
                let set = extract(&fence).unwrap();
                let back = set.iter().next().unwrap();
                format!(
                    "fence={:?} same_target={} chain={:?} target={:?}",
                    fence.trim(),
                    same_target(&back.uri, stamp_uri()),
                    stamp_chains(&set),
                    stamp_targets(&set)
                )
            },
            "fence=\"```text dynrt://md-uri-router-kernel/proxied-by?chain=inst-1,inst-2&target=dynrt://echo/run\\n```\" same_target=true chain=[[\"inst-1\", \"inst-2\"]] target=[\"dynrt://echo/run\"]",
            test_title =
                "stamp_directive: pure-URI fence with chain + target query params, round-trips"
        ),
        case!(
            async {
                let rendered = stamped_render("multi-directive.ipynb", &["inst-1"]);
                let has_start = rendered.contains(STAMP_START_COMMENT);
                let has_end = rendered.contains(STAMP_END_COMMENT);
                // comrak renders fences as "``` toml …" (space after the backticks)
                let stamp_uri_text =
                    "dynrt://md-uri-router-kernel/proxied-by?chain=inst-1&target=dynrt://echo/run";
                let has_stamp = rendered.contains(stamp_uri_text);
                // order: start comment, echo fence, stamp, end comment, then the ast fence
                let i_start = rendered.find(STAMP_START_COMMENT).unwrap();
                let i_echo = rendered.find("dynrt://echo/run\n").unwrap();
                let i_stamp = rendered.find(stamp_uri_text).unwrap();
                let i_end = rendered.find(STAMP_END_COMMENT).unwrap();
                let i_ast = rendered.find("dynrt://ast/inspect").unwrap();
                let ordered =
                    i_start < i_echo && i_echo < i_stamp && i_stamp < i_end && i_end < i_ast;
                // the rest of the cell survives the re-render
                let keeps_prose = rendered.contains("First echo, then ast:");
                format!(
                    "start={has_start} end={has_end} stamp={has_stamp} ordered={ordered} prose={keeps_prose}"
                )
            },
            "start=true end=true stamp=true ordered=true prose=true",
            test_title = "insert_stamp + render_cell: stamp right next to the first directive, boundary comments around, whole cell re-rendered"
        ),
        case!(
            async {
                let rendered = stamped_render("multi-directive.ipynb", &["inst-1"]);
                let set = extract(&rendered).unwrap();
                let first = first_unstamped(&set).map(|d| d.uri.to_uri_string());
                let stamped: Vec<String> = stamped_directives(&set)
                    .map(|s| {
                        format!(
                            "{}<-chain:{}",
                            s.directive.uri.to_uri_string(),
                            s.chain.join("+")
                        )
                    })
                    .collect();
                format!(
                    "first_unstamped={:?} all_stamped={} stamped={:?}",
                    first,
                    all_stamped(&set),
                    stamped
                )
            },
            "first_unstamped=Some(\"dynrt://ast/inspect\") all_stamped=false stamped=[\"dynrt://echo/run<-chain:inst-1\"]",
            test_title = "after stamping the first directive, first_unstamped hops to the next one"
        ),
        case!(
            async {
                // stamp both directives of multi-directive.ipynb -> all stamped
                let mut code = stamped_render("multi-directive.ipynb", &["inst-1"]);
                let p = parser();
                let arena: Arena<AstNode> = Arena::new();
                let mut collector = dyn_rt_md_directive::application::DirectiveCollector::default();
                let root = dyn_rt_comrak_markdown::application::parse_with(
                    &p,
                    &arena,
                    &code,
                    &mut [&mut collector],
                )
                .unwrap();
                let set = dyn_rt_md_directive::application::Directives::from_directives(
                    collector.directives,
                );
                let second = first_unstamped(&set).unwrap().clone();
                let stamp =
                    stamp_directive(&["inst-1".to_string(), "inst-2".to_string()], &second.uri);
                insert_stamp(&arena, root, &second, &stamp).unwrap();
                code = render_cell(&p, &arena, root).unwrap();
                let set2 = extract(&code).unwrap();
                format!(
                    "all_stamped={} unstamped={} chains={:?}",
                    all_stamped(&set2),
                    unstamped(&set2).count(),
                    stamp_chains(&set2)
                )
            },
            "all_stamped=true unstamped=0 chains=[[\"inst-1\"], [\"inst-1\", \"inst-2\"]]",
            test_title = "stamping every directive leaves nothing to route (all_stamped)"
        ),
        case!(
            async {
                let rendered = stamped_render("multi-directive.ipynb", &["inst-1"]);
                let stripped = strip_stamped(&parser(), &rendered).unwrap();
                format!(
                    "no_stamp_markers={} echo_fence_gone={} ast_fence_kept={} prose_kept={}",
                    !stripped.contains("dynrt-stamp"),
                    !stripped.contains("dynrt://echo/run"),
                    stripped.contains("dynrt://ast/inspect"),
                    stripped.contains("First echo, then ast:")
                )
            },
            "no_stamp_markers=true echo_fence_gone=true ast_fence_kept=true prose_kept=true",
            test_title = "strip_stamped removes the stamped section (boundary + fences) and re-renders the rest"
        ),
        case!(
            async {
                let (_id, code) = code_cell_of("stamped-echo.ipynb");
                let set = extract_cell(&parser(), &code).unwrap();
                let first = first_unstamped(&set).map(|d| d.uri.to_uri_string());
                let stamped: Vec<String> = stamped_directives(&set)
                    .map(|s| {
                        format!(
                            "{}@#{}<-{}",
                            s.directive.uri.to_uri_string(),
                            s.index,
                            s.chain.join("+")
                        )
                    })
                    .collect();
                format!(
                    "first={:?} stamped={:?} all_stamped={}",
                    first,
                    stamped,
                    all_stamped(&set)
                )
            },
            "first=Some(\"dynrt://ast/inspect\") stamped=[\"dynrt://echo/run@#0<-inst-fixture-1\"] all_stamped=false",
            test_title = "fixture stamped-echo.ipynb: pre-stamped echo directive skipped, first un-stamped is ast"
        ),
        case!(
            async {
                let (_id, code) = code_cell_of("all-stamped.ipynb");
                let set = extract_cell(&parser(), &code).unwrap();
                format!(
                    "all_stamped={} unstamped={} first={:?} chains={:?}",
                    all_stamped(&set),
                    unstamped(&set).count(),
                    first_unstamped(&set).map(|d| d.uri.to_uri_string()),
                    stamp_chains(&set)
                )
            },
            "all_stamped=true unstamped=0 first=None chains=[[\"inst-fixture-1\"], [\"inst-fixture-1\", \"inst-fixture-2\"]]",
            test_title =
                "fixture all-stamped.ipynb: every directive stamped, multi-id chain read back"
        ),
        case!(
            async {
                let (_id, code) = code_cell_of("all-stamped.ipynb");
                let stripped = strip_stamped(&parser(), &code).unwrap();
                format!(
                    "markers_left={} echo_left={} ast_left={}",
                    stripped.contains("dynrt-stamp"),
                    stripped.contains("dynrt://echo/run"),
                    stripped.contains("dynrt://ast/inspect")
                )
            },
            "markers_left=false echo_left=false ast_left=false",
            test_title =
                "fixture all-stamped.ipynb: strip_stamped removes both stamped sections entirely"
        ),
        case!(
            async {
                let (_id, code) = code_cell_of("stamp-chain.ipynb");
                let set = extract_cell(&parser(), &code).unwrap();
                format!(
                    "first={:?} chains={:?}",
                    first_unstamped(&set).map(|d| d.uri.to_uri_string()),
                    stamp_chains(&set)
                )
            },
            "first=Some(\"dynrt://echo/run\") chains=[[\"inst-a\", \"inst-b\", \"inst-c\"]]",
            test_title = "fixture stamp-chain.ipynb: comma-separated chain parsed in hop order"
        ),
        case!(
            async {
                // duplicate tags: same uri+format twice (different bodies), once with another format
                let code = "```toml dynrt://echo/run\none\n```\n\n```toml dynrt://echo/run\ntwo\n```\n\n```json dynrt://echo/run\n{}\n```\n";
                let set = extract_cell(&parser(), code).unwrap();
                let bodies: Vec<String> = unstamped_matching(&set, "dynrt://echo/run", "toml")
                    .filter_map(|d| d.body.clone())
                    .collect();
                let json_count = unstamped_matching(&set, "dynrt://echo/run", "json").count();
                let other = unstamped_matching(&set, "dynrt://ast/inspect", "toml").count();
                let with_query =
                    unstamped_matching(&set, "dynrt://echo/run?op=run#f", "toml").count();
                format!(
                    "bodies={:?} json={} other={} query_wildcard={}",
                    bodies, json_count, other, with_query
                )
            },
            "bodies=[\"one\", \"two\"] json=1 other=0 query_wildcard=2",
            test_title = "unstamped_matching by uri+format: duplicates both found, query/fragment in the search uri are wildcards"
        ),
        case!(
            async {
                // stamp the first echo directive, then search stamped side by uri+format
                let code =
                    "```toml dynrt://echo/run\none\n```\n\n```json dynrt://echo/run\n{}\n```\n";
                let rendered = {
                    let p = parser();
                    let arena: Arena<AstNode> = Arena::new();
                    let mut collector =
                        dyn_rt_md_directive::application::DirectiveCollector::default();
                    let root = dyn_rt_comrak_markdown::application::parse_with(
                        &p,
                        &arena,
                        code,
                        &mut [&mut collector],
                    )
                    .unwrap();
                    let set = dyn_rt_md_directive::application::Directives::from_directives(
                        collector.directives,
                    );
                    let first = first_unstamped(&set).unwrap().clone();
                    let target = first.uri.clone();
                    let stamp = stamp_directive(&["inst-1".to_string()], &target);
                    insert_stamp(&arena, root, &first, &stamp).unwrap();
                    render_cell(&p, &arena, root).unwrap()
                };
                let set2 = extract_cell(&parser(), &rendered).unwrap();
                let stamped_toml: Vec<String> = stamped_matching(&set2, "dynrt://echo/run", "toml")
                    .map(|s| {
                        s.directive.body.clone().unwrap_or_default() + "|" + &s.chain.join("+")
                    })
                    .collect();
                let stamped_json = stamped_matching(&set2, "dynrt://echo/run", "json").count();
                let unstamped_toml = unstamped_matching(&set2, "dynrt://echo/run", "toml").count();
                format!(
                    "stamped_toml={:?} stamped_json={} unstamped_toml={}",
                    stamped_toml, stamped_json, unstamped_toml
                )
            },
            "stamped_toml=[\"one|inst-1\"] stamped_json=0 unstamped_toml=0",
            test_title = "stamped_matching by uri+format: only the stamped occurrence's format matches; same uri+format duplicates share the stamp"
        ),
    ];
    let mut report = TestReport::new(
        "stamp_cases",
        "md-uri-router-kernel domain: stamp build/insert/read/strip (src/domain/directives.rs)",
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
