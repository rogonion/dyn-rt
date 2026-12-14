// Data-driven suite for src/domain/builder.ts (ADR 0004/0009), mirroring
// libs/rust/uri/tests/domain/builder.rs: the validating uriBuilder() —
// setters validate with the grammar validators, build() composes (or throws
// the first recorded error), and build -> render -> reparse -> render
// round-trips. Plus the pct_encode cases (the builder's encode behavior).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { pctEncode, parse, QUERY_KEEP, FRAGMENT_KEEP, render, uriBuilder, UriError } from "../src/index.ts";
import type { Uri } from "../src/index.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

/** build -> render -> reparse -> render again; reports `ok::<render>` (stable) or `err::<message>` / `unstable::...`. */
function buildRoundtrip(build: () => Uri): string {
  let uri: Uri;
  try {
    uri = build();
  } catch (err) {
    return `err:${err instanceof UriError ? err.message : String(err)}`;
  }
  const once = render({ Absolute: uri });
  try {
    const again = parse(once);
    if (JSON.stringify(again) === JSON.stringify({ Absolute: uri })) {
      return `ok:${once}`;
    }
    return `unstable:${once}!=${render(again)}`;
  } catch (err) {
    return `unstable: reparse failed: ${String(err)} (${JSON.stringify(once)})`;
  }
}

test("UriBuilder cases (validating construction + round-trip)", () => {
  const testData: Case[] = [
    {
      testTitle: "scheme + reg-name host + path + query param",
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").authorityHost("md-router-kernel").pathSegments(["config"]).queryParam("op", "run").build()),
      expected: "ok:dynrt://md-router-kernel/config?op=run",
    },
    {
      testTitle: "userinfo + port + multi-segment path + fragment",
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").userinfo("user:pw").authorityHost("host").port(8080).pathSegments(["a", "b"]).fragment("sec").build()),
      expected: "ok:dynrt://user:pw@host:8080/a/b#sec",
    },
    {
      testTitle: "no authority: path becomes rootless (opaque form)",
      run: () => buildRoundtrip(() => uriBuilder().scheme("mailto").pathSegments(["ada@example.com"]).build()),
      expected: "ok:mailto:ada@example.com",
    },
    {
      testTitle: "IPv6 host with zone id",
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").ipv6Str("fe80::1%25eth0").pathSegments(["x"]).build()),
      expected: "ok:dynrt://[fe80::1%25eth0]/x",
    },
    {
      testTitle: "dotted-quad host becomes Ipv4; empty path stays empty",
      run: () => buildRoundtrip(() => uriBuilder().scheme("http").authorityHost("192.168.0.1").portStr("8080").build()),
      expected: "ok:http://192.168.0.1:8080",
    },
    {
      testTitle: "query values are pct-encoded where the charset disallows the char (space, &, =)",
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").authorityHost("h").queryParam("q", "a b&c=d").build()),
      expected: "ok:dynrt://h?q=a%20b%26c%3Dd",
    },
    {
      testTitle: "invalid scheme recorded at the setter, returned by build()",
      run: () => buildRoundtrip(() => uriBuilder().scheme("1bad").authorityHost("h").build()),
      expected: 'err:invalid scheme: "1bad"',
    },
    {
      testTitle: "missing scheme is an error at build()",
      run: () => buildRoundtrip(() => uriBuilder().authorityHost("h").build()),
      expected: 'err:invalid scheme: ""',
    },
    {
      testTitle: "invalid port",
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").authorityHost("h").portStr("8a").build()),
      expected: 'err:invalid port (not *DIGIT): "8a"',
    },
    {
      testTitle: "invalid path segment (space)",
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").pathSegments(["a b"]).build()),
      expected: 'err:invalid path: "a b"',
    },
    {
      testTitle: "userinfo without host is an authority error",
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").userinfo("u").build()),
      expected: 'err:invalid authority: "Some(\\"u\\")@None:None"',
    },
    {
      testTitle: 'fragment chars outside pchar/"/"/"?" are pct-encoded',
      run: () => buildRoundtrip(() => uriBuilder().scheme("dynrt").authorityHost("h").fragment("a b").build()),
      expected: "ok:dynrt://h#a%20b",
    },
  ];
  const report = new TestReport("builder_cases", "uri domain builder: uriBuilder() validating construction + round-trip (src/domain/builder.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("pctEncode cases (RFC 3986 unreserved + keep set, uppercase hex)", () => {
  const testData: Case[] = [
    { testTitle: "unreserved chars pass through", run: () => pctEncode("AZaz09-._~", ""), expected: "AZaz09-._~" },
    {
      testTitle: "everything else is %HH uppercase",
      run: () => pctEncode(" !\"#$%&'()*+,/:;<=>?@[\\]^`{|}", ""),
      expected: "%20%21%22%23%24%25%26%27%28%29%2A%2B%2C%2F%3A%3B%3C%3D%3E%3F%40%5B%5C%5D%5E%60%7B%7C%7D",
    },
    { testTitle: "query keep set keeps pchar + / + ? but encodes & and =", run: () => pctEncode("a&b=c?d/e:f", QUERY_KEEP), expected: "a%26b%3Dc?d/e:f" },
    { testTitle: "fragment keep set also keeps = (and &) but encodes a space", run: () => pctEncode("a b=c&d", FRAGMENT_KEEP), expected: "a%20b=c&d" },
    { testTitle: "non-ASCII is encoded per UTF-8 byte", run: () => pctEncode("é", ""), expected: "%C3%A9" },
  ];
  const report = new TestReport("pct_encode_cases", "uri domain builder: pctEncode (src/domain/builder.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
