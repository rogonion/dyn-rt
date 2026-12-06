//! The [`MarkdownParser`] port over the third-party `pulldown-cmark` crate
//! (feature `pulldown-cmark`). This is the ONLY module importing
//! `pulldown_cmark` (ADR 0002): events are mapped to our own AST
//! ([`crate::domain`]) immediately, and rendering walks our AST — so no
//! third-party type ever leaves this file.
//!
//! Core CommonMark only (no extension options enabled): fenced code info
//! strings and HTML blocks/inline (incl. comments, preserved verbatim) are
//! part of core and round-trip through the AST.
//!
//! Render note: inline text is rendered raw (no re-escaping) — `render` is
//! meant for ASTs built programmatically or parsed from plain text; markdown
//! punctuation inside parsed text is not re-escaped.

use std::collections::VecDeque;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Parser, Tag, TagEnd};

use crate::domain::{Block, Document, Inline, ListItem, MarkdownParser};
use crate::error::MarkdownError;

/// The default [`MarkdownParser`] adapter (unit struct — stateless).
#[derive(Debug, Default, Clone, Copy)]
pub struct PulldownCmarkParser;

impl MarkdownParser for PulldownCmarkParser {
    fn stream_blocks<'a>(
        &'a self,
        text: &'a str,
    ) -> Box<dyn Iterator<Item = Result<Block, MarkdownError>> + 'a> {
        Box::new(BlockStream::new(Parser::new(text)))
    }

    fn render_stream<'a>(
        &'a self,
        doc: &'a Document,
    ) -> Box<dyn Iterator<Item = Result<String, MarkdownError>> + 'a> {
        Box::new(doc.blocks.iter().map(|block| {
            let mut out = String::new();
            render_block(block, &mut out);
            Ok(out)
        }))
    }
}

// ---------------------------------------------------------------------------
// parse: event stream -> AST (stack assembler)
// ---------------------------------------------------------------------------

/// One open container while assembling.
enum Frame {
    Root,
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    CodeBlock {
        fenced: Option<String>,
        literal: String,
    },
    HtmlBlock(String),
    BlockQuote(Vec<Block>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
    },
    Item {
        blocks: Vec<Block>,
        /// inline content seen before any child block (tight-list items emit
        /// no Paragraph tag — the inlines arrive bare)
        pending: Vec<Inline>,
    },
    Emphasis(Vec<Inline>),
    Strong(Vec<Inline>),
    Link {
        dest: String,
        title: String,
        inlines: Vec<Inline>,
    },
    Image {
        dest: String,
        title: String,
        inlines: Vec<Inline>,
    },
}

impl Frame {
    /// Frames that collect inline content (text/code/html/breaks append here).
    fn inline_collector(&mut self) -> Option<&mut Vec<Inline>> {
        match self {
            Frame::Paragraph(inlines)
            | Frame::Heading { inlines, .. }
            | Frame::Emphasis(inlines)
            | Frame::Strong(inlines)
            | Frame::Link { inlines, .. }
            | Frame::Image { inlines, .. } => Some(inlines),
            Frame::Item { pending, .. } => Some(pending),
            _ => None,
        }
    }

    /// Frames that collect child blocks.
    fn block_collector(&mut self) -> Option<&mut Vec<Block>> {
        match self {
            Frame::Root => None, // root emits instead
            Frame::BlockQuote(blocks) => Some(blocks),
            Frame::Item { blocks, .. } => Some(blocks),
            _ => None,
        }
    }
}

/// Converts one closed frame into a block (or inline) and appends it to the
/// new top of stack; completed TOP-LEVEL blocks go to `out`.
fn close_frame(stack: &mut [Frame], frame: Frame, out: &mut VecDeque<Block>) {
    // inline-producing frames and list items handle themselves and stop here
    let block = match frame {
        Frame::Root => return,
        Frame::Emphasis(inlines) => {
            push_inline(stack, Inline::Emphasis(inlines));
            return;
        }
        Frame::Strong(inlines) => {
            push_inline(stack, Inline::Strong(inlines));
            return;
        }
        Frame::Link {
            dest,
            title,
            inlines,
        } => {
            push_inline(
                stack,
                Inline::Link {
                    dest,
                    title: if title.is_empty() { None } else { Some(title) },
                    inlines,
                },
            );
            return;
        }
        Frame::Image {
            dest,
            title,
            inlines,
        } => {
            push_inline(
                stack,
                Inline::Image {
                    dest,
                    title: if title.is_empty() { None } else { Some(title) },
                    inlines,
                },
            );
            return;
        }
        Frame::Item {
            mut blocks,
            pending,
        } => {
            // a closed item becomes a ListItem on the parent list; bare
            // inlines (tight list) wrap into a paragraph when no block came
            if blocks.is_empty() && !pending.is_empty() {
                blocks.push(Block::Paragraph(pending));
            }
            if let Some(Frame::List { items, .. }) = stack.last_mut() {
                items.push(ListItem { blocks });
            }
            return;
        }
        Frame::Paragraph(inlines) => Block::Paragraph(inlines),
        Frame::Heading { level, inlines } => Block::Heading { level, inlines },
        Frame::CodeBlock {
            fenced: Some(info),
            literal,
        } => Block::FencedCode { info, literal },
        Frame::CodeBlock {
            fenced: None,
            literal,
        } => Block::IndentedCode { literal },
        Frame::HtmlBlock(raw) => Block::HtmlBlock(raw),
        Frame::BlockQuote(blocks) => Block::BlockQuote(blocks),
        Frame::List {
            ordered,
            start,
            items,
        } => Block::List {
            ordered,
            start,
            items,
        },
    };
    push_block(stack, out, block);
}

/// Appends a completed block to its parent block collector — or to the output
/// when it is top-level.
fn push_block(stack: &mut [Frame], out: &mut VecDeque<Block>, block: Block) {
    match stack.last_mut() {
        Some(Frame::Root) | None => out.push_back(block),
        Some(parent) => {
            if let Some(blocks) = parent.block_collector() {
                blocks.push(block);
            }
        }
    }
}

fn push_inline(stack: &mut [Frame], inline: Inline) {
    for frame in stack.iter_mut().rev() {
        if let Some(inlines) = frame.inline_collector() {
            inlines.push(inline);
            return;
        }
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// Feeds one pulldown event into the assembler.
fn feed(stack: &mut Vec<Frame>, out: &mut VecDeque<Block>, event: Event) {
    match event {
        Event::Start(tag) => match tag {
            Tag::Paragraph => stack.push(Frame::Paragraph(Vec::new())),
            Tag::Heading { level, .. } => stack.push(Frame::Heading {
                level: heading_level(level),
                inlines: Vec::new(),
            }),
            Tag::BlockQuote(_) => stack.push(Frame::BlockQuote(Vec::new())),
            Tag::CodeBlock(kind) => stack.push(Frame::CodeBlock {
                fenced: match kind {
                    CodeBlockKind::Fenced(info) => Some(info.into_string()),
                    CodeBlockKind::Indented => None,
                },
                literal: String::new(),
            }),
            Tag::List(start) => stack.push(Frame::List {
                ordered: start.is_some(),
                start: start.unwrap_or(1),
                items: Vec::new(),
            }),
            Tag::Item => stack.push(Frame::Item {
                blocks: Vec::new(),
                pending: Vec::new(),
            }),
            Tag::HtmlBlock => stack.push(Frame::HtmlBlock(String::new())),
            Tag::Emphasis => stack.push(Frame::Emphasis(Vec::new())),
            Tag::Strong => stack.push(Frame::Strong(Vec::new())),
            Tag::Link {
                dest_url, title, ..
            } => stack.push(Frame::Link {
                dest: dest_url.into_string(),
                title: title.into_string(),
                inlines: Vec::new(),
            }),
            Tag::Image {
                dest_url, title, ..
            } => stack.push(Frame::Image {
                dest: dest_url.into_string(),
                title: title.into_string(),
                inlines: Vec::new(),
            }),
            // extensions are off; ignore any other start tags defensively
            _ => stack.push(Frame::Root),
        },
        Event::End(tag_end) => {
            // pulldown guarantees balanced Start/End events, so the popped
            // frame always matches the end tag
            if matches!(
                tag_end,
                TagEnd::Paragraph
                    | TagEnd::Heading(_)
                    | TagEnd::BlockQuote(_)
                    | TagEnd::CodeBlock
                    | TagEnd::List(_)
                    | TagEnd::Item
                    | TagEnd::HtmlBlock
                    | TagEnd::Emphasis
                    | TagEnd::Strong
                    | TagEnd::Link
                    | TagEnd::Image
            ) {
                let frame = stack.pop().unwrap_or(Frame::Root);
                close_frame(stack, frame, out);
            }
        }
        Event::Text(text) => append_content(stack, Content::Text(text.into_string())),
        Event::Code(code) => append_content(stack, Content::Code(code.into_string())),
        Event::Html(html) => append_content(stack, Content::Html(html.into_string())),
        Event::InlineHtml(html) => append_content(stack, Content::Html(html.into_string())),
        Event::SoftBreak => append_content(stack, Content::SoftBreak),
        Event::HardBreak => append_content(stack, Content::HardBreak),
        Event::Rule => {
            if matches!(stack.last(), Some(Frame::Root)) {
                out.push_back(Block::ThematicBreak);
            }
        }
        Event::FootnoteReference(_) | Event::TaskListMarker(_) => {}
        // extension-only events (math etc.) — extensions are off; ignore
        _ => {}
    }
}

enum Content {
    Text(String),
    Code(String),
    Html(String),
    SoftBreak,
    HardBreak,
}

fn append_content(stack: &mut [Frame], content: Content) {
    for frame in stack.iter_mut().rev() {
        match frame {
            Frame::CodeBlock { literal, .. } => {
                if let Content::Text(text) = content {
                    literal.push_str(&text);
                }
                return;
            }
            Frame::HtmlBlock(raw) => {
                if let Content::Html(html) = content {
                    raw.push_str(&html);
                } else if let Content::Text(text) = content {
                    raw.push_str(&text);
                }
                return;
            }
            _ => {}
        }
        if let Some(inlines) = frame.inline_collector() {
            match content {
                Content::Text(text) => inlines.push(Inline::Text(text)),
                Content::Code(code) => inlines.push(Inline::Code(code)),
                Content::Html(html) => inlines.push(Inline::Html(html)),
                Content::SoftBreak => inlines.push(Inline::SoftBreak),
                Content::HardBreak => inlines.push(Inline::HardBreak),
            }
            return;
        }
    }
}

/// Streaming block iterator over a pulldown event stream.
struct BlockStream<'a> {
    parser: Parser<'a>,
    stack: Vec<Frame>,
    out: VecDeque<Block>,
}

impl<'a> BlockStream<'a> {
    fn new(parser: Parser<'a>) -> Self {
        BlockStream {
            parser,
            stack: vec![Frame::Root],
            out: VecDeque::new(),
        }
    }
}

impl Iterator for BlockStream<'_> {
    type Item = Result<Block, MarkdownError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(block) = self.out.pop_front() {
                return Some(Ok(block));
            }
            match self.parser.next() {
                Some(event) => feed(&mut self.stack, &mut self.out, event),
                None => {
                    // flush any unclosed frames (defensive; pulldown always closes)
                    while self.stack.len() > 1 {
                        let frame = self.stack.pop().unwrap();
                        close_frame(&mut self.stack, frame, &mut self.out);
                    }
                    return self.out.pop_front().map(Ok);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// render: AST -> markdown text
// ---------------------------------------------------------------------------

fn render_block(block: &Block, out: &mut String) {
    match block {
        Block::Paragraph(inlines) => {
            render_inlines(inlines, out);
            out.push_str("\n\n");
        }
        Block::Heading { level, inlines } => {
            for _ in 0..*level {
                out.push('#');
            }
            out.push(' ');
            render_inlines(inlines, out);
            out.push_str("\n\n");
        }
        Block::IndentedCode { literal } => {
            for line in literal.lines() {
                out.push_str("    ");
                out.push_str(line);
                out.push('\n');
            }
            out.push('\n');
        }
        Block::FencedCode { info, literal } => {
            out.push_str("```");
            out.push_str(info);
            out.push('\n');
            out.push_str(literal);
            if !literal.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("```\n\n");
        }
        Block::HtmlBlock(raw) => {
            out.push_str(raw);
            if !raw.ends_with('\n') {
                out.push('\n');
            }
            out.push('\n');
        }
        Block::BlockQuote(blocks) => {
            let mut inner = String::new();
            for child in blocks {
                render_block(child, &mut inner);
            }
            for line in inner.lines() {
                if line.is_empty() {
                    out.push('\n');
                } else {
                    out.push_str("> ");
                    out.push_str(line);
                    out.push('\n');
                }
            }
            if !out.ends_with("\n\n") {
                out.push('\n');
            }
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            for (i, item) in items.iter().enumerate() {
                let marker = if *ordered {
                    format!("{}. ", start + i as u64)
                } else {
                    "- ".to_string()
                };
                let mut inner = String::new();
                for child in &item.blocks {
                    render_block(child, &mut inner);
                }
                // tight list: one line per item, no blank lines between items
                let inner = inner.trim_end_matches('\n');
                let indent = " ".repeat(marker.len());
                for (j, line) in inner.lines().enumerate() {
                    if j == 0 {
                        out.push_str(&marker);
                    } else {
                        out.push_str(&indent);
                    }
                    out.push_str(line);
                    out.push('\n');
                }
            }
            if !out.ends_with("\n\n") {
                out.push('\n');
            }
        }
        Block::ThematicBreak => out.push_str("---\n\n"),
    }
}

fn render_inlines(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        render_inline(inline, out);
    }
}

fn render_inline(inline: &Inline, out: &mut String) {
    match inline {
        Inline::Text(text) => out.push_str(text),
        Inline::Code(code) => {
            out.push('`');
            out.push_str(code);
            out.push('`');
        }
        Inline::Emphasis(children) => {
            out.push('*');
            render_inlines(children, out);
            out.push('*');
        }
        Inline::Strong(children) => {
            out.push_str("**");
            render_inlines(children, out);
            out.push_str("**");
        }
        Inline::Link {
            dest,
            title,
            inlines,
        } => {
            out.push('[');
            render_inlines(inlines, out);
            out.push_str("](");
            out.push_str(dest);
            if let Some(title) = title {
                out.push_str(" \"");
                out.push_str(title);
                out.push('"');
            }
            out.push(')');
        }
        Inline::Image {
            dest,
            title,
            inlines,
        } => {
            out.push_str("![");
            render_inlines(inlines, out);
            out.push_str("](");
            out.push_str(dest);
            if let Some(title) = title {
                out.push_str(" \"");
                out.push_str(title);
                out.push('"');
            }
            out.push(')');
        }
        Inline::Html(raw) => out.push_str(raw),
        Inline::SoftBreak => out.push('\n'),
        Inline::HardBreak => out.push_str("  \n"),
    }
}
