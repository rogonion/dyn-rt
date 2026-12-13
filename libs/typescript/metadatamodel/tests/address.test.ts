// Data-driven suite for the metadatamodel `address` subdomain (ADR 0004/0009):
// src/address/domain.ts + src/address/application.ts — node ids
// (`<depth>.<key>`), find_by_id, linear_dive, and parent/children/next/prev
// cursor moves, plus the RowKey grammar. Mirrors
// libs/rust/metadatamodel/tests/address/main.rs.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { FIELDS_KEY, assignDepths, props, propStr } from "../src/core/index.ts";
import { NodeId, RowKey, childrenOf, fieldId, findById, linearDive, nextInDive, parentOf, prevInDive } from "../src/address/index.ts";
import type { MetadataModel } from "../src/core/index.ts";

/** Root with fields ID, Name and nested group Details (City, ZipCode) —
 * canonical bracket-form path keys + stamped depths. */
function model(): MetadataModel {
  const m: MetadataModel = {
    [props.GROUP_PATH_KEY]: "$",
    [FIELDS_KEY]: [
      {
        ID: [{ [props.GROUP_PATH_KEY]: "$['group:fields'][*]['ID'][*]" }],
        Name: [{ [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Name'][*]" }],
        Details: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Details'][*]",
            [FIELDS_KEY]: [
              {
                City: [{ [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]" }],
                ZipCode: [{ [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Details'][*]['group:fields'][*]['ZipCode'][*]" }],
              },
            ],
          },
        ],
      },
    ],
  };
  assignDepths(m);
  return m;
}

type Outcome = { ok: string } | { err: string };

function runOutcome(fn: () => string): Outcome {
  try {
    return { ok: fn() };
  } catch (err) {
    return { err: err instanceof Error ? err.message : String(err) };
  }
}

interface AddressCase {
  testTitle?: string;
  run: () => Outcome;
  expected: Outcome;
}

const addressCases: AddressCase[] = [
  {
    testTitle: "field_id combines depth and key",
    run: () => runOutcome(() => fieldId("Bio", 2)),
    expected: { ok: "2.Bio" },
  },
  {
    testTitle: "NodeId::parse round-trips",
    run: () => runOutcome(() => NodeId.parse("2.Bio")?.toString() ?? "<invalid>"),
    expected: { ok: "2.Bio" },
  },
  {
    testTitle: "keys may contain dots (split at the first dot)",
    run: () =>
      runOutcome(() => {
        const id = NodeId.parse("2.First.Name");
        return id !== undefined ? `${id.depth}|${id.key}` : "<invalid>";
      }),
    expected: { ok: "2|First.Name" },
  },
  {
    testTitle: "a missing depth prefix is invalid",
    run: () => runOutcome(() => (NodeId.parse("Bio") !== undefined ? "ok" : "<invalid>")),
    expected: { ok: "<invalid>" },
  },
  {
    testTitle: "find_by_id locates a nested field by 2.City",
    run: () =>
      runOutcome(() => {
        const m = model();
        return propStr(findById(m, "2.City"), props.GROUP_PATH_KEY) ?? "<none>";
      }),
    expected: { ok: "$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]" },
  },
  {
    testTitle: "find_by_id locates the root via 0.$",
    run: () =>
      runOutcome(() => {
        const m = model();
        return propStr(findById(m, "0.$"), props.GROUP_PATH_KEY) ?? "<none>";
      }),
    expected: { ok: "$" },
  },
  {
    testTitle: "find_by_id of an unknown id is an Address error",
    run: () => runOutcome(() => (findById(model(), "3.Nope"), "ok")),
    expected: { err: "no field/group with id" },
  },
  {
    testTitle: "linear_dive is depth-first in read order, root first",
    run: () =>
      runOutcome(() =>
        linearDive(model())
          .map(([id]) => id.toString())
          .join(","),
      ),
    expected: { ok: "0.$,1.ID,1.Name,1.Details,2.City,2.ZipCode" },
  },
  {
    testTitle: "parent_of walks up one level",
    run: () => runOutcome(() => parentOf(model(), "2.City")?.toString() ?? "<root>"),
    expected: { ok: "1.Details" },
  },
  {
    testTitle: "parent_of the root is None",
    run: () => runOutcome(() => parentOf(model(), "0.$")?.toString() ?? "<root>"),
    expected: { ok: "<root>" },
  },
  {
    testTitle: "children_of lists direct children in read order",
    run: () =>
      runOutcome(() =>
        childrenOf(model(), "1.Details")
          .map((id) => id.toString())
          .join(","),
      ),
    expected: { ok: "2.City,2.ZipCode" },
  },
  {
    testTitle: "children_of a leaf field is empty",
    run: () => runOutcome(() => String(childrenOf(model(), "1.Name").length)),
    expected: { ok: "0" },
  },
  {
    testTitle: "next_in_dive moves the cursor forward in the dive",
    run: () => runOutcome(() => nextInDive(model(), "1.Name")?.toString() ?? "<end>"),
    expected: { ok: "1.Details" },
  },
  {
    testTitle: "prev_in_dive moves the cursor back (into the parent group)",
    run: () => runOutcome(() => prevInDive(model(), "2.City")?.toString() ?? "<start>"),
    expected: { ok: "1.Details" },
  },
  {
    testTitle: "next_in_dive at the last node is None",
    run: () => runOutcome(() => nextInDive(model(), "2.ZipCode")?.toString() ?? "<end>"),
    expected: { ok: "<end>" },
  },
];

test("address_cases: node ids (<depth>.<key>) + find/walk (findById, linearDive, parent/children/next/prev)", () => {
  const report = new TestReport("address_cases", "Suite for src/address: node ids (<depth>.<key>) + find/walk (findById, linearDive, parent/children/next/prev).");
  for (const testCase of addressCases) {
    const title = newTestTitle(testCase.testTitle);
    report.beginCase(title);
    const got = testCase.run();
    if ("ok" in testCase.expected && "ok" in got) {
      if (got.ok !== testCase.expected.ok) {
        report.failCase(`expected ${JSON.stringify(testCase.expected.ok)}, got ${JSON.stringify(got.ok)}`);
      }
    } else if ("err" in testCase.expected && "err" in got) {
      if (!got.err.includes(testCase.expected.err)) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expected.err)}, got ${got.err}`);
      }
    } else {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// RowKey cases: the flattened row-key grammar (quoted tree id + view indices)
// ---------------------------------------------------------------------------

interface RowKeyCase {
  testTitle?: string;
  run: () => Outcome;
  expected: Outcome;
}

function roundtrip(key: RowKey): Outcome {
  const rendered = key.toString();
  const parsed = RowKey.parse(rendered);
  if (parsed === undefined) return { ok: `PARSE-FAIL ${JSON.stringify(rendered)}` };
  if (!parsed.equals(key)) return { ok: `MISMATCH ${JSON.stringify(rendered)} -> ${JSON.stringify(parsed.toString())}` };
  return { ok: rendered };
}

const rowKeyCases: RowKeyCase[] = [
  {
    testTitle: "plain field row key",
    run: () => roundtrip(RowKey.new(NodeId.new("Name", 1))),
    expected: { ok: "'1.Name'" },
  },
  {
    testTitle: "field in separate columns: 0-based header index",
    run: () => roundtrip(RowKey.withFieldIndex(NodeId.new("Skills", 1), 0)),
    expected: { ok: "'1.Skills'@0" },
  },
  {
    testTitle: "1-depth group in separate columns: innermost group first",
    run: () => roundtrip(new RowKey(NodeId.new("latitude", 4), undefined, [[NodeId.new("Coords", 3), 0]])),
    expected: { ok: "'4.latitude'='3.Coords'@0" },
  },
  {
    testTitle: "n-depth group view: field index then group chain separated by |",
    run: () =>
      roundtrip(
        new RowKey(NodeId.new("X", 4), 2, [
          [NodeId.new("G", 3), 0],
          [NodeId.new("Coords", 1), 2],
        ]),
      ),
    expected: { ok: "'4.X'@2='3.G'@0|'1.Coords'@2" },
  },
  {
    testTitle: "single quotes are escaped by doubling, unconditionally",
    run: () => roundtrip(RowKey.new(NodeId.new("a'b", 1))),
    expected: { ok: "'1.a''b'" },
  },
  {
    testTitle: "separator symbols and dots inside a key are inert within quotes",
    run: () => roundtrip(RowKey.new(NodeId.new("a@b=c|d.e", 2))),
    expected: { ok: "'2.a@b=c|d.e'" },
  },
  {
    testTitle: "dotted key: depth parsed up to the first dot, key keeps the rest",
    run: () => roundtrip(RowKey.new(NodeId.new("First.Name", 2))),
    expected: { ok: "'2.First.Name'" },
  },
  {
    testTitle: "non-ASCII keys round-trip",
    run: () => roundtrip(RowKey.new(NodeId.new("名前", 1))),
    expected: { ok: "'1.名前'" },
  },
  {
    testTitle: "unquoted id is invalid",
    run: () => runOutcome(() => RowKey.parse("1.Name")?.toString() ?? "<invalid>"),
    expected: { ok: "<invalid>" },
  },
  {
    testTitle: "non-numeric index is invalid",
    run: () => runOutcome(() => RowKey.parse("'1.Name'@x")?.toString() ?? "<invalid>"),
    expected: { ok: "<invalid>" },
  },
  {
    testTitle: "trailing garbage is invalid",
    run: () => runOutcome(() => RowKey.parse("'1.Name'@0junk")?.toString() ?? "<invalid>"),
    expected: { ok: "<invalid>" },
  },
  {
    testTitle: "dangling group separator is invalid",
    run: () => runOutcome(() => RowKey.parse("'1.Name'=")?.toString() ?? "<invalid>"),
    expected: { ok: "<invalid>" },
  },
];

test("rowkey_cases: the flattened row-key grammar (quoted tree id + view indices)", () => {
  const report = new TestReport("rowkey_cases", "Suite for src/address/domain.ts RowKey: the flattened row-key grammar (quoted tree id + view indices).");
  for (const testCase of rowKeyCases) {
    const title = newTestTitle(testCase.testTitle);
    report.beginCase(title);
    const got = testCase.run();
    if ("ok" in testCase.expected && "ok" in got) {
      if (got.ok !== testCase.expected.ok) {
        report.failCase(`expected ${JSON.stringify(testCase.expected.ok)}, got ${JSON.stringify(got.ok)}`);
      }
    } else if ("err" in testCase.expected && "err" in got) {
      if (!got.err.includes(testCase.expected.err)) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expected.err)}, got ${got.err}`);
      }
    } else {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
