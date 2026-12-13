// JSONPath AST: the deconstructed form of a JSONPath string (port of
// libs/rust/jsonpath/src/domain/parse.rs).
//
// A path like `$.store.book[0].title` parses into RecursiveDescentSegments: a
// list of RecursiveDescentSegment groups separated by the recursive descent
// operator `..`, each holding a linear sequence of PathSegments. The AST is
// plain data (discriminated unions), so it JSON-compares structurally in
// tests. Rendering follows go's `String()`: keys that are plain identifiers
// join with `.`, everything else (bracketed keys, indices, slices, unions)
// attaches directly, and descent groups join with `..`.

/** A JSONPath string, e.g. `$.store.book[0].title`. */
export type JsonPath = string;

/** Hint for how a segment's value is accessed. */
export type AccessStrategy = "Mixed" | "Named" | "Positional";

export const AccessStrategy = {
  Mixed: "Mixed" as AccessStrategy,
  Named: "Named" as AccessStrategy,
  Positional: "Positional" as AccessStrategy,
  default: "Mixed" as AccessStrategy,
};

/** The selector of a single path segment. */
export type PathSelector =
  | { kind: "Unrecognized" }
  | { kind: "Root" }
  | { kind: "Wildcard" }
  | { kind: "Key"; key: string }
  | { kind: "Index"; index: number }
  | { kind: "Slice"; slice: SliceSelector }
  | { kind: "Union"; members: PathSegment[] };

/** A linear-collection slice `[start:end:step]`; each part is optional. */
export interface SliceSelector {
  start?: number;
  end?: number;
  step?: number;
}

/** A single atomic segment of a JSONPath. */
export interface PathSegment {
  accessStrategy: AccessStrategy;
  selector: PathSelector;
}

/** A sequence of path segments directly connected (by `.` or brackets) without any recursive descent operator. */
export interface RecursiveDescentSegment {
  segments: PathSegment[];
}

/** The deconstructed JSONPath: segments split by the recursive descent operator `..`. */
export interface RecursiveDescentSegments {
  groups: RecursiveDescentSegment[];
}

// ---------------------------------------------------------------------------
// constructor helpers (ports of the json_path_*_segment! /
// new_recursive_descent_segment(s)! macros — ADR 0004/0005: declarative
// constructors keep the data-driven tables readable)
// ---------------------------------------------------------------------------

export function rootSegment(): PathSegment {
  return { accessStrategy: "Mixed", selector: { kind: "Root" } };
}

export function wildcardSegment(): PathSegment {
  return { accessStrategy: "Mixed", selector: { kind: "Wildcard" } };
}

export function keySegment(key: string): PathSegment {
  return { accessStrategy: "Named", selector: { kind: "Key", key } };
}

export function indexSegment(index: number): PathSegment {
  return { accessStrategy: "Positional", selector: { kind: "Index", index } };
}

export function sliceSegment(start?: number, end?: number, step?: number): PathSegment {
  const slice: SliceSelector = {};
  if (start !== undefined) slice.start = start;
  if (end !== undefined) slice.end = end;
  if (step !== undefined) slice.step = step;
  return { accessStrategy: "Positional", selector: { kind: "Slice", slice } };
}

export function unionSegment(accessStrategy: AccessStrategy, ...members: PathSegment[]): PathSegment {
  return { accessStrategy, selector: { kind: "Union", members } };
}

export function descentSegment(...segments: PathSegment[]): RecursiveDescentSegment {
  return { segments };
}

export function descentSegments(...groups: RecursiveDescentSegment[]): RecursiveDescentSegments {
  return { groups };
}

// ---------------------------------------------------------------------------
// rendering (ports of the fmt::Display impls)
// ---------------------------------------------------------------------------

/** A key renders bare (dot notation) only if it starts with an ASCII letter
 * and contains only ASCII letters, digits, or underscores; otherwise it needs
 * the bracket-quote form `['key']`. Explicit char check, no regex (ADR 0005). */
export function keyNeedsBrackets(key: string): boolean {
  const first = key.codePointAt(0);
  if (first === undefined) return true;
  const isLetter = (first >= 65 && first <= 90) || (first >= 97 && first <= 122);
  if (!isLetter) return true;
  for (const ch of key.slice(1)) {
    const c = ch.codePointAt(0);
    if (c === undefined) return true;
    const ok = (c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || ch === "_";
    if (!ok) return true;
  }
  return false;
}

/** Renders `[start:end:step]`, keeping the colons needed to preserve positions, e.g. `[1:5:2]`, `[1:-5]`, `[:5]`, `[::2]`. */
export function renderSlice(slice: SliceSelector): string {
  let s = "[";
  if (slice.start !== undefined) {
    s += String(slice.start) + ":";
  }
  if (slice.end !== undefined) {
    if (slice.start === undefined) s += ":";
    s += String(slice.end);
  }
  if (slice.step !== undefined) {
    if (slice.start === undefined && slice.end === undefined) s += ":";
    s += ":" + String(slice.step);
  }
  return s + "]";
}

export function renderSelector(selector: PathSelector): string {
  switch (selector.kind) {
    case "Unrecognized":
      return "";
    case "Root":
      return "$";
    case "Wildcard":
      return "*";
    case "Key":
      return keyNeedsBrackets(selector.key) ? `['${selector.key}']` : selector.key;
    case "Index":
      return `[${selector.index}]`;
    case "Slice":
      return renderSlice(selector.slice);
    case "Union": {
      const parts = selector.members.map((member) => {
        const rendered = renderSelector(member.selector);
        // strip one layer of brackets so members do not double-wrap
        if (rendered.startsWith("[") && rendered.endsWith("]") && rendered.length >= 2) {
          return rendered.slice(1, -1);
        }
        return rendered;
      });
      return `[${parts.join(",")}]`;
    }
  }
}

export function renderSegment(segment: PathSegment): string {
  return renderSelector(segment.selector);
}

/** Joins the rendered segments: the first stands alone; a bracket-form segment attaches directly; anything else joins with `.`. */
export function renderDescentSegment(segment: RecursiveDescentSegment): string {
  const parts = segment.segments.map(renderSegment).filter((rendered) => rendered !== "");
  if (parts.length === 0) return "";
  let result = parts[0]!;
  let i = 1;
  while (i < parts.length) {
    const part = parts[i]!;
    const partIsBracket = part.startsWith("[") && part.endsWith("]");
    if (partIsBracket) {
      result += part;
    } else {
      if (!result.endsWith(".")) result += ".";
      result += part;
      if (i !== parts.length - 1) {
        const next = parts[i + 1]!;
        if (!(next.startsWith("[") && next.endsWith("]"))) result += ".";
      }
    }
    i += 1;
  }
  return result;
}

/** Joins the non-empty descent groups with `..`. */
export function renderSegments(segments: RecursiveDescentSegments): string {
  return segments.groups
    .map(renderDescentSegment)
    .filter((rendered) => rendered !== "")
    .join("..");
}

// ---------------------------------------------------------------------------
// the PathTokenizer port: roles the core needs from the world; implementations
// live in the module's adapters
// ---------------------------------------------------------------------------

/**
 * Tokenizer/splitter port used by the path parse use cases. Each method is one
 * explicit step of the parse pipeline; implementations (e.g. the regex
 * tokenizer in `adapters/regex_tokenizer.ts`) provide the matching mechanics.
 */
export interface PathTokenizer {
  /** Step 1: split a path on the recursive descent operator `..`, respecting brackets and quotes. */
  splitRecursiveDescent(path: string): string[];
  /** Step 2: split a descent part on the dot `.` delimiter, respecting brackets and quotes. */
  splitDotNotation(part: string): string[];
  /** Step 3: split a dot part into bracket contents and non-bracket text, e.g. `book[0][3]title` -> `"book"`, `"0"`, `"3"`, `"title"`. */
  splitBrackets(part: string): string[];
  /** Step 4a: split a bracket content on union commas `,`, respecting quotes. */
  splitUnion(content: string): string[];
  /** Step 4b: if the token is a quoted string (`'...'`, `"..."`, `` `...` ``), return the unquoted content. */
  extractQuoted(token: string): string | undefined;
  /** Step 4b: if the token is a positional index (`-?digits`), return it. */
  parseIndex(token: string): number | undefined;
  /** Step 4b: if the token is a slice (`start:end:step`, any part optional), return it. */
  parseSlice(token: string): SliceSelector | undefined;
}
