// Filter subdomain application use case (port of
// libs/rust/metadatamodel/src/filter/application.rs — go-metadatamodel/filter's
// `DataFilter`): evaluate a query condition against every entry of a root
// sequence in the source data and return the indexes that DID NOT pass.
//
// Query condition shapes (go's doc.go example; the documents are entity
// maps, like the metadata model itself):
// - `{"Type": "LogicalOperator", "LogicalOperator": "And"|"Or", "Negate": bool,
//     "Value": [<query condition>, ...]}`
// - `{"Type": "FieldGroup", "Negate": bool, "Value": {"<schema path key>": {"<condition>": {...}}}}`
//
// Rust `Result<T, MetadatamodelError>` becomes "return T or throw
// MetadatamodelError".

import { DynObject } from "@dyn-rt/manipulation";
import { asMap, asSequence, reflectClone, reflectRef, scalarBool, scalarString } from "@dyn-rt/reflect";
import { dataPathKeepWildcards, parseTemplate, validateModel } from "../core/index.ts";
import type { EntityMap, MetadataModel } from "../core/index.ts";
import { MetadatamodelError } from "../error.ts";
import { defaultFilterProcessors } from "./conditions.ts";
import { LogicalOperator, parseLogicalOperator, query } from "./domain.ts";
import type { ConditionProcessor, FilterContext } from "./domain.ts";

/**
 * Filters source data whose structure is defined by a metadata model (go's
 * `DataFilter`).
 */
export class DataFilter implements FilterContext {
  /** The source data to filter (the root value at `rootJsonPathToValue`
   * must be a sequence), as a DynObject handle. */
  source: DynObject;
  /** The metadata model describing the source data. */
  metadataModel: MetadataModel;
  /** Condition processors keyed by condition name. */
  processors: Array<[string, ConditionProcessor]>;
  /** When `true`, errors default the current condition to `false`. */
  silenceErrors: boolean;
  /** Sub-set of the metadata model acting as root context (default `$`). */
  rootJsonPathKey: string;
  /** Path to the data in `source` acting as root context (default `$`). */
  rootJsonPathToValue: string;

  constructor(source: DynObject, metadataModel: MetadataModel) {
    this.source = source;
    this.metadataModel = metadataModel;
    this.processors = defaultFilterProcessors();
    this.silenceErrors = false;
    this.rootJsonPathKey = "$";
    this.rootJsonPathToValue = "$";
  }

  static new(source: DynObject, metadataModel: MetadataModel): DataFilter {
    return new DataFilter(source, metadataModel);
  }

  /**
   * Runs `queryCondition` (an entity-map document, like the metadata
   * model) against every entry of the root sequence and returns the
   * indexes that did NOT pass the filter (go's `DataFilter.Filter`).
   * Empty `rootJsonPathKey`/`rootJsonPathToValue` keep the current values.
   */
  filter(queryCondition: EntityMap, rootJsonPathKey = "", rootJsonPathToValue = ""): number[] {
    validateModel(this.metadataModel);
    if (rootJsonPathKey !== "") {
      this.rootJsonPathKey = rootJsonPathKey;
    }
    if (rootJsonPathToValue !== "") {
      this.rootJsonPathToValue = rootJsonPathToValue;
    }

    const rootSegments = parseTemplate(this.rootJsonPathToValue);
    let rootValues: unknown[];
    try {
      rootValues = this.source.get(rootSegments);
    } catch (err) {
      throw MetadatamodelError.manipulation(DataFilter.messageOf(err));
    }
    const rootValue = rootValues[0];
    if (rootValue === undefined) {
      throw MetadatamodelError.filter("get root value yielded 0 results");
    }
    if (reflectRef(rootValue) !== "Sequence") {
      throw MetadatamodelError.filter("root value should be a sequence");
    }

    // iterate the root sequence's entries: `<root>[*]`
    const elementsSegments = parseTemplate(`${this.rootJsonPathToValue}[*]`);
    let elements: unknown[];
    try {
      elements = this.source.get(elementsSegments);
    } catch (err) {
      throw MetadatamodelError.manipulation(DataFilter.messageOf(err));
    }

    const excludeIndexes: number[] = [];
    const queryIsEmpty = Object.keys(queryCondition).length === 0;
    for (let index = 0; index < elements.length; index++) {
      if (queryIsEmpty) {
        continue; // empty query keeps everything
      }
      const ok = this.isQueryConditionTrue(queryCondition, elements[index]);
      if (!ok) {
        excludeIndexes.push(index);
      }
    }
    return excludeIndexes;
  }

  /**
   * Evaluates one query condition against the current value (go's
   * `isQueryConditionTrue`).
   */
  private isQueryConditionTrue(queryCondition: EntityMap, currentValue: unknown): boolean {
    const conditionType = scalarString(queryCondition[query.TYPE]);
    if (conditionType === undefined) {
      return this.errorOrFalse(`key '${query.TYPE}' is not valid`);
    }
    switch (conditionType) {
      case query.TYPE_LOGICAL_OPERATOR:
        return this.isLogicalOperatorTrue(queryCondition, currentValue);
      case query.TYPE_FIELD_GROUP:
        return this.isFieldGroupTrue(queryCondition, currentValue);
      default:
        return this.errorOrFalse(`unknown query condition type: ${conditionType}`);
    }
  }

  /**
   * `LogicalOperator` condition: `Value` is a sequence of sub-conditions
   * combined with And/Or, then flipped when `Negate` (go's
   * `isRecursiveLogicalOperatorTrue`).
   */
  private isLogicalOperatorTrue(queryCondition: EntityMap, currentValue: unknown): boolean {
    const negate = negateOf(queryCondition);
    const operator = logicalOperatorOf(this, queryCondition);
    const value = queryCondition[query.VALUE];
    const conditions = value === undefined ? undefined : asSequence(value);
    if (conditions === undefined) {
      return this.errorOrFalse(`key '${query.VALUE}' is not valid`);
    }

    const results: boolean[] = [];
    for (const conditionValue of conditions) {
      const conditionMap = asMap(conditionValue);
      if (conditionMap === undefined) {
        return this.errorOrFalse("condition is not an object");
      }
      results.push(this.isQueryConditionTrue(conditionMap, currentValue));
    }

    const combined = operator === LogicalOperator.Or ? results.some((r) => r) : results.every((r) => r);
    return negate ? !combined : combined;
  }

  /**
   * `FieldGroup` condition: `Value` is a map from schema path keys to
   * per-field conditions, combined with And/Or, then flipped when
   * `Negate` (go's `isRecursiveFieldGroupTrue`).
   */
  private isFieldGroupTrue(queryCondition: EntityMap, currentValue: unknown): boolean {
    const negate = negateOf(queryCondition);
    const operator = logicalOperatorOf(this, queryCondition);
    const value = queryCondition[query.VALUE];
    const conditions = value === undefined ? undefined : asMap(value);
    if (conditions === undefined) {
      return this.errorOrFalse(`key '${query.VALUE}' is not valid`);
    }

    const results: boolean[] = [];
    // TS adaptation: map keys are always strings in TS, so the Rust
    // "field-group key is not a string" error has no analogue here.
    for (const pathKey of Object.keys(conditions)) {
      const conditionMap = asMap(conditions[pathKey]);
      if (conditionMap === undefined) {
        return this.errorOrFalse("condition is not an object");
      }
      results.push(this.isFieldGroupConditionTrue(pathKey, conditionMap, currentValue));
    }

    const combined = operator === LogicalOperator.Or ? results.some((r) => r) : results.every((r) => r);
    return negate ? !combined : combined;
  }

  /**
   * One field's conditions: resolves the schema path key to a data path
   * (wildcards kept), iterates every matched value, and ANDs the
   * conditions; OR over the matched values (go's
   * `isFieldGroupConditionTrue`).
   */
  private isFieldGroupConditionTrue(pathKey: string, queryCondition: EntityMap, currentValue: unknown): boolean {
    if (Object.keys(queryCondition).length === 0) {
      return this.errorOrFalse("query condition is empty");
    }

    // root-relative schema path key -> path to data in the source value
    // (Rust `replacen(.., 1)`: replace the FIRST occurrence only — a string
    // searchString in TS does exactly that)
    const currentKey = pathKey.replace(this.rootJsonPathKey, "$");
    const toValue = dataPathKeepWildcards(currentKey);
    const segments = parseTemplate(toValue);

    let orConditionTrue = false;
    let loopError: MetadatamodelError | undefined = undefined;

    try {
      DynObject.readOnly(currentValue).forEach(segments, (value) => {
        // AND over this field's conditions
        for (const conditionKey of Object.keys(queryCondition)) {
          const processor = this.processor(conditionKey);
          if (processor === undefined) {
            if (this.silenceErrors) {
              continue;
            }
            loopError = MetadatamodelError.filter(`no processor for filter condition '${conditionKey}'`);
            return false;
          }
          const conditionData = queryCondition[conditionKey];
          const filterValue = asMap(conditionData);
          if (filterValue === undefined) {
            if (this.silenceErrors) {
              continue;
            }
            loopError = MetadatamodelError.filter(`filter condition '${conditionKey}' data is not an object`);
            return false;
          }
          let processorResult: boolean;
          try {
            processorResult = processor(this, pathKey, conditionKey, value, filterValue);
          } catch (err) {
            if (this.silenceErrors) {
              continue;
            }
            loopError = err instanceof MetadatamodelError ? err : MetadatamodelError.filter(DataFilter.messageOf(err));
            return false;
          }
          if (!processorResult) {
            return true; // this value fails the AND: try the next value
          }
        }
        // all conditions true for this value
        orConditionTrue = true;
        return false; // stop iterating
      });
    } catch (err) {
      return this.errorOrFalse(DataFilter.messageOf(err));
    }
    if (loopError !== undefined) {
      return this.errorOrFalseErr(loopError);
    }
    return orConditionTrue;
  }

  private processor(conditionKey: string): ConditionProcessor | undefined {
    return this.processors.find(([name]) => name === conditionKey)?.[1];
  }

  /**
   * When `silenceErrors` is set, errors become `false` (go's
   * `returnErrorOrFalse`).
   */
  private errorOrFalse(message: string): boolean {
    if (this.silenceErrors) {
      return false;
    }
    throw MetadatamodelError.filter(message);
  }

  private errorOrFalseErr(err: MetadatamodelError): boolean {
    if (this.silenceErrors) {
      return false;
    }
    throw err;
  }

  private static messageOf(err: unknown): string {
    return err instanceof Error ? err.message : String(err);
  }

  // -- FilterContext -------------------------------------------------------

  getFieldGroupByPathKey(pathKey: string): EntityMap {
    const segments = parseTemplate(pathKey);
    const modelObj = DynObject.readOnly(this.metadataModel);
    let values: unknown[];
    try {
      values = modelObj.get(segments);
    } catch (err) {
      throw MetadatamodelError.manipulation(DataFilter.messageOf(err));
    }
    const first = values[0];
    if (first === undefined) {
      throw MetadatamodelError.filter("get field/group failed");
    }
    const props = asMap(first);
    if (props === undefined) {
      throw MetadatamodelError.filter("value found is not a model entity map");
    }
    return reflectClone(props);
  }

  // `silenceErrors` (the public boolean field above) IS the FilterContext
  // `silenceErrors` property — see the TS adaptation note in domain.ts.
}

/** The `Negate` flag of a query condition (default false). */
function negateOf(queryCondition: EntityMap): boolean {
  return scalarBool(queryCondition[query.NEGATE]) ?? false;
}

/** The `LogicalOperator` of a query condition (default And; must be valid). */
function logicalOperatorOf(ctx: FilterContext, queryCondition: EntityMap): LogicalOperator {
  const raw = scalarString(queryCondition[query.LOGICAL_OPERATOR]) ?? query.AND;
  const op = parseLogicalOperator(raw);
  if (op !== undefined) {
    return op;
  }
  if (ctx.silenceErrors) {
    return LogicalOperator.And;
  }
  throw MetadatamodelError.filter(`invalid logical operator '${raw}'`);
}
