// Data-driven domain suites for src/domain/* (ADR 0004/0009), mirroring
// libs/rust/uri/tests/domain/{grammar,ip,path,authority,reference}.rs:
// the grammar validators, the IP literal parse/render, and the tree
// renderers (path / authority / reference), each in one TestReport loop.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import {
  authorityToUriString,
  hasOnlyValidPct,
  hostToUriString,
  isValidHextet,
  isValidIpv4,
  isValidIpvFuture,
  isValidPort,
  isValidQueryOrFragment,
  isValidRegName,
  isValidScheme,
  isValidSegment,
  isValidSegmentNzNc,
  isValidUserinfo,
  isValidZoneId,
  Ipv4Address,
  Ipv6Address,
  pathToUriString,
  relativeRefToUriString,
  uriReferenceToUriString,
  uriToUriString,
} from "../src/index.ts";
import type { Authority, Host, Path, Uri, UriReference } from "../src/index.ts";

// --- grammar validators (tests/domain/grammar.rs) --------------------------

test("is_valid_scheme cases", () => {
  const testData: [string, boolean][] = [
    ["a", true],
    ["dynrt", true],
    ["a+b-c.9", true],
    ["http", true],
    ["1a", false],
    ["a b", false],
    ["", false],
    ["a:", false], // the colon is not part of the scheme itself
  ];
  const report = new TestReport("scheme_cases", "uri domain grammar: isValidScheme — ALPHA *( ALPHA / DIGIT / + / - / . ) (src/domain/grammar.ts)");
  for (const [input, expected] of testData) {
    report.beginCase(newTestTitle(`scheme ${JSON.stringify(input)}`));
    const got = isValidScheme(input);
    if (got !== expected) {
      report.failCase(`expected ${expected}, got ${got}`);
    }
  }
  report.finish();
});

test("component validator cases", () => {
  const testData: [string, string, boolean][] = [
    // userinfo = *( unreserved / pct-encoded / sub-delims / ":" )
    ["user", "userinfo", true],
    ["a:b@c", "userinfo", false], // raw '@' is not allowed in userinfo
    ["a%41b", "userinfo", true],
    ["a%4", "userinfo", false],
    // reg-name = *( unreserved / pct-encoded / sub-delims ) — empty allowed
    ["", "reg-name", true],
    ["md-router-kernel", "reg-name", true],
    ["example.com", "reg-name", true],
    ["a b", "reg-name", false],
    ["a%20b", "reg-name", true],
    ["%zz", "reg-name", false],
    // port = *DIGIT
    ["", "port", true],
    ["8080", "port", true],
    ["8a", "port", false],
    // segment = *pchar (':' and '@' allowed)
    ["", "segment", true],
    ["a:b@c", "segment", true],
    ["a b", "segment", false],
    // segment-nz-nc: non-empty, no ':'
    ["a", "segment-nz-nc", true],
    ["a:b", "segment-nz-nc", false],
    ["", "segment-nz-nc", false],
    // query / fragment = *( pchar / "/" / "?" )
    ["a/b?c=d", "query-or-fragment", true],
    ["a b", "query-or-fragment", false],
    // hextet = 1*4HEXDIG
    ["ffff", "hextet", true],
    ["12345", "hextet", false],
    ["g1", "hextet", false],
    // IPvFuture = "v" 1*HEXDIG "." 1*( unreserved / sub-delims / ":" )
    ["v1.a:b", "ipvfuture", true],
    ["vF.9", "ipvfuture", true],
    ["v1.", "ipvfuture", false],
    ["v.a", "ipvfuture", false],
    ["1.a", "ipvfuture", false],
    // ZoneID (after %25) = 1*( unreserved / pct-encoded )
    ["eth0", "zone-id", true],
    ["a%20b", "zone-id", true],
    ["a b", "zone-id", false],
  ];
  const report = new TestReport(
    "component_validator_cases",
    "uri domain grammar: userinfo / reg-name / port / segment / segment-nz-nc / query / hextet / ipvfuture / zone-id validators (src/domain/grammar.ts)",
  );
  for (const [input, component, expected] of testData) {
    report.beginCase(newTestTitle(`${component} ${JSON.stringify(input)}`));
    const got =
      component === "userinfo"
        ? isValidUserinfo(input)
        : component === "reg-name"
          ? isValidRegName(input)
          : component === "port"
            ? isValidPort(input)
            : component === "segment"
              ? isValidSegment(input)
              : component === "segment-nz-nc"
                ? isValidSegmentNzNc(input)
                : component === "query-or-fragment"
                  ? isValidQueryOrFragment(input)
                  : component === "hextet"
                    ? isValidHextet(input)
                    : component === "ipvfuture"
                      ? isValidIpvFuture(input)
                      : component === "zone-id"
                        ? isValidZoneId(input)
                        : undefined;
    if (got === undefined) {
      report.failCase(`unknown component ${component}`);
    } else if (got !== expected) {
      report.failCase(`expected ${expected}, got ${got}`);
    }
  }
  report.finish();
});

test("has_only_valid_pct cases", () => {
  const testData: [string, boolean][] = [
    ["a%20b", true],
    ["%41", true],
    ["%af", true],
    ["a%2", false],
    ["%zz", false],
    ["%%20", false],
    ["%", false],
    ["no-pct", true],
    ["%252", true], // %25 followed by '2'
  ];
  const report = new TestReport("pct_cases", "uri domain grammar: hasOnlyValidPct — every '%' starts a %HH triple (src/domain/grammar.ts)");
  for (const [input, expected] of testData) {
    report.beginCase(newTestTitle(`pct ${JSON.stringify(input)}`));
    const got = hasOnlyValidPct(input);
    if (got !== expected) {
      report.failCase(`expected ${expected}, got ${got}`);
    }
  }
  report.finish();
});

// --- IP literals (tests/domain/ip.rs) ------------------------------------------

test("Ipv4Address parse/render cases (dec-octet rules)", () => {
  const testData: [string, string][] = [
    ["192.168.0.1", "ok:192.168.0.1"],
    ["255.255.255.255", "ok:255.255.255.255"],
    ["0.0.0.0", "ok:0.0.0.0"],
    ["256.1.1.1", "err"], // dec-octet out of range
    ["01.2.3.4", "err"], // leading zero not allowed
    ["1.2.3", "err"],
    ["1.2.3.4.5", "err"],
    ["1.2.3.a", "err"],
  ];
  const report = new TestReport("ipv4_cases", "uri domain ip: isValidIpv4 + Ipv4Address parse/render (dec-octet rules) (src/domain/ip.ts)");
  for (const [input, expected] of testData) {
    report.beginCase(newTestTitle(`ipv4 ${JSON.stringify(input)}`));
    const ip = Ipv4Address.parse(input);
    const got = ip === undefined ? "err" : `ok:${ip.toUriString()}`;
    if (got !== expected) {
      report.failCase(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(got)}`);
    }
    // the validator agrees with the parser
    if (isValidIpv4(input) !== (ip !== undefined)) {
      report.failCase("isValidIpv4 and Ipv4Address.parse disagree");
    }
  }
  report.finish();
});

test("Ipv6Address parse + canonical compressed render (RFC 4291 + RFC 6874 zone)", () => {
  const testData: [string, string][] = [
    ["::", "ok:::"],
    ["::1", "ok:::1"],
    ["1::", "ok:1::"],
    ["1::2", "ok:1::2"],
    ["1:2:3:4:5:6:7:8", "ok:1:2:3:4:5:6:7:8"],
    ["1:2:3:4:5:6:7:8:9", "err"], // too many groups
    [":::", "err"],
    [":1:2", "err"], // leading ':' without "::"
    ["1:2:", "err"], // trailing ':' without "::"
    ["12345::", "err"], // hextet too long
    ["1:2:3:4:5:6:1.2.3.4", "ok:1:2:3:4:5:6:102:304"], // IPv4 tail counts as 2
    ["::ffff:192.168.0.1", "ok:::ffff:c0a8:1"],
    ["1:2:3:4:5:6:7:1.2.3.4", "err"], // 7 hextets + ipv4 = 9
    ["fe80::1%25eth0", "ok:fe80::1%25eth0"], // RFC 6874 zone id
    ["fe80::1%25", "err"], // empty zone id
    ["1::2::3", "err"], // two "::"
    ["0:0:0:0:0:0:0:0", "ok:::"], // canonicalizes to "::"
    ["0:1:0:1:0:1:0:1", "ok:0:1:0:1:0:1:0:1"], // single zero fields not compressed
    ["1:0:0:2:0:0:3:4", "ok:1::2:0:0:3:4"], // tie between equal runs: the FIRST compresses
    ["1:0:0:2:0:0:0:4", "ok:1:0:0:2::4"], // longest run wins
  ];
  const report = new TestReport("ipv6_cases", "uri domain ip: Ipv6Address.parse + canonical compressed render (RFC 4291 + RFC 6874 zone) (src/domain/ip.ts)");
  for (const [input, expected] of testData) {
    report.beginCase(newTestTitle(`ipv6 ${JSON.stringify(input)}`));
    const ip = Ipv6Address.parse(input);
    const got = ip === undefined ? "err" : `ok:${ip.toUriString()}`;
    if (got !== expected) {
      report.failCase(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

// --- tree renderers (tests/domain/{path,authority,reference}.rs) --------------

test("Path renderer cases", () => {
  const testData: { testTitle: string; path: Path; expected: string }[] = [
    { testTitle: "Path Abempty renders leading-slash segments", path: { Abempty: ["a", "b"] }, expected: "/a/b" },
    { testTitle: "Path Abempty([]) renders empty", path: { Abempty: [] }, expected: "" },
    { testTitle: "Path Absolute renders with leading slash", path: { Absolute: ["a"] }, expected: "/a" },
    { testTitle: "Path Absolute([]) renders '/'", path: { Absolute: [] }, expected: "/" },
    { testTitle: "Path Rootless renders without leading slash (mailto-style)", path: { Rootless: ["ada@example.com"] }, expected: "ada@example.com" },
    { testTitle: "Path Noscheme renders like rootless (':' allowed in later segments)", path: { Noscheme: ["a", "b:c"] }, expected: "a/b:c" },
    { testTitle: "Path Empty renders empty", path: "Empty", expected: "" },
  ];
  const report = new TestReport("path_render_cases", "uri domain path: pathToUriString renderer (src/domain/path.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = pathToUriString(testCase.path);
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("Host / Authority renderer cases", () => {
  const testData: { testTitle: string; run: () => string; expected: string }[] = [
    {
      testTitle: "Authority renders userinfo@host:port",
      run: () =>
        authorityToUriString({
          userinfo: "user",
          host: { RegName: "example.com" },
          port: "8080",
        } satisfies Authority),
      expected: "user@example.com:8080",
    },
    {
      testTitle: "Authority renders host only",
      run: () => authorityToUriString({ userinfo: null, host: { RegName: "example.com" }, port: null }),
      expected: "example.com",
    },
    {
      testTitle: "Authority renders IPv4 host and an empty port (host:)",
      run: () => authorityToUriString({ userinfo: null, host: { Ipv4: Ipv4Address.parse("192.168.0.1")! }, port: "" }),
      expected: "192.168.0.1:",
    },
    {
      testTitle: "Authority renders an IPv6 IP-literal with brackets",
      run: () => authorityToUriString({ userinfo: null, host: { IpLiteral: { Ipv6: Ipv6Address.parse("::1")! } }, port: null }),
      expected: "[::1]",
    },
    {
      testTitle: "Host renders an IPvFuture literal with brackets",
      run: () => hostToUriString({ IpLiteral: { IpvFuture: "v1.a:b" } } satisfies Host),
      expected: "[v1.a:b]",
    },
  ];
  const report = new TestReport("authority_render_cases", "uri domain authority: hostToUriString / authorityToUriString renderers (src/domain/authority.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("Uri / RelativeRef / UriReference renderer cases (section 5.3)", () => {
  const testData: { testTitle: string; run: () => string; expected: string }[] = [
    {
      testTitle: "Uri recomposes scheme://authority/path?query (section 5.3)",
      run: () =>
        uriToUriString({
          scheme: "dynrt",
          authority: { userinfo: null, host: { RegName: "md-router-kernel" }, port: null },
          path: { Abempty: ["config"] },
          query: "op=run",
          fragment: null,
        } satisfies Uri),
      expected: "dynrt://md-router-kernel/config?op=run",
    },
    {
      testTitle: "Uri renders an opaque (no-authority) URI",
      run: () => uriToUriString({ scheme: "mailto", authority: null, path: { Rootless: ["ada@example.com"] }, query: null, fragment: null }),
      expected: "mailto:ada@example.com",
    },
    {
      testTitle: "Uri with path-empty renders scheme only",
      run: () => uriToUriString({ scheme: "dynrt", authority: null, path: "Empty", query: null, fragment: null }),
      expected: "dynrt:",
    },
    {
      testTitle: "RelativeRef recomposes //authority/path?query#fragment",
      run: () =>
        relativeRefToUriString({
          authority: { userinfo: null, host: { RegName: "example.com" }, port: null },
          path: { Abempty: ["p"] },
          query: "q",
          fragment: "f",
        }),
      expected: "//example.com/p?q#f",
    },
    {
      testTitle: "UriReference Absolute delegates to Uri",
      run: () =>
        uriReferenceToUriString({
          Absolute: {
            scheme: "https",
            authority: { userinfo: null, host: { RegName: "example.com" }, port: null },
            path: { Abempty: ["docs", "page"] },
            query: "lang=en",
            fragment: "section",
          },
        } satisfies UriReference),
      expected: "https://example.com/docs/page?lang=en#section",
    },
  ];
  const report = new TestReport("uri_render_cases", "uri domain reference: uriToUriString / relativeRefToUriString / uriReferenceToUriString (src/domain/reference.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
