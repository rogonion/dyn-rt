// markdown module application use cases over the domain ports (port of
// libs/rust/comrak-markdown/src/application.rs): parse / render /
// renderStream, and parseWith — the post-processor loop: parse the text into
// a tree, then walk it depth-first running every PostProcessor on each node.
// The module itself knows nothing about what the nodes mean.

import type { Document, MarkdownParser, Node, PostProcessor } from "./domain.ts";

/** Parses `text` into a Document tree. */
export function parse(parser: MarkdownParser, text: string): Document {
  return parser.parse(text);
}

/** Renders the tree rooted at `root` back to markdown text. */
export function render(parser: MarkdownParser, root: Document): string {
  return parser.render(root);
}

/** Streaming render: one markdown chunk per top-level block of `root`. */
export function renderStream(parser: MarkdownParser, root: Document): string[] {
  return parser.renderStream(root);
}

/**
 * Parse + post-process: parses `text`, then walks the tree depth-first
 * running every hook in `hooks` on each node (hooks can expand/rewrite the
 * tree in place). Returns the processed document.
 */
export function parseWith(parser: MarkdownParser, text: string, hooks: PostProcessor[]): Document {
  const root = parser.parse(text);
  const walk = (node: Node): void => {
    for (const hook of hooks) hook.processNode(node);
    const children = (node as { children?: Node[] }).children;
    if (children !== undefined) {
      // snapshot the child list: hooks may mutate it while walking
      for (const child of [...children]) walk(child);
    }
  };
  walk(root);
  return root;
}
