//! Markdown module domain: OUR OWN CommonMark AST (plain data — no
//! third-party types leak out of the adapters) plus the ports the core needs:
//! [`MarkdownParser`] (parse / render / streaming conversion) and
//! [`PostProcessor`] (the hook loop that lets callers read and expand the AST
//! as it is parsed).
//!
//! The module is a GENERAL-PURPOSE markdown utility: it knows nothing about
//! dyn-rt directives or notebooks — post-processors interpret the AST.

use super::error::MarkdownError;

// ---------------------------------------------------------------------------
// AST
// ---------------------------------------------------------------------------

/// A parsed markdown document: a sequence of blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Document {
    pub blocks: Vec<Block>,
}

/// A block-level node (CommonMark core constructs; extension constructs such
/// as tables are not enabled and parse as plain paragraph text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// A paragraph.
    Paragraph(Vec<Inline>),
    /// ATX or setext heading (`#` .. `######`); only the level and inlines are
    /// kept (heading attributes are not part of core CommonMark).
    Heading { level: u8, inlines: Vec<Inline> },
    /// An indented code block.
    IndentedCode { literal: String },
    /// A fenced code block; `info` is the info string (e.g. `rust`,
    /// `dynrt.args.json` — the AST does not interpret it).
    FencedCode { info: String, literal: String },
    /// A raw HTML block (incl. HTML comments, which CommonMark preserves
    /// verbatim) — kept as the raw text.
    HtmlBlock(String),
    /// A block quote.
    BlockQuote(Vec<Block>),
    /// A list. `start` is the first number for ordered lists (1 otherwise).
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
    },
    /// A thematic break (`---`, `***`, `___`).
    ThematicBreak,
}

/// One list item: a sequence of blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub blocks: Vec<Block>,
}

/// An inline-level node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    /// Plain text (unescaped content).
    Text(String),
    /// An inline code span.
    Code(String),
    /// Emphasis (`*…*` / `_…_`).
    Emphasis(Vec<Inline>),
    /// Strong emphasis (`**…**` / `__…__`).
    Strong(Vec<Inline>),
    /// A link: destination URL, optional title, and the label inlines.
    Link {
        dest: String,
        title: Option<String>,
        inlines: Vec<Inline>,
    },
    /// An image: destination URL, optional title, and the alt inlines.
    Image {
        dest: String,
        title: Option<String>,
        inlines: Vec<Inline>,
    },
    /// Raw inline HTML — kept as the raw text.
    Html(String),
    /// A soft line break.
    SoftBreak,
    /// A hard line break (`  ` or `\` at end of line).
    HardBreak,
}

impl Document {
    pub fn new(blocks: Vec<Block>) -> Self {
        Document { blocks }
    }
}

impl Block {
    /// The node's kind name (for logging / post-processor dispatch).
    pub fn kind_name(&self) -> &'static str {
        match self {
            Block::Paragraph(_) => "paragraph",
            Block::Heading { .. } => "heading",
            Block::IndentedCode { .. } => "indented_code",
            Block::FencedCode { .. } => "fenced_code",
            Block::HtmlBlock(_) => "html_block",
            Block::BlockQuote(_) => "block_quote",
            Block::List { .. } => "list",
            Block::ThematicBreak => "thematic_break",
        }
    }
}

impl Inline {
    /// The node's kind name.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Inline::Text(_) => "text",
            Inline::Code(_) => "code",
            Inline::Emphasis(_) => "emphasis",
            Inline::Strong(_) => "strong",
            Inline::Link { .. } => "link",
            Inline::Image { .. } => "image",
            Inline::Html(_) => "html",
            Inline::SoftBreak => "soft_break",
            Inline::HardBreak => "hard_break",
        }
    }

    /// Flattens the inline tree to its plain text content.
    pub fn text_content(&self) -> String {
        let mut out = String::new();
        self.collect_text(&mut out);
        out
    }

    fn collect_text(&self, out: &mut String) {
        match self {
            Inline::Text(text) | Inline::Code(text) | Inline::Html(text) => out.push_str(text),
            Inline::Emphasis(children) | Inline::Strong(children) => {
                for child in children {
                    child.collect_text(out);
                }
            }
            Inline::Link { inlines, .. } | Inline::Image { inlines, .. } => {
                for child in inlines {
                    child.collect_text(out);
                }
            }
            Inline::SoftBreak => out.push('\n'),
            Inline::HardBreak => out.push('\n'),
        }
    }
}

// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/// PORT: a markdown parser/renderer. Implementations live in `adapters/`
/// (the third-party CommonMark crate is imported only there, ADR 0002).
///
/// The streaming methods are the primitives; `parse`/`render` are default
/// methods built on them (collect / concat).
pub trait MarkdownParser {
    /// Streams the top-level blocks of `text` as they complete, in document
    /// order (streaming parse).
    fn stream_blocks<'a>(
        &'a self,
        text: &'a str,
    ) -> Box<dyn Iterator<Item = Result<Block, MarkdownError>> + 'a>;

    /// Streams the markdown text of `doc` block by block (streaming render).
    fn render_stream<'a>(
        &'a self,
        doc: &'a Document,
    ) -> Box<dyn Iterator<Item = Result<String, MarkdownError>> + 'a>;

    /// Parses `text` into a [`Document`] (collects [`MarkdownParser::stream_blocks`]).
    fn parse(&self, text: &str) -> Result<Document, MarkdownError> {
        let mut blocks = Vec::new();
        for block in self.stream_blocks(text) {
            blocks.push(block?);
        }
        Ok(Document { blocks })
    }

    /// Renders `doc` back to markdown text (concatenates
    /// [`MarkdownParser::render_stream`]).
    fn render(&self, doc: &Document) -> Result<String, MarkdownError> {
        let mut out = String::new();
        for chunk in self.render_stream(doc) {
            out.push_str(&chunk?);
        }
        Ok(out)
    }
}

/// PORT: a post-processor hook for the parse loop
/// ([`crate::application::parse_with`]). Each hook sees every top-level
/// block as it is parsed and may RETURN A DIFFERENT SET of blocks — e.g. expand
/// one block into several, drop it, or rewrite it. Hooks run in order.
pub trait PostProcessor {
    fn process_block(&mut self, block: Block) -> Vec<Block> {
        vec![block]
    }
}
