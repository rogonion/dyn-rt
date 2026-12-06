//! Data-driven suite for the comrak-markdown COMRAK ADAPTER (ADR 0004/0009):
//! src/adapters/comrak.rs — the tree mapping for core CommonMark constructs
//! (headings incl. setext, fenced/indented code, HTML blocks incl. comments,
//! block quotes, lists, inline emphasis/strong/code/links/images, breaks,
//! thematic breaks) and render round-trips.

use super::common::{child_kinds, kind, parse, render, text_of};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, NodeValue};
use dyn_rt_test_support::{TestReport, new_test_title};

struct AdapterCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! adapter_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        AdapterCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn comrak_cases() {
    let test_data: Vec<AdapterCase> = vec![
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "### Deep\n");
                let h = root.children().next().unwrap();
                match &h.data.borrow().value {
                    NodeValue::Heading(nh) => format!("{}|{}", nh.level, text_of(h)),
                    _ => "not heading".to_string(),
                }
            },
            "3|Deep",
            test_title = "ATX heading: level + text"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "Setext\n======\n");
                let h = root.children().next().unwrap();
                match &h.data.borrow().value {
                    NodeValue::Heading(nh) => {
                        format!("{}|setext={}|{}", nh.level, nh.setext, text_of(h))
                    }
                    _ => "not heading".to_string(),
                }
            },
            "1|setext=true|Setext",
            test_title = "setext heading keeps the setext flag"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "<!-- dynrt:kernel {\"id\":\"fn\"} -->\n");
                let b = root.children().next().unwrap();
                match &b.data.borrow().value {
                    NodeValue::HtmlBlock(h) => h.literal.trim().to_string(),
                    _ => "not html block".to_string(),
                }
            },
            "<!-- dynrt:kernel {\"id\":\"fn\"} -->",
            test_title = "HTML comment block preserved verbatim (HtmlBlock.literal)"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "text <!-- inline --> more\n");
                let p = root.children().next().unwrap();
                child_kinds(p).join(",")
            },
            "text,html_inline,text",
            test_title = "inline HTML comment maps to HtmlInline between texts"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "```rust\nfn main() {}\n```\n");
                let b = root.children().next().unwrap();
                match &b.data.borrow().value {
                    NodeValue::CodeBlock(c) => format!(
                        "fenced={}|info={}|{}",
                        c.fenced,
                        c.info,
                        c.literal.trim_end()
                    ),
                    _ => "not code block".to_string(),
                }
            },
            "fenced=true|info=rust|fn main() {}",
            test_title = "fenced code block keeps info string + literal"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "    indented code\n");
                let b = root.children().next().unwrap();
                match &b.data.borrow().value {
                    NodeValue::CodeBlock(c) => {
                        format!("fenced={}|{}", c.fenced, c.literal.trim_end())
                    }
                    _ => "not code block".to_string(),
                }
            },
            "fenced=false|indented code",
            test_title = "indented code block has fenced=false"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "> quoted *text*\n");
                let q = root.children().next().unwrap();
                format!("{}|{}", kind(q), child_kinds(q).join(","))
            },
            "block_quote|paragraph",
            test_title = "block quote nests a paragraph"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "3. one\n4. two\n");
                let l = root.children().next().unwrap();
                match &l.data.borrow().value {
                    NodeValue::List(nl) => format!(
                        "{:?}|start={}|items={}",
                        nl.list_type,
                        nl.start,
                        l.children().count()
                    ),
                    _ => "not list".to_string(),
                }
            },
            "Ordered|start=3|items=2",
            test_title = "ordered list keeps start number + item count"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "a `code` **b** *c* [l](https://x)  \nmore\n");
                let p = root.children().next().unwrap();
                child_kinds(p).join(",")
            },
            "text,code,text,strong,text,emph,text,link,line_break,text",
            test_title = "inline constructs map to their NodeValue variants"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&arena, "---\n");
                kind(root.children().next().unwrap()).to_string()
            },
            "thematic_break",
            test_title = "thematic break"
        ),
        adapter_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(
                    &arena,
                    "# T\n\npara with `code` and **strong**\n\n- a\n- b\n\n> q\n\n```py\nprint(1)\n```\n",
                );
                render(&arena, root)
            },
            "# T\n\npara with `code` and **strong**\n\n- a\n- b\n\n> q\n\n``` py\nprint(1)\n```\n",
            test_title = "render(parse(x)) round-trips a mixed document (comrak emits '``` py' with a space)"
        ),
    ];

    let mut report = TestReport::new(
        "comrak_cases",
        "comrak-markdown comrak adapter: tree mapping + render round-trip (src/adapters/comrak.rs)",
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
