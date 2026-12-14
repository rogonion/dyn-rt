// Iter subdomain domain: control-flow decisions returned by the walk
// callbacks (port of libs/rust/metadatamodel/src/iter/domain.rs — go's
// callback return tuples).
//
// TS adaptation: Rust's `pub const CONTINUE` etc. become static readonly
// fields.

/**
 * What the `forEach` callback decides for the current field/group (go's
 * `ForeachCallback` returns).
 */
export class Visit {
  /** `true` terminates the whole walk. */
  terminate: boolean;
  /** `true` skips descending into the field/group's nested fields. */
  skipFields: boolean;

  constructor(terminate = false, skipFields = false) {
    this.terminate = terminate;
    this.skipFields = skipFields;
  }

  /** Continue the walk, descending into groups. */
  static readonly CONTINUE: Visit = new Visit(false, false);
  /** Terminate the whole walk. */
  static readonly TERMINATE: Visit = new Visit(true, false);
}

/**
 * What the `filter` callback decides for the current field/group (go's
 * `FilterCallback` returns).
 */
export class FilterDecision {
  /** `false` removes the field/group from the model. */
  retain: boolean;
  /** `true` skips filtering the field/group's nested fields. */
  skipFields: boolean;

  constructor(retain: boolean, skipFields = false) {
    this.retain = retain;
    this.skipFields = skipFields;
  }

  /** Keep the field/group and filter its nested fields too. */
  static readonly RETAIN: FilterDecision = new FilterDecision(true, false);
  /** Remove the field/group. */
  static readonly REMOVE: FilterDecision = new FilterDecision(false, false);
}
