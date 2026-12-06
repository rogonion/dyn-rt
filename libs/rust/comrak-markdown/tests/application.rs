//! Data-driven suite for the comrak-markdown module's APPLICATION layer
//! (ADR 0004/0009): src/application.rs — parse/render, render_stream, and the
//! parse_with post-processor loop over the tree.

mod common;

use std::cell::RefCell;

use common::{child_kinds, kind, parse, parser, render, text_of};
use comrak::arena_tree::Node;
use comrak::nodes::{Ast, LineColumn, NodeValue};
use dyn_rt_comrak_markdown::application;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, PostProcessor};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Uppercases every Text node in the tree.
struct UpperCaseText;
impl PostProcessor for UpperCaseText {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        if let NodeValue::Text(t) = &mut node.data.borrow_mut().value {
            *t = t.to_uppercase();
        }
    }
}

/// Expands every heading into heading + marker paragraph (insert_after).
struct ExpandHeadings;
impl PostProcessor for ExpandHeadings {
    fn process_node<'a>(&mut self, arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        if matches!(node.data.borrow().value, NodeValue::Heading(_)) {
            let level = match &node.data.borrow().value {
                NodeValue::Heading(h) => h.level,
                _ => 0,
            };
            let para = arena.alloc(Node::new(RefCell::new(Ast::new(
                NodeValue::Paragraph,
                LineColumn { line: 0, column: 0 },
            ))));
            let text = arena.alloc(Node::new(RefCell::new(Ast::new(
                NodeValue::Text(format!("(h{level} seen)")),
                LineColumn { line: 0, column: 0 },
            ))));
            para.append(text);
            node.insert_after(para);
        }
    }
}

struct AppCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! app_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        AppCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn application_cases() {
    let test_data: Vec<AppCase> = vec![
        app_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "# Title\n\nHello *world*\n");
                let kinds = child_kinds(root);
                format!("{}|{}", kinds.len(), kinds.join(","))
            },
            "2|heading,paragraph",
            test_title = "parse: heading + paragraph children of the document"
        ),
        app_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "# Title\n\nHello *world*\n");
                render(&arena, root)
            },
            "# Title\n\nHello *world*\n",
            test_title = "render round-trips a parsed document"
        ),
        app_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "a\n\nb\n\n");
                let chunks: Vec<String> = application::render_stream(&parser(), &arena, root)
                    .map(|c| c.unwrap())
                    .collect();
                format!("{}|{}", chunks.len(), chunks.concat())
            },
            "2|a\nb\n",
            test_title = "render_stream yields one chunk per top-level block"
        ),
        app_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let mut upper = UpperCaseText;
                let root = application::parse_with(&parser(), &arena, "hello\n", &mut [&mut upper])
                    .unwrap();
                text_of(root)
            },
            "HELLO",
            test_title = "parse_with: hook rewrites text nodes in place"
        ),
        app_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let mut expand = ExpandHeadings;
                let root =
                    application::parse_with(&parser(), &arena, "# T\n\nx\n", &mut [&mut expand])
                        .unwrap();
                let kinds = child_kinds(root);
                let marker = text_of(root.children().nth(1).unwrap());
                format!("{}|{}", kinds.join(","), marker.trim())
            },
            "heading,paragraph,paragraph|(h1 seen)",
            test_title = "parse_with: hook expands a heading into two blocks via insert_after"
        ),
        app_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "text\n\n<!-- dynrt:demo {} -->\n\nmore\n");
                let kinds = child_kinds(root);
                kinds.join(",")
            },
            "paragraph,html_block,paragraph",
            test_title = "html comment block is a first-class HtmlBlock node"
        ),
        app_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "- a\n- b\n");
                let list = root.children().next().unwrap();
                let item_count = list.children().count();
                match &list.data.borrow().value {
                    NodeValue::List(l) => format!(
                        "{}|start={}|{:?}|items={item_count}",
                        kind(list),
                        l.start,
                        l.list_type
                    ),
                    _ => "not a list".to_string(),
                }
            },
            "list|start=1|Bullet|items=2",
            test_title = "list parses with item count and bullet type"
        ),
    ];

    let mut report = TestReport::new(
        "application_cases",
        "comrak-markdown application: parse/render/stream/parse_with (src/application.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {got:?}", case.expected));
        }
    }
    report.finish();
}
