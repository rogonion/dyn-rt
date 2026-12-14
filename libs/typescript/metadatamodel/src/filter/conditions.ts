// Condition processors (port of
// libs/rust/metadatamodel/src/filter/conditions.rs — go's `IsConditionTrue` /
// `IsNumberOfEntriesConditionTrue` / `IsTextConditionTrue` /
// `IsNumberConditionTrue` / `IsTimestampConditionTrue` /
// `IsDefaultEqualTrue`): decide whether a value found in the source data
// satisfies one filter condition.
//
// Rust `Result<bool, MetadatamodelError>` becomes "return boolean or throw
// MetadatamodelError".

import { areEqual } from "@dyn-rt/manipulation";
import { asSequence, reflectRef, scalarBigint, scalarBool, scalarNumber, scalarString } from "@dyn-rt/reflect";
import type { EntityMap } from "../core/domain.ts";
import { MetadatamodelError } from "../error.ts";
import { condition, conditionProps, datetimeFormat, fieldType } from "./domain.ts";
import type { ConditionProcessor, FilterContext } from "./domain.ts";

/**
 * The default set of condition processors, keyed by condition name (go's
 * `DefaultFilterProcessors`).
 */
export function defaultFilterProcessors(): Array<[string, ConditionProcessor]> {
  return [
    [condition.NO_OF_ENTRIES_GREATER_THAN, isConditionTrue],
    [condition.NO_OF_ENTRIES_LESS_THAN, isConditionTrue],
    [condition.NO_OF_ENTRIES_EQUAL_TO, isConditionTrue],
    [condition.GREATER_THAN, isConditionTrue],
    [condition.LESS_THAN, isConditionTrue],
    [condition.EQUAL_TO, isConditionTrue],
    [condition.BEGINS_WITH, isConditionTrue],
    [condition.ENDS_WITH, isConditionTrue],
    [condition.CONTAINS, isConditionTrue],
  ];
}

/**
 * Dispatches one filter condition (go's `IsConditionTrue`): entry-count
 * conditions go to `numberOfEntriesConditionTrue`; everything else
 * is dispatched on the condition's `AssumedFieldType` — and when the value
 * found is a sequence, ANY element satisfying the condition counts.
 */
export function isConditionTrue(ctx: FilterContext, pathKey: string, filterCondition: string, valueFound: unknown, filterValue: EntityMap): boolean {
  switch (filterCondition) {
    case condition.NO_OF_ENTRIES_GREATER_THAN:
    case condition.NO_OF_ENTRIES_LESS_THAN:
    case condition.NO_OF_ENTRIES_EQUAL_TO:
      return numberOfEntriesConditionTrue(ctx, pathKey, filterCondition, valueFound, filterValue);
    default:
      break;
  }

  const assumedValue = filterValue[conditionProps.ASSUMED_FIELD_TYPE];
  if (assumedValue === undefined) {
    return errorOrDefault(ctx, `filter condition property '${conditionProps.ASSUMED_FIELD_TYPE}' not found`, false);
  }
  const assumed = scalarString(assumedValue);
  if (assumed === undefined) {
    return errorOrDefault(ctx, `filter condition property '${conditionProps.ASSUMED_FIELD_TYPE}' is not a string`, false);
  }

  if (reflectRef(valueFound) === "Sequence") {
    const sequence = asSequence(valueFound)!;
    for (let index = 0; index < sequence.length; index++) {
      const element = sequence[index];
      if (element === undefined) continue;
      if (dispatchAssumedType(ctx, pathKey, filterCondition, element, filterValue, assumed)) {
        return true;
      }
    }
    return false;
  }

  return dispatchAssumedType(ctx, pathKey, filterCondition, valueFound, filterValue, assumed);
}

/** Routes to the text/number/timestamp/default processor by assumed field
 * type (go's switch in `IsConditionTrue`). */
function dispatchAssumedType(ctx: FilterContext, pathKey: string, filterCondition: string, valueFound: unknown, filterValue: EntityMap, assumed: string): boolean {
  switch (assumed) {
    case fieldType.TEXT:
      return textConditionTrue(ctx, pathKey, filterCondition, valueFound, filterValue);
    case fieldType.NUMBER:
      return numberConditionTrue(ctx, pathKey, filterCondition, valueFound, filterValue);
    case fieldType.TIMESTAMP:
      return timestampConditionTrue(ctx, pathKey, filterCondition, valueFound, filterValue);
    default:
      return defaultEqualTrue(ctx, pathKey, filterCondition, valueFound, filterValue);
  }
}

/**
 * `NoOfEntries*` conditions: compares the length of a sequence value
 * (go's `IsNumberOfEntriesConditionTrue`).
 */
export function numberOfEntriesConditionTrue(ctx: FilterContext, _pathKey: string, filterCondition: string, valueFound: unknown, filterValue: EntityMap): boolean {
  const sequence = asSequence(valueFound);
  if (sequence === undefined) {
    return false;
  }
  const length = sequence.length;

  const values = compareValuesI64(ctx, filterValue);
  for (const value of values) {
    const hit = (() => {
      switch (filterCondition) {
        case condition.NO_OF_ENTRIES_EQUAL_TO:
          return value === length;
        case condition.NO_OF_ENTRIES_GREATER_THAN:
          return value > length;
        case condition.NO_OF_ENTRIES_LESS_THAN:
          return value < length;
        default:
          return errorOrDefault(ctx, `unsupported filter condition '${filterCondition}'`, false);
      }
    })();
    if (hit) {
      return true;
    }
  }
  return false;
}

/**
 * Text conditions: EqualTo / BeginsWith / EndsWith / Contains against
 * string values, honoring `CaseInsensitive` (go's `IsTextConditionTrue`).
 */
export function textConditionTrue(ctx: FilterContext, _pathKey: string, filterCondition: string, valueFound: unknown, filterValue: EntityMap): boolean {
  const caseInsensitive = scalarBool(filterValue[conditionProps.CASE_INSENSITIVE]) ?? false;

  const valuesToCompare: string[] = [];
  const single = filterValue[conditionProps.VALUE];
  if (single !== undefined) {
    const s = scalarString(single);
    if (s === undefined) {
      return errorOrDefault(ctx, `filter condition property '${conditionProps.VALUE}' is not a string`, false);
    }
    valuesToCompare.push(caseInsensitive ? s.toLowerCase() : s);
  } else {
    const multiple = filterValue[conditionProps.VALUES];
    if (multiple !== undefined) {
      const sequence = asSequence(multiple);
      if (sequence === undefined) {
        return errorOrDefault(ctx, `filter condition property '${conditionProps.VALUES}' is not an array`, false);
      }
      for (const item of sequence) {
        const s = scalarString(item);
        if (s === undefined) {
          return errorOrDefault(ctx, `filter condition property '${conditionProps.VALUES}' entries must be strings`, false);
        }
        valuesToCompare.push(caseInsensitive ? s.toLowerCase() : s);
      }
    } else {
      return errorOrDefault(ctx, `filter condition property '${conditionProps.VALUE}' not found`, false);
    }
  }

  const valueFoundString = scalarString(valueFound);
  if (valueFoundString === undefined) {
    return false;
  }
  const haystack = caseInsensitive ? valueFoundString.toLowerCase() : valueFoundString;

  for (const value of valuesToCompare) {
    let hit: boolean;
    switch (filterCondition) {
      case condition.EQUAL_TO:
        hit = haystack === value;
        break;
      case condition.BEGINS_WITH:
        hit = haystack.startsWith(value);
        break;
      case condition.ENDS_WITH:
        hit = haystack.endsWith(value);
        break;
      case condition.CONTAINS:
        hit = haystack.includes(value);
        break;
      default:
        return errorOrDefault(ctx, `unsupported filter condition '${filterCondition}'`, false);
    }
    if (hit) {
      return true;
    }
  }
  return false;
}

/**
 * Number conditions: EqualTo / GreaterThan / LessThan against numeric
 * values (go's `IsNumberConditionTrue`).
 */
export function numberConditionTrue(ctx: FilterContext, _pathKey: string, filterCondition: string, valueFound: unknown, filterValue: EntityMap): boolean {
  const values = compareValuesF64(ctx, filterValue);

  const valueFoundFloat = asF64(valueFound);
  if (valueFoundFloat === undefined) {
    return false;
  }

  for (const value of values) {
    let hit: boolean;
    switch (filterCondition) {
      case condition.EQUAL_TO:
        hit = valueFoundFloat === value;
        break;
      case condition.GREATER_THAN:
        hit = valueFoundFloat > value;
        break;
      case condition.LESS_THAN:
        hit = valueFoundFloat < value;
        break;
      default:
        return errorOrDefault(ctx, `unsupported filter condition '${filterCondition}'`, false);
    }
    if (hit) {
      return true;
    }
  }
  return false;
}

/**
 * Timestamp conditions: EqualTo / GreaterThan / LessThan on RFC 3339
 * timestamps, compared at the granularity of the condition's
 * `DateTimeFormat` (go's `IsTimestampConditionTrue`).
 */
export function timestampConditionTrue(ctx: FilterContext, _pathKey: string, filterCondition: string, valueFound: unknown, filterValue: EntityMap): boolean {
  const formatValue = filterValue[conditionProps.DATE_TIME_FORMAT];
  if (formatValue === undefined) {
    return errorOrDefault(ctx, `filter condition property '${conditionProps.DATE_TIME_FORMAT}' not found`, false);
  }
  const format = scalarString(formatValue);
  if (format === undefined) {
    return errorOrDefault(ctx, `filter condition property '${conditionProps.DATE_TIME_FORMAT}' is not a string`, false);
  }

  // collect the comparison values as parsed timestamps
  const valuesToCompare: Timestamp[] = [];
  const rawValues = valueOrValues(ctx, filterValue);
  for (const raw of rawValues) {
    const s = scalarString(raw);
    if (s === undefined) {
      return errorOrDefault(ctx, `filter condition property '${conditionProps.VALUE}' must be an RFC 3339 string`, false);
    }
    const ts = Timestamp.parseRfc3339(s);
    if (ts === undefined) {
      return errorOrDefault(ctx, `error parsing filter condition value \`${s}\` to time`, false);
    }
    valuesToCompare.push(ts);
  }

  const valueFoundString = scalarString(valueFound);
  if (valueFoundString === undefined) {
    return false;
  }
  const valueFoundTime = Timestamp.parseRfc3339(valueFoundString);
  if (valueFoundTime === undefined) {
    return false;
  }

  for (const value of valuesToCompare) {
    const foundParts = valueFoundTime.partsForFormat(format);
    const valueParts = value.partsForFormat(format);
    const ordering = compareParts(foundParts, valueParts);
    let hit: boolean;
    switch (filterCondition) {
      case condition.EQUAL_TO:
        hit = ordering === 0;
        break;
      case condition.GREATER_THAN:
        hit = ordering > 0;
        break;
      case condition.LESS_THAN:
        hit = ordering < 0;
        break;
      default:
        return errorOrDefault(ctx, `unsupported filter condition '${filterCondition}'`, false);
    }
    if (hit) {
      return true;
    }
  }
  return false;
}

/**
 * Default (Any-typed) condition: EqualTo via deep equality (go's
 * `IsDefaultEqualTrue`).
 */
export function defaultEqualTrue(ctx: FilterContext, _pathKey: string, filterCondition: string, valueFound: unknown, filterValue: EntityMap): boolean {
  const values = valueOrValues(ctx, filterValue);

  switch (filterCondition) {
    case condition.EQUAL_TO:
      for (const value of values) {
        if (areEqual(valueFound, value)) {
          return true;
        }
      }
      return false;
    default:
      return errorOrDefault(ctx, `unsupported filter condition '${filterCondition}'`, false);
  }
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

/**
 * The `Value`/`Values` entries of a filter condition as values: the single
 * `Value` entry, or every element of the `Values` sequence.
 */
function valueOrValues(ctx: FilterContext, filterValue: EntityMap): unknown[] {
  const single = filterValue[conditionProps.VALUE];
  if (single !== undefined) {
    return [single];
  }
  const multiple = filterValue[conditionProps.VALUES];
  if (multiple !== undefined) {
    const sequence = asSequence(multiple);
    if (sequence !== undefined) {
      return [...sequence];
    }
    return errorOrDefault(ctx, `filter condition property '${conditionProps.VALUES}' is not an array`, []);
  }
  return errorOrDefault(ctx, `filter condition property '${conditionProps.VALUE}' or '${conditionProps.VALUES}' not found`, []);
}

/** `Value`/`Values` of the filter condition as i64 (go converts to int). */
function compareValuesI64(ctx: FilterContext, filterValue: EntityMap): number[] {
  const raw = valueOrValues(ctx, filterValue);
  const out: number[] = [];
  for (const value of raw) {
    const f = asF64(value);
    if (f === undefined) {
      return errorOrDefault(ctx, "filter condition value is not a number", []);
    }
    // Rust: `f as i64` truncates toward zero
    out.push(Math.trunc(f));
  }
  return out;
}

/**
 * `Value`/`Values` of the filter condition as f64 (numeric strings are
 * parsed too, mirroring go's conversion to float64).
 */
function compareValuesF64(ctx: FilterContext, filterValue: EntityMap): number[] {
  const raw = valueOrValues(ctx, filterValue);
  const out: number[] = [];
  for (const value of raw) {
    const f = asF64(value);
    if (f === undefined) {
      return errorOrDefault(ctx, "filter condition value is not a number", []);
    }
    out.push(f);
  }
  return out;
}

/** Numeric view of a value (numbers as-is, numeric strings parsed). */
function asF64(value: unknown): number | undefined {
  const num = scalarNumber(value);
  if (num !== undefined) {
    return num;
  }
  // TS adaptation: Rust's `reflect_scalar_i64` has no separate analogue in TS
  // (integers are numbers), but bigint scalars still get a numeric view.
  const big = scalarBigint(value);
  if (big !== undefined) {
    return Number(big);
  }
  const s = scalarString(value);
  if (s !== undefined) {
    const parsed = Number(s.trim());
    return s.trim() !== "" && !Number.isNaN(parsed) ? parsed : undefined;
  }
  return undefined;
}

/**
 * When the context silences errors, the result defaults (`fallback`) instead
 * of failing (go's `returnErrorOrFalse`).
 */
function errorOrDefault<T>(ctx: FilterContext, message: string, fallback: T): T {
  if (ctx.silenceErrors) {
    return fallback;
  }
  throw MetadatamodelError.filter(message);
}

/** Lexicographic comparison of two number vectors (Rust's `Vec<i64>::cmp`). */
function compareParts(a: number[], b: number[]): number {
  const len = Math.min(a.length, b.length);
  for (let i = 0; i < len; i++) {
    const x = a[i]!;
    const y = b[i]!;
    if (x < y) return -1;
    if (x > y) return 1;
  }
  if (a.length < b.length) return -1;
  if (a.length > b.length) return 1;
  return 0;
}

// ---------------------------------------------------------------------------
// timestamps (std-only, explicit RFC 3339 parsing — no external date crate
// in core per ADR 0002)
// ---------------------------------------------------------------------------

/**
 * A parsed RFC 3339 timestamp: civil date-time parts plus the UTC offset
 * in minutes.
 */
export class Timestamp {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
  offsetMinutes: number;

  constructor(year: number, month: number, day: number, hour: number, minute: number, second: number, offsetMinutes: number) {
    this.year = year;
    this.month = month;
    this.day = day;
    this.hour = hour;
    this.minute = minute;
    this.second = second;
    this.offsetMinutes = offsetMinutes;
  }

  /** Parses `YYYY-MM-DDTHH:MM:SS[.fraction][Z|±HH:MM]` explicitly. */
  static parseRfc3339(input: string): Timestamp | undefined {
    // TS adaptation: the Rust original checks the BYTE length (< 20); for
    // ASCII timestamps char length is the same, and non-ASCII input simply
    // fails the digit checks below.
    if (input.length < 20) {
      return undefined;
    }
    // YYYY-MM-DD
    const year = parseDigits(input.slice(0, 4));
    if (year === undefined || input[4] !== "-") return undefined;
    const month = parseDigits(input.slice(5, 7));
    if (month === undefined || input[7] !== "-") return undefined;
    const day = parseDigits(input.slice(8, 10));
    if (day === undefined || (input[10] !== "T" && input[10] !== " ")) return undefined;
    const hour = parseDigits(input.slice(11, 13));
    if (hour === undefined || input[13] !== ":") return undefined;
    const minute = parseDigits(input.slice(14, 16));
    if (minute === undefined || input[16] !== ":") return undefined;
    const second = parseDigits(input.slice(17, 19));
    if (second === undefined) return undefined;

    // optional fractional seconds (skipped — second granularity is
    // enough for the supported datetime formats)
    let rest = input.slice(19);
    if (rest.startsWith(".")) {
      let end = 1;
      while (end < rest.length && rest[end]! >= "0" && rest[end]! <= "9") end += 1;
      rest = rest.slice(end);
    }

    // zone: Z or ±HH:MM
    let offsetMinutes: number;
    if (rest === "Z" || rest === "") {
      offsetMinutes = 0;
    } else if (rest.startsWith("+") || rest.startsWith("-")) {
      const sign = rest.startsWith("-") ? -1 : 1;
      const offset = rest.slice(1);
      if (offset.length < 5 || offset[2] !== ":") return undefined;
      const oh = parseDigits(offset.slice(0, 2));
      const om = parseDigits(offset.slice(3, 5));
      if (oh === undefined || om === undefined) return undefined;
      offsetMinutes = sign * (oh * 60 + om);
    } else {
      return undefined;
    }

    return new Timestamp(year, month, day, hour, minute, second, offsetMinutes);
  }

  /**
   * The comparison parts at the granularity of the datetime format
   * (go compares year, then month, then day, ... per format).
   */
  partsForFormat(format: string): number[] {
    switch (format) {
      case datetimeFormat.YYYY:
        return [this.year];
      case datetimeFormat.YYYYMM:
        return [this.year, this.month];
      case datetimeFormat.YYYYMMDD:
        return [this.year, this.month, this.day];
      case datetimeFormat.YYYYMMDDHHMM:
        return [this.year, this.month, this.day, this.hour, this.minute];
      case datetimeFormat.MM:
        return [this.month];
      case datetimeFormat.HHMM:
        return [this.hour, this.minute];
      default:
        // unknown format: full timestamp
        return [this.year, this.month, this.day, this.hour, this.minute, this.second];
    }
  }
}

/** Parses exactly the ASCII digits of `s` as a number. */
function parseDigits(s: string): number | undefined {
  if (s === "" || ![...s].every((c) => c >= "0" && c <= "9")) {
    return undefined;
  }
  return Number(s);
}
