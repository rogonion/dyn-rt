//! Data-driven suite for the comrak-markdown COMRAK ADAPTER (ADR 0004/0009):
//! src/adapters/comrak.rs — the tree mapping for core CommonMark constructs
//! (headings incl. setext, fenced/indented code, HTML blocks incl. comments,
//! block quotes, lists, inline emphasis/strong/code/links/images, breaks,
//! thematic breaks) and render round-trips.

use super::common::{child_kinds, kind, parse, parser, render, text_of};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue};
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
            r#"# T

para with `code` and **strong**

- a
- b

> q

``` py
print(1)
```
"#,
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

// ---------------------------------------------------------------------------
// complex AST -> markdown render cases (ADR 0004): each case builds its tree
// EXPLICITLY inline (arena.alloc + append/insert_after — no helpers hiding the
// tree shape) and renders it with the adapter's CommonMark formatter.
// ---------------------------------------------------------------------------

/// Allocates one AST node in the arena — the tree shape itself stays spelled
/// out by the explicit append/insert_after calls in each case.
macro_rules! n {
    ($a:expr, $v:expr) => {
        $a.alloc(comrak::arena_tree::Node::new(std::cell::RefCell::new(
            comrak::nodes::Ast::new($v, comrak::nodes::LineColumn { line: 0, column: 0 }),
        )))
    };
}

use comrak::nodes::{
    ListDelimType, ListType, NodeCode, NodeCodeBlock, NodeHeading, NodeHtmlBlock, NodeLink,
    NodeList, NodeTable, TableAlignment,
};

struct RenderCase {
    test_title: Option<String>,
    run: fn() -> String,
    /// testdata file holding the expected markdown (byte-identical)
    file: &'static str,
}

macro_rules! render_case {
    ($run:expr, $file:expr $(, test_title = $title:expr)?) => {
        RenderCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            file: $file,
        }
    };
}

fn render_tree<'a>(arena: &'a Arena<AstNode<'a>>, root: &'a AstNode<'a>) -> String {
    parser().render(arena, root).unwrap()
}

#[test]
fn render_complex_ast_cases() {
    let test_data: Vec<RenderCase> = vec![
        // 1. article: h1 + rich paragraph + fenced rust code + h2 + paragraph
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let h1 = n!(
                    arena,
                    NodeValue::Heading(NodeHeading {
                        level: 1,
                        setext: false
                    })
                );
                h1.append(n!(arena, NodeValue::Text("Guide".to_string())));
                let p = n!(arena, NodeValue::Paragraph);
                p.append(n!(arena, NodeValue::Text("Read ".to_string())));
                let strong = n!(arena, NodeValue::Strong);
                strong.append(n!(arena, NodeValue::Text("this".to_string())));
                p.append(strong);
                p.append(n!(arena, NodeValue::Text(" and ".to_string())));
                let emph = n!(arena, NodeValue::Emph);
                emph.append(n!(arena, NodeValue::Text("that".to_string())));
                p.append(emph);
                p.append(n!(arena, NodeValue::Text(" or ".to_string())));
                p.append(n!(
                    arena,
                    NodeValue::Code(NodeCode {
                        num_backticks: 1,
                        literal: "code()".to_string()
                    })
                ));
                p.append(n!(arena, NodeValue::Text(" see ".to_string())));
                let link = n!(
                    arena,
                    NodeValue::Link(NodeLink {
                        url: "https://x".to_string(),
                        title: String::new()
                    })
                );
                link.append(n!(arena, NodeValue::Text("docs".to_string())));
                p.append(link);
                let code = n!(
                    arena,
                    NodeValue::CodeBlock(NodeCodeBlock {
                        fenced: true,
                        fence_char: b'`',
                        fence_length: 3,
                        fence_offset: 0,
                        info: "rust".to_string(),
                        literal: "fn main() {}\n".to_string(),
                    })
                );
                let h2 = n!(
                    arena,
                    NodeValue::Heading(NodeHeading {
                        level: 2,
                        setext: false
                    })
                );
                h2.append(n!(arena, NodeValue::Text("Details".to_string())));
                let p2 = n!(arena, NodeValue::Paragraph);
                p2.append(n!(arena, NodeValue::Text("more".to_string())));
                doc.append(h1);
                doc.append(p);
                doc.append(code);
                doc.append(h2);
                doc.append(p2);
                render_tree(&arena, doc)
            },
            "article.md",
            test_title = "article: heading, strong/emph/code/link paragraph, fenced code, h2"
        ),
        // 2. doubly-nested blockquote containing a paragraph and a bullet list
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let q1 = n!(arena, NodeValue::BlockQuote);
                let q2 = n!(arena, NodeValue::BlockQuote);
                let p = n!(arena, NodeValue::Paragraph);
                p.append(n!(arena, NodeValue::Text("deep".to_string())));
                let list = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Bullet,
                        start: 1,
                        tight: true,
                        ..Default::default()
                    })
                );
                let item = n!(arena, NodeValue::Item(Default::default()));
                let ip = n!(arena, NodeValue::Paragraph);
                ip.append(n!(arena, NodeValue::Text("x".to_string())));
                item.append(ip);
                list.append(item);
                q2.append(p);
                q2.append(list);
                q1.append(q2);
                doc.append(q1);
                render_tree(&arena, doc)
            },
            "nested-quote.md",
            test_title = "nested blockquote with paragraph + bullet list"
        ),
        // 3. ordered list starting at 3, second item holds a nested bullet list
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let list = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Ordered,
                        start: 3,
                        delimiter: ListDelimType::Period,
                        tight: true,
                        ..Default::default()
                    })
                );
                let i1 = n!(arena, NodeValue::Item(Default::default()));
                let p1 = n!(arena, NodeValue::Paragraph);
                p1.append(n!(arena, NodeValue::Text("first".to_string())));
                i1.append(p1);
                let i2 = n!(arena, NodeValue::Item(Default::default()));
                let p2 = n!(arena, NodeValue::Paragraph);
                p2.append(n!(arena, NodeValue::Text("second".to_string())));
                let nested = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Bullet,
                        start: 1,
                        tight: true,
                        ..Default::default()
                    })
                );
                let ni = n!(arena, NodeValue::Item(Default::default()));
                let np = n!(arena, NodeValue::Paragraph);
                np.append(n!(arena, NodeValue::Text("inner".to_string())));
                ni.append(np);
                nested.append(ni);
                i2.append(p2);
                i2.append(nested);
                list.append(i1);
                list.append(i2);
                doc.append(list);
                render_tree(&arena, doc)
            },
            "ordered-nested.md",
            test_title = "ordered list (start 3) with nested bullet list in item 2"
        ),
        // 4. GFM table: header row + one body row, right-aligned second column
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let table = n!(
                    arena,
                    NodeValue::Table(NodeTable {
                        alignments: vec![TableAlignment::None, TableAlignment::Right],
                        num_columns: 2,
                        num_rows: 2,
                        num_nonempty_cells: 4,
                    })
                );
                let head = n!(arena, NodeValue::TableRow(true));
                let c1 = n!(arena, NodeValue::TableCell);
                c1.append(n!(arena, NodeValue::Text("name".to_string())));
                let c2 = n!(arena, NodeValue::TableCell);
                c2.append(n!(arena, NodeValue::Text("score".to_string())));
                head.append(c1);
                head.append(c2);
                let body = n!(arena, NodeValue::TableRow(false));
                let b1 = n!(arena, NodeValue::TableCell);
                b1.append(n!(arena, NodeValue::Text("ann".to_string())));
                let b2 = n!(arena, NodeValue::TableCell);
                b2.append(n!(arena, NodeValue::Text("42".to_string())));
                body.append(b1);
                body.append(b2);
                table.append(head);
                table.append(body);
                doc.append(table);
                render_tree(&arena, doc)
            },
            "table.md",
            test_title = "table: header + body row, right-aligned column"
        ),
        // 5. html blocks (incl. a dynrt comment directive) + inline html
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let html = n!(
                    arena,
                    NodeValue::HtmlBlock(NodeHtmlBlock {
                        block_type: 2,
                        literal: "<!-- dynrt:kernel {\"id\":\"fn\"} -->\n".to_string(),
                    })
                );
                let p = n!(arena, NodeValue::Paragraph);
                p.append(n!(arena, NodeValue::Text("before ".to_string())));
                p.append(n!(arena, NodeValue::HtmlInline("<b>bold</b>".to_string())));
                p.append(n!(arena, NodeValue::Text(" after".to_string())));
                doc.append(html);
                doc.append(p);
                render_tree(&arena, doc)
            },
            "html-directive.md",
            test_title = "html block (dynrt comment directive) + inline html in a paragraph"
        ),
        // 6. inline soup: strong>emph>code, link with title, image, hard + soft breaks
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let p = n!(arena, NodeValue::Paragraph);
                let strong = n!(arena, NodeValue::Strong);
                let emph = n!(arena, NodeValue::Emph);
                emph.append(n!(
                    arena,
                    NodeValue::Code(NodeCode {
                        num_backticks: 1,
                        literal: "x".to_string()
                    })
                ));
                strong.append(emph);
                p.append(strong);
                p.append(n!(arena, NodeValue::SoftBreak));
                let link = n!(
                    arena,
                    NodeValue::Link(NodeLink {
                        url: "https://x".to_string(),
                        title: "T".to_string()
                    })
                );
                link.append(n!(arena, NodeValue::Text("site".to_string())));
                p.append(link);
                p.append(n!(arena, NodeValue::LineBreak));
                let img = n!(
                    arena,
                    NodeValue::Image(NodeLink {
                        url: "i.png".to_string(),
                        title: String::new()
                    })
                );
                img.append(n!(arena, NodeValue::Text("pic".to_string())));
                p.append(img);
                doc.append(p);
                render_tree(&arena, doc)
            },
            "inline-soup.md",
            test_title = "strong>emph>code, titled link, hard break, image"
        ),
        // 7. three-level nested bullet list
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let l1 = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Bullet,
                        start: 1,
                        tight: true,
                        ..Default::default()
                    })
                );
                let i1 = n!(arena, NodeValue::Item(Default::default()));
                let p1 = n!(arena, NodeValue::Paragraph);
                p1.append(n!(arena, NodeValue::Text("a".to_string())));
                let l2 = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Bullet,
                        start: 1,
                        tight: true,
                        ..Default::default()
                    })
                );
                let i2 = n!(arena, NodeValue::Item(Default::default()));
                let p2 = n!(arena, NodeValue::Paragraph);
                p2.append(n!(arena, NodeValue::Text("b".to_string())));
                let l3 = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Bullet,
                        start: 1,
                        tight: true,
                        ..Default::default()
                    })
                );
                let i3 = n!(arena, NodeValue::Item(Default::default()));
                let p3 = n!(arena, NodeValue::Paragraph);
                p3.append(n!(arena, NodeValue::Text("c".to_string())));
                i3.append(p3);
                l3.append(i3);
                i2.append(p2);
                i2.append(l3);
                l2.append(i2);
                i1.append(p1);
                i1.append(l2);
                l1.append(i1);
                doc.append(l1);
                render_tree(&arena, doc)
            },
            "nested-lists.md",
            test_title = "three-level nested bullet list"
        ),
        // 8. setext heading + indented code block + thematic break
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let h = n!(
                    arena,
                    NodeValue::Heading(NodeHeading {
                        level: 2,
                        setext: true
                    })
                );
                h.append(n!(arena, NodeValue::Text("Setext".to_string())));
                let code = n!(
                    arena,
                    NodeValue::CodeBlock(NodeCodeBlock {
                        fenced: false,
                        fence_char: 0,
                        fence_length: 0,
                        fence_offset: 0,
                        info: String::new(),
                        literal: "let x = 1;\n".to_string(),
                    })
                );
                let hr = n!(arena, NodeValue::ThematicBreak);
                doc.append(h);
                doc.append(code);
                doc.append(hr);
                render_tree(&arena, doc)
            },
            "setext-code-hr.md",
            test_title = "setext heading (rendered ATX), indented code, thematic break"
        ),
        // 9. loose ordered list (blank line between items)
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let list = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Ordered,
                        start: 1,
                        delimiter: ListDelimType::Paren,
                        tight: false,
                        ..Default::default()
                    })
                );
                for word in ["one", "two"] {
                    let item = n!(arena, NodeValue::Item(Default::default()));
                    let p = n!(arena, NodeValue::Paragraph);
                    p.append(n!(arena, NodeValue::Text(word.to_string())));
                    item.append(p);
                    list.append(item);
                }
                doc.append(list);
                render_tree(&arena, doc)
            },
            "loose-list.md",
            test_title = "loose ordered list with paren delimiter"
        ),
        // 10. heading ladder h1..h6
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                for level in 1..=6u8 {
                    let h = n!(
                        arena,
                        NodeValue::Heading(NodeHeading {
                            level,
                            setext: false
                        })
                    );
                    h.append(n!(arena, NodeValue::Text(format!("H{level}"))));
                    doc.append(h);
                }
                render_tree(&arena, doc)
            },
            "headings.md",
            test_title = "heading ladder h1..h6"
        ),
        // 11. mega document: h1, paragraph w/ link, table, quote, fenced code, list, html comment, hr
        render_case!(
            || {
                let arena: Arena<AstNode> = Arena::new();
                let doc = n!(arena, NodeValue::Document);
                let h1 = n!(
                    arena,
                    NodeValue::Heading(NodeHeading {
                        level: 1,
                        setext: false
                    })
                );
                h1.append(n!(arena, NodeValue::Text("Mega".to_string())));
                let p = n!(arena, NodeValue::Paragraph);
                p.append(n!(arena, NodeValue::Text("see ".to_string())));
                let link = n!(
                    arena,
                    NodeValue::Link(NodeLink {
                        url: "https://x".to_string(),
                        title: String::new()
                    })
                );
                link.append(n!(arena, NodeValue::Text("x".to_string())));
                p.append(link);
                let table = n!(
                    arena,
                    NodeValue::Table(NodeTable {
                        alignments: vec![TableAlignment::Left],
                        num_columns: 1,
                        num_rows: 2,
                        num_nonempty_cells: 2,
                    })
                );
                let hr = n!(arena, NodeValue::TableRow(true));
                let hc = n!(arena, NodeValue::TableCell);
                hc.append(n!(arena, NodeValue::Text("k".to_string())));
                hr.append(hc);
                let br = n!(arena, NodeValue::TableRow(false));
                let bc = n!(arena, NodeValue::TableCell);
                bc.append(n!(arena, NodeValue::Text("v".to_string())));
                br.append(bc);
                table.append(hr);
                table.append(br);
                let q = n!(arena, NodeValue::BlockQuote);
                let qp = n!(arena, NodeValue::Paragraph);
                qp.append(n!(arena, NodeValue::Text("quoted".to_string())));
                q.append(qp);
                let code = n!(
                    arena,
                    NodeValue::CodeBlock(NodeCodeBlock {
                        fenced: true,
                        fence_char: b'~',
                        fence_length: 4,
                        fence_offset: 0,
                        info: "sh".to_string(),
                        literal: "echo hi\n".to_string(),
                    })
                );
                let list = n!(
                    arena,
                    NodeValue::List(NodeList {
                        list_type: ListType::Bullet,
                        start: 1,
                        tight: true,
                        ..Default::default()
                    })
                );
                let item = n!(arena, NodeValue::Item(Default::default()));
                let ip = n!(arena, NodeValue::Paragraph);
                ip.append(n!(arena, NodeValue::Text("todo".to_string())));
                item.append(ip);
                list.append(item);
                let html = n!(
                    arena,
                    NodeValue::HtmlBlock(NodeHtmlBlock {
                        block_type: 2,
                        literal: "<!-- dynrt:fn {\"fn\":\"slug\"} -->\n".to_string(),
                    })
                );
                let tbreak = n!(arena, NodeValue::ThematicBreak);
                doc.append(h1);
                doc.append(p);
                doc.append(table);
                doc.append(q);
                doc.append(code);
                doc.append(list);
                doc.append(html);
                doc.append(tbreak);
                render_tree(&arena, doc)
            },
            "mega.md",
            test_title = "mega document: heading, link, table, quote, tilde-fenced code, list, directive comment, hr"
        ),
    ];

    let mut report = TestReport::new(
        "render_complex_ast_cases",
        "comrak-markdown render direction: hand-built complex ASTs -> testdata/*.md (src/adapters/comrak.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        let expected = super::common::testdata(case.file);
        if got != expected {
            report.fail_case(format!("testdata/{}: got {:?}", case.file, got));
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// markdown file -> AST parse cases (ADR 0004 tier 2: crate-local testdata/):
// each testdata/*.md is parsed, its top-level tree shape is asserted, and
// render(parse(file)) must round-trip byte-identically to the file.
// ---------------------------------------------------------------------------

struct ParseFileCase {
    test_title: Option<String>,
    file: &'static str,
    top_kinds: Vec<&'static str>,
    text_spot: &'static str,
}

macro_rules! parse_file_case {
    ($file:expr, $top_kinds:expr, $text_spot:expr $(, test_title = $title:expr)?) => {
        ParseFileCase {
            test_title: None $(.or(Some($title.to_string())))?,
            file: $file,
            top_kinds: $top_kinds,
            text_spot: $text_spot,
        }
    };
}

#[test]
fn parse_testdata_cases() {
    let test_data: Vec<ParseFileCase> = vec![
        parse_file_case!(
            "article.md",
            vec!["heading", "paragraph", "code_block", "heading", "paragraph"],
            "Guide",
            test_title = "article.md parses to heading/paragraph/code/heading/paragraph"
        ),
        parse_file_case!(
            "nested-quote.md",
            vec!["block_quote"],
            "deep",
            test_title = "nested-quote.md parses to a nested block_quote"
        ),
        parse_file_case!(
            "ordered-nested.md",
            vec!["list"],
            "inner",
            test_title = "ordered-nested.md parses to a list with a nested list"
        ),
        parse_file_case!(
            "table.md",
            vec!["table"],
            "ann",
            test_title = "table.md parses to a Table node"
        ),
        parse_file_case!(
            "html-directive.md",
            vec!["html_block", "paragraph"],
            "dynrt:kernel",
            test_title = "html-directive.md keeps the dynrt comment as an html_block"
        ),
        parse_file_case!(
            "inline-soup.md",
            vec!["paragraph"],
            "x",
            test_title = "inline-soup.md parses to one rich paragraph"
        ),
        parse_file_case!(
            "nested-lists.md",
            vec!["list"],
            "c",
            test_title = "nested-lists.md parses to a 3-level list"
        ),
        parse_file_case!(
            "setext-code-hr.md",
            vec!["heading", "code_block", "thematic_break"],
            "let x = 1;",
            test_title = "setext-code-hr.md parses to heading/code_block/thematic_break"
        ),
        parse_file_case!(
            "loose-list.md",
            vec!["list"],
            "two",
            test_title = "loose-list.md parses to a loose ordered list"
        ),
        parse_file_case!(
            "headings.md",
            vec!["heading"; 6],
            "H6",
            test_title = "headings.md parses to six headings"
        ),
        parse_file_case!(
            "mega.md",
            vec![
                "heading",
                "paragraph",
                "table",
                "block_quote",
                "code_block",
                "list",
                "html_block",
                "thematic_break"
            ],
            "slug",
            test_title = "mega.md parses to the full mixed tree"
        ),
        parse_file_case!(
            "showcase-readme.md",
            vec![
                "heading",
                "paragraph",
                "paragraph",
                "heading",
                "list",
                "heading",
                "code_block",
                "heading",
                "code_block",
                "heading",
                "code_block",
                "heading",
                "code_block",
                "heading",
                "code_block",
                "code_block",
                "heading",
                "table",
                "block_quote",
                "paragraph",
                "thematic_break"
            ],
            "cargo add dyn-rt",
            test_title = "showcase-readme.md: realistic README (badges, tasklist, code in bash/toml/json/yaml/rust/js, table, quote, hr)"
        ),
        parse_file_case!(
            "showcase-guide.md",
            vec![
                "heading",
                "paragraph",
                "heading",
                "list",
                "heading",
                "list",
                "heading",
                "alert",
                "alert",
                "paragraph",
                "heading",
                "description_list",
                "footnote_definition"
            ],
            "dynrt:kernel",
            test_title = "showcase-guide.md: guide with nested lists, GFM alerts, footnote, description list"
        ),
        parse_file_case!(
            "showcase-cell.md",
            vec![
                "html_block",
                "heading",
                "paragraph",
                "code_block",
                "paragraph",
                "code_block",
                "paragraph"
            ],
            "quarterly",
            test_title = "showcase-cell.md: a code cell carrying dynrt directives (comment + dynrt.args.json fence)"
        ),
    ];

    let mut report = TestReport::new(
        "parse_testdata_cases",
        "comrak-markdown parse direction: testdata/*.md -> AST + roundtrip (src/adapters/comrak.rs)",
    );
    // ComrakParser::new() enables ALL extensions by default (GFM + more)
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let md = super::common::testdata(case.file);
        let arena: Arena<AstNode> = Arena::new();
        let root = parse(&arena, &md);
        let kinds = child_kinds(root);
        if kinds != case.top_kinds {
            report.fail_case(format!(
                "{}: top kinds expected {:?}, got {:?}",
                case.file, case.top_kinds, kinds
            ));
            continue;
        }
        let text = text_of(root);
        if !text.contains(case.text_spot) {
            report.fail_case(format!("{}: text missing {:?}", case.file, case.text_spot));
            continue;
        }
        let back = render(&arena, root);
        if back != md {
            report.fail_case(format!("{}: roundtrip mismatch, got {:?}", case.file, back));
        }
    }
    report.finish();
}
