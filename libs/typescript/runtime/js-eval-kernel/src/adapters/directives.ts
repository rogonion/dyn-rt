// Typed construction + deconstruction of js-eval-kernel directives (ADR
// 0021/0022): build code cells from typed shapes — no string concatenation —
// and read them back typed, on top of @dyn-rt/md-directive's `directive()` /
// `Directives` / `DirectiveCell` machinery.
//
// The grammar: a fenced block tagged `dynrt://js-eval/run` whose fence format
// is a JS token (`js`/`javascript`/`mjs`); the fence body is the plain JS
// source — the WHOLE payload, no args table. Because the body is raw source
// (not a toml/json/yaml payload), the builders wrap it with `directive()`
// directly instead of the serde adapter's `directiveFromTyped`.
//
// - [`EvalPayload`] — the body of `dynrt://js-eval/run`; `toDirective` /
//   `toFence` build, `fromDirective` / `fromCell` read back.
// - [`EvalCell`] — compose run directives into one code-cell markdown (the
//   inverse is `extract` / `Directives.fromCode`).
//
// TS adaptation: Rust `Result<T, JsEvalKernelError>` -> throw
// `JsEvalKernelError`.

import { adapters, directive, extract } from "@dyn-rt/md-directive";
import type { Directive, Directives } from "@dyn-rt/md-directive";
import { parse, uriToUriString } from "@dyn-rt/uri";
import type { Uri } from "@dyn-rt/uri";

import { opPath, ourDirectives, RUN_URI, SPEC_FORMATS } from "../domain/eval.ts";
import { errorMessage, JsEvalKernelError } from "../error.ts";

/** Parses an absolute-URI constant. */
function absUri(text: string): Uri {
  const reference = parse(text);
  if ("Absolute" in reference) {
    return reference.Absolute;
  }
  throw new Error(`${text} must be an absolute URI`);
}

/** The run op's parsed URI (`dynrt://js-eval/run`). */
export function runUri(): Uri {
  return absUri(RUN_URI);
}

/** Whether `format` is one of the JS fence formats this kernel accepts. */
export function isSpecFormat(format: string): boolean {
  return (SPEC_FORMATS as readonly string[]).includes(format);
}

/**
 * The typed body of a `dynrt://js-eval/run` directive: the plain JS source.
 * There is no args table — the source IS the whole payload.
 */
export class EvalPayload {
  /** The JS source to evaluate. */
  readonly source: string;

  private constructor(source: string) {
    this.source = source;
  }

  /** A run payload evaluating `source`. */
  static run(source: string): EvalPayload {
    return new EvalPayload(source);
  }

  /** Builds the run directive (`dynrt://js-eval/run`, raw source body) as fence format `format` (default `js`). */
  toDirective(format: string = "js"): Directive {
    if (!isSpecFormat(format)) {
      throw JsEvalKernelError.payload(`unknown fence format '${format}' (expected ${SPEC_FORMATS.join("|")})`);
    }
    return directive(runUri(), format, this.source);
  }

  /** Renders just the run fence (spaced form) as `format` (default `js`). */
  toFence(format: string = "js"): string {
    return this.toDirective(format).toFence();
  }

  /**
   * Deconstructs a run directive back into the typed payload (the body is the
   * source; a pure-URI run directive yields the empty source). Throws
   * `Payload` when the directive is not addressed to this kernel.
   */
  static fromDirective(directive: Directive): EvalPayload {
    const path = opPath(directive);
    if (path === undefined) {
      throw JsEvalKernelError.payload(`not a js-eval-kernel directive: ${uriToUriString(directive.uri)}`);
    }
    return new EvalPayload(directive.body ?? "");
  }

  /**
   * Reads the first js-eval directive out of a code cell's markdown.
   * `undefined` when the cell has no directive addressed to this kernel.
   */
  static fromCell(code: string): EvalPayload | undefined {
    let set: Directives;
    try {
      set = extract(code);
    } catch (err) {
      throw JsEvalKernelError.payload(errorMessage(err));
    }
    const directive = ourDirectives(set)[0];
    return directive === undefined ? undefined : EvalPayload.fromDirective(directive);
  }
}

/**
 * Composes js-eval run directives into one code-cell markdown (the
 * construction side; `Directives.fromCode(cell.toMarkdown())` is the
 * inverse). Wraps md-directive's [`DirectiveCell`] but keeps the typed
 * directives too.
 */
export class EvalCell {
  private readonly directivesList: Directive[] = [];

  private constructor() {}

  /** An empty cell. */
  static new(): EvalCell {
    return new EvalCell();
  }

  /** Appends a run directive for `source` (fence format `format`, default `js`). Chainable. */
  run(source: string, format: string = "js"): this {
    this.directivesList.push(EvalPayload.run(source).toDirective(format));
    return this;
  }

  /** Appends an already-built directive. Chainable. */
  directive(directive: Directive): this {
    this.directivesList.push(directive);
    return this;
  }

  /** The composed directives. */
  asSlice(): readonly Directive[] {
    return this.directivesList;
  }

  /** Renders the whole code-cell markdown (fences joined by blank lines — same rendering as `DirectiveCell::toMarkdown`). */
  toMarkdown(): string {
    return adapters.DirectiveCell.fromDirectives([...this.directivesList]).toMarkdown();
  }

  /** Number of directives in the cell. */
  len(): number {
    return this.directivesList.length;
  }

  /** Whether the cell has no directives. */
  isEmpty(): boolean {
    return this.directivesList.length === 0;
  }
}
