// Filter subdomain domain: the query-condition vocabulary, the logical
// operator, and the condition-processor port (go's `FilterContext` /
// `ConditionTrue`). Port of
// libs/rust/metadatamodel/src/filter/domain.rs.
//
// TS adaptation: Rust's `pub mod` const namespaces become `as const` objects
// (`condition.NO_OF_ENTRIES_GREATER_THAN`), and the `LogicalOperator` enum
// becomes a const object + string-literal union with a `parseLogicalOperator`
// function.

import type { EntityMap } from "../core/domain.ts";

/** Keys inside a filter condition's data object (go's `FilterCondition*`). */
export const conditionProps = {
  VALUE: "Value",
  VALUES: "Values",
  DATE_TIME_FORMAT: "DateTimeFormat",
  CASE_INSENSITIVE: "CaseInsensitive",
  ASSUMED_FIELD_TYPE: "AssumedFieldType",
} as const;

/** Keys of a query condition object (go's `QueryCondition*` / `QuerySection*`). */
export const query = {
  TYPE: "Type",
  NEGATE: "Negate",
  VALUE: "Value",
  LOGICAL_OPERATOR: "LogicalOperator",
  TYPE_LOGICAL_OPERATOR: "LogicalOperator",
  TYPE_FIELD_GROUP: "FieldGroup",
  AND: "And",
  OR: "Or",
} as const;

/** The filter condition names — keys that map to condition processors
 * (go's `FilterCondition*`). */
export const condition = {
  NO_OF_ENTRIES_GREATER_THAN: "NoOfEntriesGreaterThan",
  NO_OF_ENTRIES_LESS_THAN: "NoOfEntriesLessThan",
  NO_OF_ENTRIES_EQUAL_TO: "NoOfEntriesEqualTo",
  GREATER_THAN: "GreaterThan",
  LESS_THAN: "LessThan",
  EQUAL_TO: "EqualTo",
  BEGINS_WITH: "BeginsWith",
  ENDS_WITH: "EndsWith",
  CONTAINS: "Contains",
} as const;

/** Assumed field types in a filter condition (go's `core.FieldType*`). */
export const fieldType = {
  TEXT: "Text",
  NUMBER: "Number",
  TIMESTAMP: "Timestamp",
  ANY: "Any",
} as const;

/** Datetime format granularity keys (go's `core.FieldDatetimeFormat*`). */
export const datetimeFormat = {
  YYYYMMDDHHMM: "yyyy-mm-dd hh:mm",
  YYYYMMDD: "yyyy-mm-dd",
  YYYYMM: "yyyy-mm",
  YYYY: "yyyy",
  MM: "mm",
  HHMM: "hh:mm",
} as const;

/**
 * The logical operator combining sub-conditions. (Rust's
 * `enum LogicalOperator` becomes a const object + string-literal union: the
 * canonical query values "And"/"Or" double as the variants.)
 */
export const LogicalOperator = {
  And: "And",
  Or: "Or",
} as const;
export type LogicalOperator = (typeof LogicalOperator)[keyof typeof LogicalOperator];

/** Parses a logical operator value ("And"/"Or"); `undefined` when invalid. */
export function parseLogicalOperator(value: string): LogicalOperator | undefined {
  switch (value) {
    case query.AND:
      return LogicalOperator.And;
    case query.OR:
      return LogicalOperator.Or;
    default:
      return undefined;
  }
}

/**
 * Context available to condition processors (go's `FilterContext`).
 *
 * TS adaptation: Rust's `silence_errors(&self) -> bool` trait method becomes
 * a boolean PROPERTY — in TS a class cannot have both a field and a method
 * of the same name, and the Rust `DataFilter` exposes `silence_errors` as a
 * public field anyway.
 */
export interface FilterContext {
  /** Retrieves the field/group props entity map at a schema path key inside
   * the metadata model. */
  getFieldGroupByPathKey(pathKey: string): EntityMap;
  /** When `true`, processor errors default the condition to `false`
   * instead of propagating. */
  readonly silenceErrors: boolean;
}

/**
 * A condition processor: decides whether `valueFound` satisfies `condition`
 * with the parameters in `filterValue` (a query-condition document — an
 * entity map, like the metadata model) (go's `ConditionTrue`).
 *
 * TS adaptation: Rust's `fn(&dyn FilterContext, ...) -> Result<bool, _>`
 * becomes a plain function that returns `boolean` and throws
 * `MetadatamodelError` on failure; `Box<dyn Reflect>` becomes `unknown`.
 */
export type ConditionProcessor = (ctx: FilterContext, pathKey: string, condition: string, valueFound: unknown, filterValue: EntityMap) => boolean;
