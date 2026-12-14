// markdown module domain (port of libs/rust/comrak-markdown/src/domain.rs).
// The Rust module uses comrak's arena AST as its domain (a deliberate,
// user-authorized ADR 0002 exception); the TS analogue is the mdast tree —
// plain mutable objects, no arena needed. The ports on top: MarkdownParser
// (parse / render / streaming render) and PostProcessor (the hook loop over
// the parsed tree, able to read AND rewrite it in place).
//
// General-purpose: the module knows nothing about dyn-rt directives or
// notebooks; interpretation belongs to consumers.

import type { Root, RootContent } from "mdast";

/** A parsed markdown document: the mdast root node. */
export type Document = Root;

/** Any mdast node (block or inline content). */
export type Node = Root | RootContent;

export type { Root, RootContent } from "mdast";
export type * as Mdast from "mdast";

// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/**
 * PORT: a markdown parser/renderer over the tree AST. The implementation
 * lives in `adapters/micromark.ts`.
 */
export interface MarkdownParser {
  /** Parses `text` into a Document tree. */
  parse(text: string): Document;

  /** Renders the tree rooted at `root` back to CommonMark markdown text. */
  render(root: Document): string;

  /** Streaming render: the markdown text of each TOP-LEVEL block of `root` as its own chunk. */
  renderStream(root: Document): string[];
}

/**
 * PORT: a post-processor hook for the parse loop (`application.parseWith`).
 * Hooks run depth-first over every node of the parsed tree, so they can read
 * AND expand/rewrite the tree in place (push children, splice siblings,
 * replace node values).
 */
export interface PostProcessor {
  processNode(node: Node): void;
}
