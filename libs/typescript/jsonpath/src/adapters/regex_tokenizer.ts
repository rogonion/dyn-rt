// The regex tokenizer adapter (port of
// libs/rust/jsonpath/src/adapters/regex_tokenizer.rs) — the ONLY place in the
// crate allowed to use regex (ADR 0002/0007). Each regex is a named,
// single-purpose pattern applied in one explicit step of the parse pipeline
// (ADR 0005). JS RegExp has no `(?x)` free-spacing mode, so the patterns are
// written condensed; the named groups carry the same names as the Rust ones.

import type { PathTokenizer, SliceSelector } from "../domain/parse.ts";

// Matches bracketed selector expressions `[...]` (ignoring internal dots) OR
// the standalone recursive descent operator `..`. Used in step 1.
export const RECURSIVE_DESCENT_SPLIT_REGEX = /\[(?:'[^'\\]*(?:\\\\.[^'\\]*)*'|"[^"\\]*(?:\\\\.[^"\\]*)*"|[^\]])+\]|(?<descent>\.\.)/g;

// Matches bracketed selector expressions `[...]` OR the standalone dot `.`.
// Used in step 2.
export const MEMBER_DOT_NOTATION_REGEX = /\[(?:'[^'\\]*(?:\\\\.[^'\\]*)*'|"[^"\\]*(?:\\\\.[^"\\]*)*"|[^\]])+\]|(?<dot>\.)/g;

// Splits a part into bracket contents (`ibracket`) and non-bracket text
// (`obracket`). Used in step 3.
export const BRACKET_SPLIT_REGEX = /\[(?<ibracket>(?:'[^'\\]*(?:\\\\.[^'\\]*)*'|"[^"\\]*(?:\\\\.[^"\\]*)*"|[^\]])+)\]|(?<obracket>[^\[]+)/g;

// Matches a positional index: an optionally negative integer, anchored.
export const POSITIONAL_INDEX_REGEX = /^(?<position>-?\d+)$/;

// Matches a linear collection slice `start:end:step` (all parts optional,
// negatives allowed), e.g. `:`, `1:5`, `::2`, `-1:-5:-1`. Unanchored, like the
// Rust original.
export const SLICE_SELECTOR_REGEX = /(?<start>-?\d*):(?<end>-?\d*)(?::(?<step>-?\d*))?/;

// Matches the union splitter `,` while ignoring commas inside quotes.
// Used in step 4a.
export const UNION_SPLIT_REGEX = /'[^'\\]*(?:\\\\.[^'\\]*)*'|"[^"\\]*(?:\\\\.[^"\\]*)*"|`[^`\\]*(?:\\\\.[^`\\]*)*`|(?<comma>,)/g;

// Matches a fully quoted string and captures the unquoted content per quote
// style: single, double, backtick.
export const QUOTE_EXTRACTOR_REGEX = /^(?:'(?<single>[^'\\]*(?:\\\\.[^'\\]*)*)'|"(?<double>[^"\\]*(?:\\\\.[^"\\]*)*)"|`(?<backtick>[^`\\]*(?:\\\\.[^`\\]*)*)`)$/;

/** The default PathTokenizer: the named regexes above applied in the explicit step order of the parse pipeline. */
export class RegexPathTokenizer implements PathTokenizer {
  splitRecursiveDescent(path: string): string[] {
    const segments: string[] = [];
    let lastDescentEndIndex = 0;
    RECURSIVE_DESCENT_SPLIT_REGEX.lastIndex = 0;
    for (const capture of path.matchAll(RECURSIVE_DESCENT_SPLIT_REGEX)) {
      const descent = capture.groups?.descent;
      if (descent !== undefined) {
        segments.push(path.slice(lastDescentEndIndex, capture.index));
        lastDescentEndIndex = capture.index! + capture[0].length;
      }
    }
    // append the final segment
    segments.push(path.slice(lastDescentEndIndex));
    return segments;
  }

  splitDotNotation(part: string): string[] {
    const segments: string[] = [];
    let lastDotEndIndex = 0;
    MEMBER_DOT_NOTATION_REGEX.lastIndex = 0;
    for (const capture of part.matchAll(MEMBER_DOT_NOTATION_REGEX)) {
      const dot = capture.groups?.dot;
      if (dot !== undefined) {
        segments.push(part.slice(lastDotEndIndex, capture.index));
        lastDotEndIndex = capture.index! + capture[0].length;
      }
    }
    // append the final segment
    segments.push(part.slice(lastDotEndIndex));
    return segments;
  }

  splitBrackets(part: string): string[] {
    const segments: string[] = [];
    BRACKET_SPLIT_REGEX.lastIndex = 0;
    for (const capture of part.matchAll(BRACKET_SPLIT_REGEX)) {
      const inBracket = capture.groups?.ibracket;
      if (inBracket !== undefined) {
        segments.push(inBracket);
        continue;
      }
      const outBracket = capture.groups?.obracket;
      if (outBracket !== undefined) {
        const trimmed = outBracket.trim();
        if (trimmed !== "") segments.push(trimmed);
      }
    }
    return segments;
  }

  splitUnion(content: string): string[] {
    const parts: string[] = [];
    let lastUnionEndIndex = 0;
    UNION_SPLIT_REGEX.lastIndex = 0;
    for (const capture of content.matchAll(UNION_SPLIT_REGEX)) {
      const comma = capture.groups?.comma;
      if (comma !== undefined) {
        parts.push(content.slice(lastUnionEndIndex, capture.index));
        lastUnionEndIndex = capture.index! + capture[0].length;
      }
    }
    // append the final part
    parts.push(content.slice(lastUnionEndIndex));
    return parts;
  }

  extractQuoted(token: string): string | undefined {
    const capture = QUOTE_EXTRACTOR_REGEX.exec(token);
    if (capture === null) return undefined;
    const groups = capture.groups ?? {};
    return groups.single ?? groups.double ?? groups.backtick;
  }

  parseIndex(token: string): number | undefined {
    const capture = POSITIONAL_INDEX_REGEX.exec(token);
    if (capture === null) return undefined;
    const position = capture.groups?.position;
    if (position === undefined) return undefined;
    const parsed = Number.parseInt(position, 10);
    return Number.isNaN(parsed) ? undefined : parsed;
  }

  parseSlice(token: string): SliceSelector | undefined {
    const capture = SLICE_SELECTOR_REGEX.exec(token);
    if (capture === null) return undefined;
    const groups = capture.groups ?? {};
    const slice: SliceSelector = {};
    const start = groups.start !== undefined && groups.start !== "" ? Number.parseInt(groups.start, 10) : NaN;
    if (!Number.isNaN(start)) slice.start = start;
    const end = groups.end !== undefined && groups.end !== "" ? Number.parseInt(groups.end, 10) : NaN;
    if (!Number.isNaN(end)) slice.end = end;
    const step = groups.step !== undefined && groups.step !== "" ? Number.parseInt(groups.step, 10) : NaN;
    if (!Number.isNaN(step)) slice.step = step;
    if (slice.start !== undefined || slice.end !== undefined || slice.step !== undefined) {
      return slice;
    }
    return undefined;
  }
}
