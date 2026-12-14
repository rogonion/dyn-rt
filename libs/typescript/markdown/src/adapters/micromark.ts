// The micromark adapter (port of libs/rust/comrak-markdown/src/adapters/comrak.rs):
// the MarkdownParser implementation built on micromark (via
// mdast-util-from-markdown) with all GFM extensions enabled by default
// (tables, strikethrough, task lists, autolinks, footnotes) — raw HTML is
// kept (directives live in it). mdast is both the parse output and the render
// input via mdast-util-to-markdown.

import { fromMarkdown } from "mdast-util-from-markdown";
import { gfm as gfmSyntax } from "micromark-extension-gfm";
import { gfmFootnote as gfmFootnoteSyntax } from "micromark-extension-gfm-footnote";
import { gfmFromMarkdown, gfmToMarkdown } from "mdast-util-gfm";
import { gfmFootnoteFromMarkdown, gfmFootnoteToMarkdown } from "mdast-util-gfm-footnote";
import { toMarkdown } from "mdast-util-to-markdown";
import type { Document, MarkdownParser, Node } from "../domain.ts";
import { MarkdownError } from "../error.ts";

/** Options controlling which extensions are enabled. */
export interface MicromarkOptions {
  /** GFM extensions on (tables/strikethrough/tasklists/autolinks). Default true. */
  gfm: boolean;
  /** GFM footnotes on. Default true. */
  gfmFootnotes: boolean;
}

/**
 * The default MarkdownParser: mdast-util-from-markdown over micromark with all
 * GFM extensions enabled (the full showcase — dyn-rt cell markdown wants it
 * all), rendering via mdast-util-to-markdown.
 */
export class MicromarkParser implements MarkdownParser {
  readonly options: MicromarkOptions;

  constructor(options?: Partial<MicromarkOptions>) {
    this.options = { gfm: true, gfmFootnotes: true, ...options };
  }

  /** ALL GFM extensions enabled (default). */
  static new(): MicromarkParser {
    return new MicromarkParser();
  }

  /** Strict CommonMark only (no extensions). */
  static commonmark(): MicromarkParser {
    return new MicromarkParser({ gfm: false, gfmFootnotes: false });
  }

  parse(text: string): Document {
    try {
      const syntax: unknown[] = [];
      const mdast: unknown[] = [];
      if (this.options.gfm) {
        syntax.push(gfmSyntax());
        mdast.push(gfmFromMarkdown());
      }
      if (this.options.gfmFootnotes) {
        syntax.push(gfmFootnoteSyntax());
        mdast.push(gfmFootnoteFromMarkdown());
      }
      return fromMarkdown(text, {
        extensions: syntax as never[],
        mdastExtensions: mdast as never[],
      }) as Document;
    } catch (err) {
      throw MarkdownError.parse(String(err));
    }
  }

  render(root: Document): string {
    try {
      const ext: unknown[] = [];
      if (this.options.gfm) ext.push(gfmToMarkdown());
      if (this.options.gfmFootnotes) ext.push(gfmFootnoteToMarkdown());
      return toMarkdown(root, { extensions: ext as never[] });
    } catch (err) {
      throw MarkdownError.render(String(err));
    }
  }

  renderStream(root: Document): string[] {
    // one chunk per top-level block: render each child wrapped in its own
    // document (mdast-util-to-markdown needs a root)
    return root.children.map((child: Node) => {
      const doc: Document = { type: "root", children: [child as Document["children"][number]] };
      return this.render(doc);
    });
  }
}
