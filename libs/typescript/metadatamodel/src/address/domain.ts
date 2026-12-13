// Address domain: node ids — the short unique identification of a
// field/group: `<depth>.<key>` (e.g. `1.Name`, `1.Details`, `2.Bio`),
// combining the mandatory `group:depth` with the key that is unique within
// the parent's `group:fields` object. The root's id is ROOT_ID (`0.$`).
// (Port of libs/rust/metadatamodel/src/address/domain.rs.)
//
// This is the alternative to the long canonical `group:path_key` template
// for automated tasks (generated SQL, cursor walks, ...): ids are short,
// and the application module finds/walks nodes by them.

/** The root node's id: `0.$`. */
export const ROOT_ID = "0.$";

/** A field/group node id: `<depth>.<key>`. */
export class NodeId {
  depth: number;
  key: string;

  constructor(key: string, depth: number) {
    this.key = key;
    this.depth = depth;
  }

  static new(key: string, depth: number): NodeId {
    return new NodeId(key, depth);
  }

  /** The root node's id. */
  static root(): NodeId {
    return NodeId.new("$", 0);
  }

  /**
   * Parses `<depth>.<key>` — splits at the FIRST dot, so the key may itself
   * contain dots (e.g. `2.First.Name` → depth 2, key `First.Name`).
   */
  static parse(id: string): NodeId | undefined {
    const dot = id.indexOf(".");
    if (dot < 0) return undefined;
    const depthStr = id.slice(0, dot);
    const key = id.slice(dot + 1);
    // Rust's `depth.parse::<i64>()`: optional sign + digits, nothing else
    if (!/^[+-]?\d+$/.test(depthStr)) return undefined;
    if (key === "") return undefined;
    return NodeId.new(key, Number(depthStr));
  }

  toString(): string {
    return `${this.depth}.${this.key}`;
  }

  equals(other: NodeId): boolean {
    return this.depth === other.depth && this.key === other.key;
  }
}

/** The id of the field/group named `key` at `depth`. */
export function fieldId(key: string, depth: number): string {
  return NodeId.new(key, depth).toString();
}

// ---------------------------------------------------------------------------
// RowKey: the row key of a flattened table cell
// ---------------------------------------------------------------------------

/**
 * A row key in a flattened (2D/CSV-like) table: the quoted tree id of the
 * field/group plus the VIEW-only index parts (never stored in the model):
 *
 * ```text
 * row_key   := qid view?
 * qid       := "'" depth "." raw_key "'"     // raw_key verbatim; ' escaped as ''
 * view      := ("@" index)? group_seg*       // 0-based header indices
 * group_seg := ("=" | "|") qid "@" index     // innermost group first
 * ```
 *
 * e.g. `'1.Name'`, `'1.Skills'@0` (field in separate columns),
 * `'4.latitude'='3.Coords'@0` (field inside a 1-depth group in separate
 * columns), `'4.x'='3.G'@0|='1.Coords'@2` (n-depth group view).
 *
 * Only the `qid` parts are model-resident (depth via `group:depth` + the
 * parent-unique key); the `@`/group parts are computed at flatten/view time
 * from the `view:*` props. Escaping is unconditional: `'` → `''` inside
 * every quoted segment, so keys containing quotes or the separator symbols
 * (`@ = | .`) parse unambiguously.
 */
export class RowKey {
  /** The field/group's tree id. */
  id: NodeId;
  /** Field-in-separate-columns header index (`@i`, 0-based). */
  fieldIndex: number | undefined;
  /** Enclosing groups in separate columns, innermost first: `[group id, header index]`. */
  groups: Array<[NodeId, number]>;

  constructor(id: NodeId, fieldIndex: number | undefined, groups: Array<[NodeId, number]>) {
    this.id = id;
    this.fieldIndex = fieldIndex;
    this.groups = groups;
  }

  static new(id: NodeId): RowKey {
    return new RowKey(id, undefined, []);
  }

  static withFieldIndex(id: NodeId, fieldIndex: number): RowKey {
    return new RowKey(id, fieldIndex, []);
  }

  /** Parses a row key; `undefined` when malformed. */
  static parse(s: string): RowKey | undefined {
    // char-based (code-point based in TS), so non-ASCII keys work
    const chars = [...s];
    let pos = 0;
    const first = parseQid(chars, pos);
    if (first === undefined) return undefined;
    pos = first.pos;
    const id = first.id;
    let fieldIndex: number | undefined;
    if (chars[pos] === "@") {
      pos += 1;
      const parsed = parseIndex(chars, pos);
      if (parsed === undefined) return undefined;
      fieldIndex = parsed.index;
      pos = parsed.pos;
    }
    const groups: Array<[NodeId, number]> = [];
    while (chars[pos] === "=" || chars[pos] === "|") {
      pos += 1;
      const groupId = parseQid(chars, pos);
      if (groupId === undefined) return undefined;
      pos = groupId.pos;
      if (chars[pos] !== "@") return undefined;
      pos += 1;
      const parsed = parseIndex(chars, pos);
      if (parsed === undefined) return undefined;
      pos = parsed.pos;
      groups.push([groupId.id, parsed.index]);
    }
    if (pos !== chars.length) {
      return undefined; // trailing garbage
    }
    return new RowKey(id, fieldIndex, groups);
  }

  toString(): string {
    let out = quoteId(this.id);
    if (this.fieldIndex !== undefined) {
      out += `@${this.fieldIndex}`;
    }
    for (let i = 0; i < this.groups.length; i++) {
      const separator = i === 0 ? "=" : "|";
      const [groupId, index] = this.groups[i]!;
      out += `${separator}${quoteId(groupId)}@${index}`;
    }
    return out;
  }

  equals(other: RowKey): boolean {
    if (!this.id.equals(other.id) || this.fieldIndex !== other.fieldIndex || this.groups.length !== other.groups.length) {
      return false;
    }
    return this.groups.every((group, i) => {
      const otherGroup = other.groups[i]!;
      return group[0].equals(otherGroup[0]) && group[1] === otherGroup[1];
    });
  }
}

/** Renders a node id as a quoted segment: `'<depth>.<key>'` with `'` → `''`. */
function quoteId(id: NodeId): string {
  return `'${id.depth}.${id.key.replace(/'/g, "''")}'`;
}

/**
 * Parses a quoted segment at `pos` (must start with `'`); returns the id and
 * the position past the closing quote. Unescapes `''` → `'`.
 */
function parseQid(chars: string[], pos: number): { id: NodeId; pos: number } | undefined {
  if (chars[pos] !== "'") return undefined;
  pos += 1;
  let depth = "";
  while (pos < chars.length && isAsciiDigit(chars[pos]!)) {
    depth += chars[pos];
    pos += 1;
  }
  if (chars[pos] !== "." || depth === "") return undefined;
  pos += 1;
  let key = "";
  for (;;) {
    const c = chars[pos];
    if (c === undefined) return undefined; // unterminated quote
    if (c === "'") {
      if (chars[pos + 1] === "'") {
        key += "'";
        pos += 2;
      } else {
        pos += 1;
        break;
      }
    } else {
      key += c;
      pos += 1;
    }
  }
  if (key === "") return undefined;
  return { id: NodeId.new(key, Number(depth)), pos };
}

function parseIndex(chars: string[], pos: number): { index: number; pos: number } | undefined {
  const start = pos;
  while (pos < chars.length && isAsciiDigit(chars[pos]!)) {
    pos += 1;
  }
  if (pos === start) return undefined;
  return { index: Number(chars.slice(start, pos).join("")), pos };
}

function isAsciiDigit(c: string): boolean {
  return c >= "0" && c <= "9";
}
