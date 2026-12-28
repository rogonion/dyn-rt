// Extraction and the iterator-first collection (ADR 0018/0019), port of
// libs/rust/runtime/md-directive/src/application.rs: a markdown
// `PostProcessor` collects a code cell's directives in document order into a
// `Directives` set, whose entire query surface returns lazy GENERATORS — so
// the Node 24 iterator helpers (`map`/`filter`/`find`/`reduce`/…, `[...it]`,
// `.next()`) are the primary API, no separate manager layer.
//
// TS adaptation: the comrak arena AST becomes the mdast tree (@dyn-rt/markdown);
// a code node's info string is reconstructed from `lang` + `meta` and the
// literal is `value`. Rust `Result<T, MdDirectiveError>` -> throw
// `MdDirectiveError`; Rust `Option<&Directive>` -> `Directive | undefined`.

import type { Document, MarkdownParser, Node, PostProcessor } from "@dyn-rt/markdown";
import { MicromarkParser, parseWith } from "@dyn-rt/markdown";
import type { Uri } from "@dyn-rt/uri";
import { parse } from "@dyn-rt/uri";
import { DirectiveQuery, directive, parseCodeInfo, sameTarget } from "./domain.ts";
import type { Directive } from "./domain.ts";
import { MdDirectiveError } from "./error.ts";

/**
 * The `PostProcessor` collecting a code cell's [`Directive`]s in document
 * order. The info string is the true determiner: `<format> <absolute-URI>`
 * (spaced) or `<format>?<absolute-URI>` (url-like).
 */
export class DirectiveCollector implements PostProcessor {
  /** The collected directives, in document order. */
  readonly directives: Directive[] = [];

  processNode(node: Node): void {
    if (node.type === "code") {
      // mdast splits the info string at the first whitespace: `lang` is the
      // first word (the whole `format?uri` token in the url-like form), `meta`
      // the rest — joining them back reconstructs the info string.
      const info = [node.lang, node.meta].filter(Boolean).join(" ");
      const parsed = parseCodeInfo(info);
      if (parsed !== undefined) {
        const literal = node.value.trim();
        this.directives.push(directive(parsed.uri, parsed.format, literal === "" ? undefined : literal));
      }
    }
  }
}

/**
 * Parses `code` (a code cell's markdown) and runs `f` with the document root
 * and the extracted [`Directives`]. Throws `MdDirectiveError` (Markdown) when
 * the markdown fails to parse.
 */
export function withParsed<R>(parser: MarkdownParser, code: string, f: (root: Document, directives: Directives) => R): R {
  const collector = new DirectiveCollector();
  let root: Document;
  try {
    root = parseWith(parser, code, [collector]);
  } catch (err) {
    if (err instanceof MdDirectiveError) {
      throw err;
    }
    throw MdDirectiveError.markdown(err instanceof Error ? err.message : String(err));
  }
  return f(root, Directives.fromDirectives(collector.directives));
}

/**
 * Parses `code` and extracts its [`Directives`] (the AST is dropped; use
 * [`withParsed`] when the AST itself is needed).
 */
export function extract(code: string): Directives {
  return withParsed(MicromarkParser.new(), code, (_root, directives) => directives);
}

/**
 * The directives of one code cell — the iterator-first collection: `iter()`
 * and every query return a lazy generator over the directives.
 */
export class Directives implements Iterable<Directive> {
  private readonly directives: Directive[];

  private constructor(directives: Directive[]) {
    this.directives = directives;
  }

  /** Parses a code cell's markdown into a set. */
  static fromCode(code: string): Directives {
    return Directives.fromDirectives([...extract(code).asSlice()]);
  }

  static fromDirectives(directives: Directive[]): Directives {
    return new Directives([...directives]);
  }

  /** All directives, in document order. */
  asSlice(): readonly Directive[] {
    return this.directives;
  }

  len(): number {
    return this.directives.length;
  }

  isEmpty(): boolean {
    return this.directives.length === 0;
  }

  /** Iterate ALL directives (iterator helpers apply directly). */
  *iter(): Generator<Directive, void, undefined> {
    yield* this.directives;
  }

  /** Structured query: `set.search(new DirectiveQuery().scheme("dynrt"))`. */
  *search(query: DirectiveQuery): Generator<Directive, void, undefined> {
    for (const d of this.directives) {
      if (query.matches(d)) {
        yield d;
      }
    }
  }

  /**
   * First directive targeting the absolute `uri` (scheme+authority+path;
   * query/body ignored). `undefined` for invalid or relative `uri`.
   */
  get(uri: string): Directive | undefined {
    let target: Uri | undefined;
    try {
      const reference = parse(uri);
      if ("Absolute" in reference) {
        target = reference.Absolute;
      }
    } catch {
      return undefined;
    }
    if (target === undefined) {
      return undefined;
    }
    return this.directives.find((d) => sameTarget(d.uri, target));
  }

  /** All directives of scheme `scheme`. */
  *byScheme(scheme: string): Generator<Directive, void, undefined> {
    yield* this.search(new DirectiveQuery().scheme(scheme));
  }

  /** All directives with the exact authority (`host:port` / `user@host:port`). */
  *byAuthority(authority: string): Generator<Directive, void, undefined> {
    yield* this.search(new DirectiveQuery().authority(authority));
  }

  /** All directives whose authority host starts with the dot-label `prefix`. */
  *byAuthorityPrefix(prefix: string): Generator<Directive, void, undefined> {
    yield* this.search(new DirectiveQuery().authorityPrefix(prefix));
  }

  /** All directives with the single-segment path `path`. */
  *byPath(path: string): Generator<Directive, void, undefined> {
    yield* this.search(new DirectiveQuery().path(path));
  }

  /** All directives with URI query param `key` (any value when `value` is omitted). */
  *byQuery(key: string, value?: string): Generator<Directive, void, undefined> {
    yield* this.search(new DirectiveQuery().param(key, value));
  }

  /** All directives of code-block type / content type `format`. */
  *byFormat(format: string): Generator<Directive, void, undefined> {
    yield* this.search(new DirectiveQuery().format(format));
  }

  /** Payload directives only (`true`) or pure-URI directives only (`false`). */
  *withBody(hasBody: boolean): Generator<Directive, void, undefined> {
    yield* this.search(new DirectiveQuery().hasBody(hasBody));
  }

  [Symbol.iterator](): Generator<Directive, void, undefined> {
    return this.iter();
  }
}
