//! Data-driven suite for the comrak-markdown module's DOMAIN layer
//! (ADR 0004/0009): src/domain.rs — the AST re-export (Document alias,
//! arena-built trees) and the PostProcessor port's default (no-op). No
//! adapter needed: trees are built by hand in an arena.

use std::cell::RefCell;

use comrak::arena_tree::Node;
use comrak::nodes::{Ast, LineColumn, NodeValue};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, Document, PostProcessor};
use dyn_rt_test_support::{TestReport, new_test_title};

fn alloc<'a>(arena: &'a Arena<AstNode<'a>>, value: NodeValue) -> &'a AstNode<'a> {
    arena.alloc(Node::new(RefCell::new(Ast::new(
        value,
        LineColumn { line: 0, column: 0 },
    ))))
}

struct PassThrough;
impl PostProcessor for PassThrough {}

struct DomainCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! domain_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        DomainCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn domain_cases() {
    let test_data: Vec<DomainCase> = vec![
        domain_case!(
            || {
                // build a tree by hand: Document > Paragraph > Text("hi")
                let arena: Arena<AstNode> = Arena::new();
                let doc: &Document = alloc(&arena, NodeValue::Document);
                let para = alloc(&arena, NodeValue::Paragraph);
                let text = alloc(&arena, NodeValue::Text("hi".to_string()));
                para.append(text);
                doc.append(para);
                let kinds: Vec<String> = doc
                    .children()
                    .flat_map(|p| {
                        p.children().map(|c| match &c.data.borrow().value {
                            NodeValue::Text(t) => t.clone(),
                            _ => "?".to_string(),
                        })
                    })
                    .collect();
                format!(
                    "{}|{}",
                    doc.data.borrow().value == NodeValue::Document,
                    kinds.join(",")
                )
            },
            "true|hi",
            test_title = "arena-built Document tree: append links nodes, value readable"
        ),
        domain_case!(
            || {
                // default PostProcessor is a no-op and receives arena+node
                let arena: Arena<AstNode> = Arena::new();
                let doc = alloc(&arena, NodeValue::Document);
                let mut proc = PassThrough;
                proc.process_node(&arena, doc);
                format!("{}", doc.children().count())
            },
            "0",
            test_title = "default PostProcessor::process_node is a no-op"
        ),
        domain_case!(
            || {
                // tree mutation in place: insert_after adds a sibling
                let arena: Arena<AstNode> = Arena::new();
                let doc = alloc(&arena, NodeValue::Document);
                let a = alloc(&arena, NodeValue::Paragraph);
                let b = alloc(&arena, NodeValue::ThematicBreak);
                doc.append(a);
                a.insert_after(b);
                let kinds: Vec<&str> = doc
                    .children()
                    .map(|c| match &c.data.borrow().value {
                        NodeValue::Paragraph => "p",
                        NodeValue::ThematicBreak => "hr",
                        _ => "?",
                    })
                    .collect();
                kinds.join(",")
            },
            "p,hr",
            test_title = "insert_after expands the tree in place (arena mutation)"
        ),
    ];

    let mut report = TestReport::new(
        "domain_cases",
        "comrak-markdown domain: arena AST + PostProcessor port (src/domain.rs)",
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
