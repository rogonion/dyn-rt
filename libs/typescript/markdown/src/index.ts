// dyn-rt markdown module — markdown as a mutable tree AST (mdast):
// domain (the AST + MarkdownParser/PostProcessor ports), application (parse /
// render / renderStream / parseWith), adapters (micromark + GFM). Port of
// libs/rust/comrak-markdown (which is built on comrak; this TS port is built
// on micromark — both are CommonMark-spec parsers producing a mutable tree).

export * from "./error.ts";
export * from "./domain.ts";
export * from "./application.ts";
export * as adapters from "./adapters/index.ts";
export { MicromarkParser } from "./adapters/index.ts";
