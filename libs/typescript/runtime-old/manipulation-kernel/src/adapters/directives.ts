// Typed builders for manipulation cells (port of
// libs/rust/runtime/manipulation-kernel/src/adapters/directives.rs): a
// `ManipCell` is a fn-kernel `FnCell` pre-filled with `manipulation.*` invoke
// directives — construct and deconstruct manipulation cells without string
// concatenation (toml/json/yaml via @dyn-rt/md-directive's serde adapter).
//
// TS adaptation: serde's `Serialize` bound vanishes (any JSON-shaped value
// serializes); Rust `Result<Self, FnKernelError>` chaining becomes chainable
// methods that throw `FnKernelError`; `BTreeMap<String, ArgumentPayload>` ->
// `Record<string, ArgumentPayload>`.

import type { ArgumentPayload, FnRegistry } from "@dyn-rt/fn-kernel";
import { FnCell, FnKernelError, InvokePayload } from "@dyn-rt/fn-kernel";
import type { Directive } from "@dyn-rt/md-directive";

import { ALL_MANIPULATION_FNS, FN_DELETE, FN_DOC_GET, FN_DOC_RESET, FN_DOC_SET, FN_GET, FN_SET } from "../domain.ts";

/** A code cell carrying `manipulation.*` invoke directives, built op by op. */
export class ManipCell {
  private inner: FnCell;

  private constructor() {
    this.inner = FnCell.new();
  }

  /** An empty cell. */
  static new(): ManipCell {
    return new ManipCell();
  }

  /** `manipulation.get { path }`. */
  get(path: string, format: string): this {
    this.inner.invoke(InvokePayload.new(FN_GET).argValue("path", path), format);
    return this;
  }

  /** `manipulation.set { path, value }` with a literal `value`. */
  set(path: string, value: unknown, format: string): this {
    this.inner.invoke(InvokePayload.new(FN_SET).argValue("path", path).argValue("value", value), format);
    return this;
  }

  /**
   * `manipulation.set { path, value }` where `value` is produced by calling
   * the registered fn `fnName` with `args` (`type = "invocation"`) — how
   * native values reach the document.
   */
  setInvocation(path: string, fnName: string, args: Record<string, ArgumentPayload>, format: string): this {
    this.inner.invoke(InvokePayload.new(FN_SET).argValue("path", path).argInvocation("value", fnName, args), format);
    return this;
  }

  /** `manipulation.delete { path }`. */
  delete(path: string, format: string): this {
    this.inner.invoke(InvokePayload.new(FN_DELETE).argValue("path", path), format);
    return this;
  }

  /** `manipulation.doc.get`. */
  docGet(format: string): this {
    this.inner.invoke(InvokePayload.new(FN_DOC_GET), format);
    return this;
  }

  /** `manipulation.doc.set { value }` with a literal value. */
  docSet(value: unknown, format: string): this {
    this.inner.invoke(InvokePayload.new(FN_DOC_SET).argValue("value", value), format);
    return this;
  }

  /**
   * `manipulation.doc.set` where `value` is produced by calling the
   * registered fn `fnName` with `args` (`type = "invocation"`) — how a native
   * source (never stringified) becomes the current document.
   */
  docSetInvocation(fnName: string, args: Record<string, ArgumentPayload>, format: string): this {
    this.inner.invoke(InvokePayload.new(FN_DOC_SET).argInvocation("value", fnName, args), format);
    return this;
  }

  /** `manipulation.doc.reset`. */
  docReset(format: string): this {
    this.inner.invoke(InvokePayload.new(FN_DOC_RESET), format);
    return this;
  }

  /** Appends an already-built invoke directive (e.g. a raw `InvokePayload`). */
  directive(directive: Directive): this {
    this.inner.directive(directive);
    return this;
  }

  /** The directives in this cell. */
  asSlice(): readonly Directive[] {
    return this.inner.asSlice();
  }

  /** Renders the cell back to markdown source. */
  toMarkdown(): string {
    return this.inner.toMarkdown();
  }

  /** Number of directives in the cell. */
  len(): number {
    return this.inner.len();
  }

  /** Whether the cell has no directives. */
  isEmpty(): boolean {
    return this.inner.isEmpty();
  }
}

/**
 * Deconstructs a directive back into a manipulation invoke payload — throws
 * when the directive is not a `manipulation.*` invoke.
 */
export function manipPayloadOf(directive: Directive): [string, InvokePayload] {
  const payload = InvokePayload.fromDirective(directive);
  if (!ALL_MANIPULATION_FNS.includes(payload.fnName)) {
    throw FnKernelError.payload(`fn '${payload.fnName}' is not a manipulation.* fn`);
  }
  return [payload.fnName, payload];
}

/** Whether a fn name is one of the registered manipulation fns. */
export function isManipulationFn(registry: FnRegistry, name: string): boolean {
  return ALL_MANIPULATION_FNS.includes(name) && registry.contains(name);
}
