// Core application use cases (port of libs/rust/metadatamodel/src/core/application.rs,
// which ports go-metadatamodel's `core`): property getters over the
// entity-map model, the templated `group:path_key` post-processing (schema
// path vs data path), and the strict cardinality check.
//
// Templates keep `[*]` all the way to the end (e.g.
// `$['group:fields'][*]['Bio'][*]`): `schemaPath` substitutes indices into
// every wildcard to address the field/group props inside the model, and
// `dataPath` additionally strips the `group:fields[*]` structure segments
// and resolves the remaining wildcards against the data to get the actual
// path to data.
//
// Rust `Result<T, MetadatamodelError>` becomes "return T or throw
// MetadatamodelError"; `Option` becomes `T | undefined`.

import { AccessStrategy, RegexPathTokenizer, parsePath, renderSegments } from "@dyn-rt/jsonpath";
import type { PathSelector, RecursiveDescentSegment, RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { asMap, asSequence, reflectClone, reflectRef, reflectTypeName, scalarString } from "@dyn-rt/reflect";
import { MetadatamodelError } from "../error.ts";
import { Cardinality, FIELDS_KEY, parseCardinality, props } from "./domain.ts";
import type { EntityMap, MetadataModel } from "./domain.ts";

// ---------------------------------------------------------------------------
// property getters
// ---------------------------------------------------------------------------

/**
 * Reads property `key` from a field/group entity map (any value — scalar,
 * entity map, sequence, or e.g. a hook reference with a real function
 * inside). Port of `prop`.
 */
export function prop(fieldGroup: MetadataModel, key: string): unknown {
  return Object.prototype.hasOwnProperty.call(fieldGroup, key) ? fieldGroup[key] : undefined;
}

/** Reads property `key` as a string, when it is one. Port of `prop_str`. */
export function propStr(fieldGroup: MetadataModel, key: string): string | undefined {
  return scalarString(prop(fieldGroup, key));
}

/** The templated JSONPath of a field/group (`group:path_key`). */
export function pathKeyOf(fieldGroup: MetadataModel): string {
  const key = propStr(fieldGroup, props.GROUP_PATH_KEY);
  if (key !== undefined && key !== "") {
    return key;
  }
  throw MetadatamodelError.missingProperty(props.GROUP_PATH_KEY);
}

/**
 * Display name of a field/group: `group:name`, else the last template
 * segment, else `defaultName` (go's GetFieldGroupName).
 */
export function nameOf(fieldGroup: MetadataModel, defaultName: string): string {
  const name = propStr(fieldGroup, props.GROUP_NAME);
  if (name !== undefined && name !== "") {
    return name;
  }
  const key = propStr(fieldGroup, props.GROUP_PATH_KEY);
  if (key !== undefined && key !== "") {
    const segments = parsePath(new RegexPathTokenizer(), key);
    const lastGroup = segments.groups[segments.groups.length - 1];
    const last = lastGroup?.segments[lastGroup.segments.length - 1];
    if (last !== undefined && last.selector.kind === "Key") {
      return last.selector.key;
    }
  }
  if (defaultName === "") {
    return "#unnamed";
  }
  return defaultName;
}

/** The first element of a sequence value, when it is a non-empty sequence. */
function sequenceFirst(value: unknown): unknown {
  const seq = asSequence(value);
  if (seq === undefined || seq.length === 0) return undefined;
  return seq[0];
}

/**
 * The fields map of a group: `group:fields` is always an array whose first
 * element is the entity map mapping field-name → field/group.
 */
export function fieldsOf(fieldGroup: MetadataModel): EntityMap {
  const fields = prop(fieldGroup, FIELDS_KEY);
  if (fields === undefined) {
    throw MetadatamodelError.invalidModel(`group has no ${JSON.stringify(FIELDS_KEY)} array`);
  }
  const first = sequenceFirst(fields);
  if (first === undefined) {
    throw MetadatamodelError.invalidModel(`${JSON.stringify(FIELDS_KEY)} is not a non-empty array`);
  }
  const map = asMap(first);
  if (map === undefined) {
    throw MetadatamodelError.invalidModel(`${JSON.stringify(FIELDS_KEY)}[0] is not an entity map`);
  }
  return map;
}

/**
 * The props map of a field: the field entry is always an array whose first
 * element is the props entity map.
 */
export function propsOf(field: unknown): EntityMap {
  const first = sequenceFirst(field);
  if (first === undefined) {
    throw MetadatamodelError.invalidModel("field entry is not a non-empty array of props");
  }
  const map = asMap(first);
  if (map === undefined) {
    throw MetadatamodelError.invalidModel("field props array[0] is not an entity map");
  }
  return map;
}

/**
 * Mutable variant of `fieldsOf`. TS adaptation: plain objects/arrays are
 * always mutable references, so the plain getter already returns a live
 * reference — this alias exists for API parity with the Rust `_mut` variant.
 */
export function fieldsOfMut(fieldGroup: MetadataModel): EntityMap {
  return fieldsOf(fieldGroup);
}

/** Mutable variant of `propsOf` (see `fieldsOfMut`). */
export function propsOfMut(field: unknown): EntityMap {
  return propsOf(field);
}

/**
 * Declared cardinality of a field/group: `field:cardinality` or
 * `group:cardinality`, defaulting to `Cardinality.Array`.
 */
export function cardinalityOf(fieldGroup: MetadataModel): Cardinality {
  for (const key of [props.FIELD_CARDINALITY, props.GROUP_CARDINALITY]) {
    const value = propStr(fieldGroup, key);
    if (value !== undefined) {
      const cardinality = parseCardinality(value);
      if (cardinality !== undefined) {
        return cardinality;
      }
    }
  }
  return Cardinality.Array;
}

/**
 * The node's depth in the metadata model tree (`group:depth`, root group =
 * `0`). Mandatory: a missing or non-integer value is an error.
 */
export function depthOf(fieldGroup: MetadataModel): number {
  const value = prop(fieldGroup, props.GROUP_DEPTH);
  if (value === undefined) {
    throw MetadatamodelError.missingProperty(props.GROUP_DEPTH);
  }
  if (typeof value === "number" && Number.isInteger(value)) {
    return value;
  }
  throw MetadatamodelError.invalidModel(`${JSON.stringify(props.GROUP_DEPTH)} is not an integer depth`);
}

/**
 * Stamps the mandatory `group:depth` on every group/field of the model tree
 * (root = `0`, direct fields/groups = `1`, …) — the auto depth record.
 * Existing values are overwritten.
 */
export function assignDepths(model: MetadataModel): void {
  assignDepthsAt(model, 0);
}

/**
 * Validates the mandatory `group:depth` record over the whole model tree:
 * every group/field (root included) must carry the CORRECT depth (root =
 * `0`). Called at every subdomain entry point that receives a model — a
 * missing or wrong depth is an error, never silently recomputed.
 */
export function validateDepths(model: MetadataModel): void {
  validateDepthsAt(model, 0, "$");
}

/**
 * Entry-point gate over a whole model: the mandatory `group:depth` record
 * AND the canonical structural `group:path_key` templates (see
 * `validatePathKeys`). Called at every subdomain entry point that receives
 * a model.
 */
export function validateModel(model: MetadataModel): void {
  validateDepths(model);
  validatePathKeys(model);
}

/**
 * Validates that every node's `group:path_key` is the CANONICAL structural
 * template for its position in the model tree: root is `$`, and each child
 * is `parent['group:fields'][*]['<name>'][*]` — name segments in BRACKET
 * form (so keys of any shape work) and the `[*]` running all the way to the
 * end, e.g. `$['group:fields'][*]['Details'][*]['group:fields'][*]['Bio'][*]`.
 * (Recommendation, not a rule: alphanumeric keys, since they also map to
 * native struct fields.) Short data-path forms (`$.Details[*].Bio[*]`) are
 * invalid at the model schema level: they do not address the model structure
 * (`dataPath` post-processing produces those, not the stored template).
 */
export function validatePathKeys(model: MetadataModel): void {
  validatePathKeysAt(model, "$", "$");
}

function validatePathKeysAt(group: MetadataModel, expectedTemplate: string, path: string): void {
  const actual = pathKeyOf(group);
  if (actual !== expectedTemplate) {
    throw MetadatamodelError.invalidModel(`${path}: ${JSON.stringify(props.GROUP_PATH_KEY)} is ${JSON.stringify(actual)}, not the canonical structural template ${JSON.stringify(expectedTemplate)}`);
  }
  if (!isGroup(group)) {
    return;
  }
  const fields = fieldsOf(group);
  for (const key of Object.keys(fields)) {
    const fieldProps = propsOf(fields[key]);
    const childTemplate = `${expectedTemplate}['group:fields'][*]['${key}'][*]`;
    validatePathKeysAt(fieldProps, childTemplate, `${path}.${key}`);
  }
}

function validateDepthsAt(group: MetadataModel, depth: number, path: string): void {
  let stamped: number;
  try {
    stamped = depthOf(group);
  } catch (err) {
    if (err instanceof MetadatamodelError && err.kind === "MissingProperty") {
      throw MetadatamodelError.invalidModel(`${path}: missing mandatory ${JSON.stringify(props.GROUP_DEPTH)}`);
    }
    throw err;
  }
  if (stamped !== depth) {
    throw MetadatamodelError.invalidModel(`${path}: ${JSON.stringify(props.GROUP_DEPTH)} is ${stamped}, expected ${depth}`);
  }
  if (!isGroup(group)) {
    return; // leaf field: depth checked, no children
  }
  const fields = fieldsOf(group);
  for (const key of Object.keys(fields)) {
    validateDepthsAt(propsOf(fields[key]), depth + 1, `${path}.${key}`);
  }
}

function assignDepthsAt(group: MetadataModel, depth: number): void {
  setProp(group, props.GROUP_DEPTH, depth);
  if (!isGroup(group)) {
    return; // leaf field: depth stamped, no children
  }
  const fields = fieldsOf(group);
  for (const key of Object.keys(fields)) {
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(key)} disappeared during depth assignment`);
    }
    assignDepthsAt(propsOf(entry), depth + 1);
  }
}

/**
 * Strict cardinality check: the value's shape must match the declaration —
 * `array` requires a sequence, `single` requires a non-sequence. No
 * dynamic exceptions.
 */
export function checkValueCardinality(value: unknown, cardinality: Cardinality): void {
  // TS adaptation: `reflectRef` never yields the Rust `Indirection`/`Enum`
  // variants (JS has no pointer wrappers or runtime enums — wrappers route to
  // Class/Unknown, TS enums to plain objects), so the unwrap-indirections
  // loop of the Rust original has no analogue here.
  const isSequence = reflectRef(value) === "Sequence";
  if ((cardinality === Cardinality.Array && isSequence) || (cardinality === Cardinality.Single && !isSequence)) {
    return;
  }
  if (cardinality === Cardinality.Array) {
    throw MetadatamodelError.cardinalityViolation(`declared 'array' but value is ${reflectTypeName(value)} (single)`);
  }
  throw MetadatamodelError.cardinalityViolation(`declared 'single' but value is a sequence (${reflectTypeName(value)})`);
}

/**
 * Whether a field/group props object is a group (has a `group:fields`
 * array). go's IsFieldAGroup additionally requires read order; here the
 * fields array alone decides, and read order defaults to the fields' key
 * order (see `readOrderOf`).
 */
export function isGroup(fieldGroup: MetadataModel): boolean {
  const seq = asSequence(prop(fieldGroup, FIELDS_KEY));
  return seq !== undefined && seq.length > 0;
}

/**
 * The read order of a group's fields: `group:read_order_of_fields` when
 * present, else the `group:fields[0]` map's key order (Rust refinement —
 * go errors when the property is absent).
 */
export function readOrderOf(fieldGroup: MetadataModel): string[] {
  const order = prop(fieldGroup, props.GROUP_READ_ORDER_OF_FIELDS);
  if (order !== undefined) {
    const seq = asSequence(order);
    if (seq === undefined) {
      throw MetadatamodelError.invalidModel(`${JSON.stringify(props.GROUP_READ_ORDER_OF_FIELDS)} is not an array`);
    }
    const out: string[] = [];
    for (const entry of seq) {
      const key = scalarString(entry);
      if (key === undefined) {
        throw MetadatamodelError.invalidModel(`${JSON.stringify(props.GROUP_READ_ORDER_OF_FIELDS)} entry is not a string`);
      }
      out.push(key);
    }
    return out;
  }
  return Object.keys(fieldsOf(fieldGroup));
}

/**
 * Whether any of the group's fields is itself a group (go's
 * DoesFieldGroupFieldsContainNestedGroupFields).
 */
export function containsNestedGroups(fieldGroup: MetadataModel): boolean {
  const fields = fieldsOf(fieldGroup);
  for (const key of Object.keys(fields)) {
    let fieldProps: EntityMap | undefined;
    try {
      fieldProps = propsOf(fields[key]);
    } catch {
      fieldProps = undefined;
    }
    if (fieldProps !== undefined && isGroup(fieldProps)) {
      return true;
    }
  }
  return false;
}

/**
 * Sets property `key` on a props map, replacing any existing entry (order
 * preserved — JS objects keep insertion order on re-assignment).
 */
export function setProp(object: EntityMap, key: string, value: unknown): void {
  object[key] = value;
}

/**
 * Merges `from`'s properties into `into` (right wins, insertion order kept).
 * go's MergeRightJsonObjectIntoLeft.
 */
export function mergeProps(into: EntityMap, from: EntityMap): void {
  for (const key of Object.keys(from)) {
    into[key] = reflectClone(from[key]);
  }
}

// ---------------------------------------------------------------------------
// templated group:path_key post-processing
// ---------------------------------------------------------------------------

/** Parses a `group:path_key` template into segments. */
export function parseTemplate(template: string): RecursiveDescentSegments {
  const segments = parsePath(new RegexPathTokenizer(), template);
  if (segments.groups.length === 0 || segments.groups.every((group) => group.segments.length === 0)) {
    throw MetadatamodelError.pathTemplateInvalid(`template ${JSON.stringify(template)} parsed to no segments`);
  }
  return segments;
}

/**
 * Schema path: the template with every `[*]` wildcard replaced, in order,
 * by the given indices — the actual path to the field/group props inside
 * the metadata model. Missing indices default to 0 (go behavior).
 */
export function schemaPath(template: string, indices: number[]): string {
  const segments = parseTemplate(template);
  let next = 0;
  const out: RecursiveDescentSegments = { groups: [] };
  for (const group of segments.groups) {
    const newGroup: RecursiveDescentSegment = { segments: [] };
    for (const segment of group.segments) {
      let selector = segment.selector;
      if (selector.kind === "Wildcard") {
        // go behavior: missing indices default to 0
        const index = indices[next] ?? 0;
        next += 1;
        selector = { kind: "Index", index };
      }
      newGroup.segments.push({ accessStrategy: AccessStrategy.Mixed, selector });
    }
    out.groups.push(newGroup);
  }
  return renderSegments(out);
}

/**
 * Data path: post-processes the template into the actual path to DATA.
 *
 * Every structural `group:fields[*]` (key + following wildcard) segment is
 * removed; each remaining `[*]` is replaced in order by the given indices.
 * When `cardinality` is `Cardinality.Single`, a trailing `[*]` is trimmed
 * instead of indexed (single values have no index). Missing indices default
 * to 0 (go behavior).
 */
export function dataPath(template: string, indices: number[], cardinality: Cardinality): string {
  const segments = parseTemplate(template);
  let next = 0;
  const lastGroupLen = segments.groups.length > 0 ? segments.groups[segments.groups.length - 1]!.segments.length : 0;

  const outGroups: RecursiveDescentSegment[] = [];
  for (let groupIndex = 0; groupIndex < segments.groups.length; groupIndex++) {
    const group = segments.groups[groupIndex]!;
    const newGroup: RecursiveDescentSegment = { segments: [] };
    let skipNextWildcard = false;
    for (let position = 0; position < group.segments.length; position++) {
      const segment = group.segments[position]!;
      if (skipNextWildcard) {
        // the [*] belonging to a group:fields key: drop it too
        skipNextWildcard = false;
        if (segment.selector.kind === "Wildcard") {
          continue;
        }
      }
      if (segment.selector.kind === "Key" && segment.selector.key === FIELDS_KEY) {
        // structural schema segment: drop it and its wildcard
        skipNextWildcard = true;
      } else if (segment.selector.kind === "Wildcard") {
        const isTrailingWildcard = groupIndex === segments.groups.length - 1 && position === lastGroupLen - 1;
        if (isTrailingWildcard && cardinality === Cardinality.Single) {
          continue; // single values have no index: trim the [*]
        }
        // go behavior: missing indices default to 0
        const index = indices[next] ?? 0;
        next += 1;
        newGroup.segments.push({ accessStrategy: AccessStrategy.Positional, selector: { kind: "Index", index } });
      } else {
        newGroup.segments.push({ accessStrategy: otherStrategy(segment.selector), selector: segment.selector });
      }
    }
    outGroups.push(newGroup);
  }

  // drop groups left empty by the group:fields removal
  const kept = outGroups.filter((group) => group.segments.length > 0);
  if (kept.length === 0) {
    return "$";
  }
  return renderSegments({ groups: kept });
}

/**
 * Model-aware data path: walks the template together with the model, so
 * each field/group's DECLARED cardinality decides whether its `[*]` is
 * replaced by the next index (`array`, the default) or dropped (`single`).
 * `indexLastWildcard` controls the trailing wildcard (the leaf field's
 * own value index): `false` reads the whole value (used by the flattener
 * and unflattener for cell/group reads).
 */
export function dataPathModelAware(template: string, model: MetadataModel, indices: number[], indexLastWildcard: boolean): string {
  const segments = parseTemplate(template);
  const flat: PathSelector[] = [];
  for (const group of segments.groups) {
    for (const segment of group.segments) {
      flat.push(segment.selector);
    }
  }
  const total = flat.length;

  const outGroup: RecursiveDescentSegment = { segments: [] };
  let next = 0;
  let currentGroup = model;
  let i = 0;
  while (i < total) {
    const selector = flat[i]!;
    if (selector.kind === "Root") {
      outGroup.segments.push({ accessStrategy: AccessStrategy.Mixed, selector: { kind: "Root" } });
      i += 1;
    } else if (selector.kind === "Key" && selector.key === FIELDS_KEY) {
      // structural schema segment: drop it and its wildcard
      i += i + 1 < total && flat[i + 1]!.kind === "Wildcard" ? 2 : 1;
    } else if (selector.kind === "Key") {
      // find the field/group in the current group to learn its cardinality
      const entry = fieldsOf(currentGroup)[selector.key];
      if (entry === undefined) {
        // not in the model (e.g. a suffix key): render as-is
        outGroup.segments.push({ accessStrategy: AccessStrategy.Named, selector: { kind: "Key", key: selector.key } });
        i += 1;
        continue;
      }
      const fieldProps = propsOf(entry);
      outGroup.segments.push({ accessStrategy: AccessStrategy.Named, selector: { kind: "Key", key: selector.key } });
      if (i + 1 < total && flat[i + 1]!.kind === "Wildcard") {
        const lastWildcard = i + 2 >= total;
        const indexIt = !lastWildcard || indexLastWildcard;
        if (indexIt && cardinalityOf(fieldProps) === Cardinality.Array) {
          const index = indices[next] ?? 0;
          next += 1;
          outGroup.segments.push({ accessStrategy: AccessStrategy.Positional, selector: { kind: "Index", index } });
        }
        // single cardinality (or dropped last wildcard): no segment
        i += 2;
      } else {
        i += 1;
      }
      currentGroup = fieldProps;
    } else if (selector.kind === "Wildcard") {
      // stray wildcard not owned by a model field: index it
      const lastWildcard = i + 1 >= total;
      if (!lastWildcard || indexLastWildcard) {
        const index = indices[next] ?? 0;
        next += 1;
        outGroup.segments.push({ accessStrategy: AccessStrategy.Positional, selector: { kind: "Index", index } });
      }
      i += 1;
    } else {
      outGroup.segments.push({ accessStrategy: otherStrategy(selector), selector });
      i += 1;
    }
  }

  return renderSegments({ groups: [outGroup] });
}

/**
 * Data path with wildcards KEPT as `[*]` (no index substitution): strips
 * the structural `group:fields[*]` pairs like `dataPath` but leaves every
 * remaining wildcard in place. Used by the filter subdomain to iterate all
 * values of a field (go's JsonPathToValue with
 * `replaceArrayPathPlaceholderWithActualIndexes=false`).
 */
export function dataPathKeepWildcards(template: string): string {
  const segments = parseTemplate(template);

  const outGroups: RecursiveDescentSegment[] = [];
  for (const group of segments.groups) {
    const newGroup: RecursiveDescentSegment = { segments: [] };
    let skipNextWildcard = false;
    for (const segment of group.segments) {
      if (skipNextWildcard) {
        // the [*] belonging to a group:fields key: drop it too
        skipNextWildcard = false;
        if (segment.selector.kind === "Wildcard") {
          continue;
        }
      }
      if (segment.selector.kind === "Key" && segment.selector.key === FIELDS_KEY) {
        skipNextWildcard = true;
      } else {
        newGroup.segments.push({ accessStrategy: otherStrategy(segment.selector), selector: segment.selector });
      }
    }
    outGroups.push(newGroup);
  }

  const kept = outGroups.filter((group) => group.segments.length > 0);
  if (kept.length === 0) {
    return "$";
  }
  return renderSegments({ groups: kept });
}

function otherStrategy(selector: PathSelector): AccessStrategy {
  switch (selector.kind) {
    case "Key":
      return AccessStrategy.Named;
    case "Index":
    case "Slice":
      return AccessStrategy.Positional;
    default:
      return AccessStrategy.Mixed;
  }
}
