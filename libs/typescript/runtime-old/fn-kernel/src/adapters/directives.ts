// Typed construction + deconstruction of fn-kernel directives (ADR
// 0002/0003), port of libs/rust/runtime/fn-kernel/src/adapters/directives.rs:
// build code cells from typed shapes — no string concatenation — and read
// them back typed, on top of @dyn-rt/md-directive's serde adapter
// (`adapters.cast` / `directiveFromTyped` / `directivePure` / `DirectiveCell`
// / `fenceOf`):
//
// - [`InvokePayload`] — the body of `dynrt://fn-kernel/invoke`; `toDirective`
//   / `toFence` build, `fromDirective` / `fromCell` read back.
// - [`CtxOp`] + [`CtxPayload`] — the `dynrt://fn-kernel/ctx/<op>` bodies.
// - [`FnCell`] — compose several directives into one code-cell markdown (the
//   inverse is `extract` / `Directives.fromCode`).
//
// ```toml
// fn_name = "add"
// [arguments.a]
// type = "value"
// value = 20
// ```
//
// is `InvokePayload { fnName: "add", arguments: { a: { type: "value", value: 20 } } }`
// — the `type` tag is the serde tag of [`ArgumentPayload`].
//
// TS adaptation: serde's `Serialize`/`DeserializeOwned` bounds vanish (the
// format libs in md-directive's serde adapter handle any JSON-shaped value);
// the wire field names keep the Rust serde names (`fn_name`, …) so the shared
// `.ipynb` fixtures and the toml/json/yaml wire shapes match exactly. Rust
// `Result<T, FnKernelError>` -> throw `FnKernelError`.

import { adapters, extract } from "@dyn-rt/md-directive";
import type { Directive, Directives } from "@dyn-rt/md-directive";
import { adapters as reflectAdapters, areEqual, scalarString } from "@dyn-rt/reflect";
import { parse, uriToUriString } from "@dyn-rt/uri";
import type { Uri } from "@dyn-rt/uri";

import { opPath } from "../domain/invoke.ts";
import { CTX_OPS, CTX_URI_PREFIX, INVOKE_URI } from "../domain/kernel.ts";
import type { InvokeSpec } from "../domain/kernel.ts";
import { errorMessage, FnKernelError } from "../error.ts";

/** An arbitrary payload value (native scalars / sequences / maps) — the JSON shape, uniform across the toml/json/yaml body formats. */
export type PayloadValue = unknown;

/** Parses an absolute-URI constant. */
function absUri(text: string): Uri {
  const reference = parse(text);
  if ("Absolute" in reference) {
    return reference.Absolute;
  }
  throw new Error(`${text} must be an absolute URI`);
}

/** The invoke op's parsed URI (`dynrt://fn-kernel/invoke`). */
export function invokeUri(): Uri {
  return absUri(INVOKE_URI);
}

/** The ctx op's parsed URI (`ctxUri(CtxOp.Set)` = `dynrt://fn-kernel/ctx/set`). */
export function ctxUri(op: CtxOp): Uri {
  return absUri(`${CTX_URI_PREFIX}${op}`);
}

/** The five ctx ops, typed (the Rust enum as a const object + union). */
export const CtxOp = {
  /** `ctx/get` — read a key. */
  Get: "get",
  /** `ctx/set` — write a key. */
  Set: "set",
  /** `ctx/delete` — remove a key. */
  Delete: "delete",
  /** `ctx/keys` — list keys (no body). */
  Keys: "keys",
  /** `ctx/reset` — clear the whole context (no body). */
  Reset: "reset",
} as const;

/** The five ctx ops, typed. */
export type CtxOp = (typeof CtxOp)[keyof typeof CtxOp];

/**
 * Parses an op name; `undefined` when not one of [`CTX_OPS`]. (Rust
 * `CtxOp::from_op_name`.)
 */
export function ctxOpFromOpName(op: string): CtxOp | undefined {
  return (CTX_OPS as readonly string[]).includes(op) ? (op as CtxOp) : undefined;
}

/**
 * Builds the ctx directive: `payload` given → a bodied directive, `undefined`
 * → a pure-URI one (for `keys`/`reset`). (Rust `CtxOp::to_directive`.)
 */
export function ctxOpToDirective(op: CtxOp, payload: CtxPayload | undefined, format: string): Directive {
  const uri = ctxUri(op);
  try {
    return payload !== undefined ? adapters.directiveFromTyped(uri, format, payload.toWire()) : adapters.directivePure(uri, format);
  } catch (err) {
    throw FnKernelError.payload(errorMessage(err));
  }
}

/**
 * Deconstructs a directive into (op, optional typed payload). Throws
 * `Payload` when the directive is not a ctx directive of this kernel.
 * (Rust `CtxOp::from_directive`.)
 */
export function ctxOpFromDirective(directive: Directive): [CtxOp, CtxPayload | undefined] {
  const path = opPath(directive);
  if (path === undefined) {
    throw FnKernelError.payload(`not a fn-kernel directive: ${uriToUriString(directive.uri)}`);
  }
  const rest = path.startsWith("/ctx/") ? path.slice("/ctx/".length) : undefined;
  const op = rest !== undefined ? ctxOpFromOpName(rest) : undefined;
  if (op === undefined) {
    throw FnKernelError.payload(`unknown ctx op path ${path}`);
  }
  let payload: CtxPayload | undefined;
  if (directive.body === undefined || directive.body.trim() === "") {
    payload = undefined;
  } else {
    try {
      payload = CtxPayload.fromWire(adapters.cast<CtxPayloadWire>(directive));
    } catch (err) {
      throw FnKernelError.payload(errorMessage(err));
    }
  }
  return [op, payload];
}

/** The wire shape of a `dynrt://fn-kernel/ctx/<op>` body. */
interface CtxPayloadWire {
  key?: string;
  value?: PayloadValue;
}

/**
 * The typed body of a `dynrt://fn-kernel/ctx/<op>` directive. `key`/`value`
 * are optional at the shape level; which ops require them is the kernel's
 * rule (`keys`/`reset` take no body at all).
 */
export class CtxPayload {
  /** The ctx key (`get`/`set`/`delete`). */
  key: string | undefined;
  /** The value (`set` only). */
  value: PayloadValue | undefined;

  private constructor(key: string | undefined, value: PayloadValue | undefined) {
    this.key = key;
    this.value = value;
  }

  /** `ctx/get` payload: `key`. */
  static get(key: string): CtxPayload {
    return new CtxPayload(key, undefined);
  }

  /** `ctx/set` payload: `key` + `value`. */
  static set(key: string, value: PayloadValue): CtxPayload {
    return new CtxPayload(key, value);
  }

  /** `ctx/delete` payload: `key`. */
  static delete(key: string): CtxPayload {
    return new CtxPayload(key, undefined);
  }

  /** From a parsed wire body (undefined fields absent). */
  static fromWire(wire: CtxPayloadWire): CtxPayload {
    return new CtxPayload(scalarString(wire.key), Object.hasOwn(wire, "value") ? wire.value : undefined);
  }

  /** The wire shape (serde skips absent fields). */
  toWire(): CtxPayloadWire {
    const wire: CtxPayloadWire = {};
    if (this.key !== undefined) {
      wire.key = this.key;
    }
    if (this.value !== undefined) {
      wire.value = this.value;
    }
    return wire;
  }
}

/**
 * One argument of an invoke: a literal `value`, or an `invocation` of another
 * registered fn (with optional nested `arguments`). The `type` field of the
 * snippet body is this union's tag.
 */
export type ArgumentPayload =
  | {
      /** `type = "value"` — a literal carried in the snippet. */
      type: "value";
      /** The literal (any JSON-shaped value). */
      value: PayloadValue;
    }
  | {
      /** `type = "invocation"` — the native value is produced by calling another registered fn with the nested `arguments`. */
      type: "invocation";
      /** The registered fn to call for this argument's value. */
      fn_name: string;
      /** Nested arguments for that call. */
      arguments?: Record<string, ArgumentPayload>;
    };

/** The wire shape of a `dynrt://fn-kernel/invoke` body. */
interface InvokePayloadWire {
  fn_name: string;
  arguments?: Record<string, ArgumentPayload>;
}

/** The typed body of a `dynrt://fn-kernel/invoke` directive. */
export class InvokePayload {
  /** The registered function to call. */
  readonly fnName: string;
  /** The arguments table (arg name -> typed argument), insertion-ordered. */
  readonly arguments: Record<string, ArgumentPayload>;

  private constructor(fnName: string, args: Record<string, ArgumentPayload>) {
    this.fnName = fnName;
    this.arguments = args;
  }

  /** An invoke payload calling `fnName` with no arguments. */
  static new(fnName: string): InvokePayload {
    return new InvokePayload(fnName, {});
  }

  /** Adds a `type = "value"` argument (any JSON-shaped literal). Chainable. */
  argValue(name: string, value: PayloadValue): this {
    this.arguments[name] = { type: "value", value };
    return this;
  }

  /**
   * Adds a `type = "invocation"` argument: the value is produced by calling
   * `fnName` with `args`. Chainable.
   */
  argInvocation(name: string, fnName: string, args: Record<string, ArgumentPayload>): this {
    const entry: ArgumentPayload = { type: "invocation", fn_name: fnName };
    if (Object.keys(args).length > 0) {
      (entry as { arguments?: Record<string, ArgumentPayload> }).arguments = args;
    }
    this.arguments[name] = entry;
    return this;
  }

  /** The wire shape (serde skips an empty `arguments` table). */
  toWire(): InvokePayloadWire {
    const wire: InvokePayloadWire = { fn_name: this.fnName };
    if (Object.keys(this.arguments).length > 0) {
      wire.arguments = this.arguments;
    }
    return wire;
  }

  /** Structural equality over the wire shape (Rust `PartialEq`). */
  equals(other: InvokePayload): boolean {
    return areEqual(this.toWire(), other.toWire());
  }

  /** Builds the invoke directive (`dynrt://fn-kernel/invoke`, body serialized as `format`). */
  toDirective(format: string): Directive {
    try {
      return adapters.directiveFromTyped(invokeUri(), format, this.toWire());
    } catch (err) {
      throw FnKernelError.payload(errorMessage(err));
    }
  }

  /** Renders just the invoke fence (spaced form) as `format`. */
  toFence(format: string): string {
    try {
      return adapters.fenceOf(invokeUri(), this.toWire(), format);
    } catch (err) {
      throw FnKernelError.payload(errorMessage(err));
    }
  }

  /**
   * Deconstructs an invoke directive back into the typed payload. Throws
   * `Payload` when the directive is not `dynrt://fn-kernel/invoke`.
   */
  static fromDirective(directive: Directive): InvokePayload {
    const path = opPath(directive);
    if (path === undefined) {
      throw FnKernelError.payload(`not a fn-kernel directive: ${uriToUriString(directive.uri)}`);
    }
    if (path !== "/invoke") {
      throw FnKernelError.payload(`not an invoke directive: ${path}`);
    }
    let wire: InvokePayloadWire;
    try {
      wire = adapters.cast<InvokePayloadWire>(directive);
    } catch (err) {
      throw FnKernelError.payload(errorMessage(err));
    }
    const fnName = scalarString(wire?.fn_name);
    if (fnName === undefined) {
      throw FnKernelError.payload("invoke payload lacks a string fn_name");
    }
    return new InvokePayload(fnName, { ...(wire.arguments ?? {}) });
  }

  /**
   * Reads the first invoke directive out of a code cell's markdown.
   * `undefined` when the cell has no invoke directive.
   */
  static fromCell(code: string): InvokePayload | undefined {
    let set: Directives;
    try {
      set = extract(code);
    } catch (err) {
      throw FnKernelError.payload(errorMessage(err));
    }
    const directive = set.get(INVOKE_URI);
    return directive === undefined ? undefined : InvokePayload.fromDirective(directive);
  }

  /**
   * Bridges the typed payload to the domain execution input: the raw
   * `arguments` table as a reflect tree (JSON round-trip), so the domain's
   * `resolveInvoke` (with `toNative` normalization) does the rest.
   */
  toInvokeSpec(): InvokeSpec {
    try {
      const json = JSON.stringify(this.arguments);
      const argsTree = reflectAdapters.extensions.fromJsonStr(json);
      return { fnName: this.fnName, arguments: argsTree };
    } catch (err) {
      throw FnKernelError.payload(errorMessage(err));
    }
  }
}

/**
 * Composes fn-kernel directives into one code-cell markdown (the construction
 * side; `Directives.fromCode(cell.toMarkdown())` is the inverse). Wraps
 * md-directive's [`DirectiveCell`] but keeps the typed directives too.
 */
export class FnCell {
  private readonly directivesList: Directive[] = [];

  private constructor() {}

  /** An empty cell. */
  static new(): FnCell {
    return new FnCell();
  }

  /** Appends a typed invoke directive (body serialized as `format`). Chainable. */
  invoke(payload: InvokePayload, format: string): this {
    this.directivesList.push(payload.toDirective(format));
    return this;
  }

  /**
   * Appends a typed ctx directive (`payload = undefined` -> pure-URI fence,
   * for `keys`/`reset`). Chainable.
   */
  ctx(op: CtxOp, payload: CtxPayload | undefined, format: string): this {
    this.directivesList.push(ctxOpToDirective(op, payload, format));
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

/** One typed fn-kernel directive view (Rust `TypedDirective` enum as a tagged union). */
export type TypedDirective =
  | {
      /** An invoke directive with its typed payload. */
      kind: "invoke";
      payload: InvokePayload;
    }
  | {
      /** A ctx directive: op + optional typed payload. */
      kind: "ctx";
      op: CtxOp;
      payload: CtxPayload | undefined;
    };

/**
 * Extracts all fn-kernel directives of a cell as typed views, in document
 * order: `(directive, Invoke(payload) | Ctx(op, payload))`.
 */
export function typedDirectives(set: Directives): [Directive, TypedDirective][] {
  const out: [Directive, TypedDirective][] = [];
  for (const directive of set.asSlice()) {
    const path = opPath(directive);
    if (path === undefined) {
      continue;
    }
    if (path === "/invoke") {
      out.push([directive, { kind: "invoke", payload: InvokePayload.fromDirective(directive) }]);
    } else if (path.startsWith("/ctx/")) {
      const [op, payload] = ctxOpFromDirective(directive);
      out.push([directive, { kind: "ctx", op, payload }]);
    } else {
      throw FnKernelError.payload(`unknown op path ${path} under dynrt://fn-kernel/`);
    }
  }
  return out;
}
