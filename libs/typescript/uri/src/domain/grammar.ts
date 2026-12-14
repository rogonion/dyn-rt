//! The RFC 3986 grammar as explicit char-class checks + splitters (port of
//! libs/rust/uri/src/domain/grammar.rs). The Rust named single-purpose
//! regexes (ADR 0005) become explicit char checks here — TS has no analogue
//! need for regex golf, and each validator mirrors one regex exactly:
//! a "%" always must start a valid "%HH" triple wherever pct-encoded is in
//! the charset, and the greedy scans below match the regex semantics 1:1
//! (e.g. `schemePrefixLen` consumes the maximal `[A-Za-z0-9+.-]*` run, which
//! is what the anchored regex does because ':' is not in the class).

// --- char classes (RFC 3986 section 2) ---------------------------------------

/** ALPHA. */
export function isAlpha(c: string): boolean {
  const n = c.charCodeAt(0);
  return (n >= 0x41 && n <= 0x5a) || (n >= 0x61 && n <= 0x7a);
}

/** DIGIT. */
export function isDigit(c: string): boolean {
  const n = c.charCodeAt(0);
  return n >= 0x30 && n <= 0x39;
}

/** HEXDIG. */
export function isHexDigit(c: string): boolean {
  const n = c.charCodeAt(0);
  return (n >= 0x30 && n <= 0x39) || (n >= 0x41 && n <= 0x46) || (n >= 0x61 && n <= 0x66);
}

/** ASCII alphanumeric (Rust `char::is_ascii_alphanumeric`). */
export function isAsciiAlphanumeric(c: string): boolean {
  return isAlpha(c) || isDigit(c);
}

/** ASCII hexdigit (Rust `char::is_ascii_hexdigit`). */
export function isAsciiHexDigit(c: string): boolean {
  return isHexDigit(c);
}

/** unreserved = ALPHA / DIGIT / "-" / "." / "_" / "~". */
export function isUnreserved(c: string): boolean {
  return isAlpha(c) || isDigit(c) || c === "-" || c === "." || c === "_" || c === "~";
}

/** sub-delims = "!" / "$" / "&" / "'" / "(" / ")" / "*" / "+" / "," / ";" / "=". */
export function isSubDelim(c: string): boolean {
  return c === "!" || c === "$" || c === "&" || c === "'" || c === "(" || c === ")" || c === "*" || c === "+" || c === "," || c === ";" || c === "=";
}

/**
 * Scans `value` left-to-right over single chars: every char must satisfy
 * `allowed`, except "%" which must start a valid "%HH" pct-encoded triple
 * (RFC 3986). This is the shared body of the `^(?:[chars]|%HH)*$` validators.
 */
function scanComponent(value: string, allowed: (c: string) => boolean): boolean {
  let i = 0;
  while (i < value.length) {
    const c = value[i]!;
    if (c === "%") {
      if (i + 2 >= value.length || !isHexDigit(value[i + 1]!) || !isHexDigit(value[i + 2]!)) {
        return false;
      }
      i += 3;
    } else if (allowed(c)) {
      i += 1;
    } else {
      return false;
    }
  }
  return true;
}

// --- grammar validators (pub in Rust so tests/consumers can reuse them) ------

/** scheme = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ). */
export function isValidScheme(value: string): boolean {
  if (value.length === 0 || !isAlpha(value[0]!)) {
    return false;
  }
  for (let i = 1; i < value.length; i++) {
    const c = value[i]!;
    if (!isAlpha(c) && !isDigit(c) && c !== "+" && c !== "-" && c !== ".") {
      return false;
    }
  }
  return true;
}

/**
 * The length of the scheme prefix (`scheme:`) if `input` starts with one
 * (port of the anchored `^([A-Za-z][A-Za-z0-9+.\-]*):` capture).
 */
export function schemePrefixLen(input: string): number | undefined {
  if (input.length === 0 || !isAlpha(input[0]!)) {
    return undefined;
  }
  let i = 1;
  while (i < input.length) {
    const c = input[i]!;
    if (isAlpha(c) || isDigit(c) || c === "+" || c === "-" || c === ".") {
      i += 1;
    } else {
      break;
    }
  }
  // ':' is not in the scheme char class, so the maximal run above is exactly
  // what the greedy regex consumes — no backtracking case exists.
  if (i < input.length && input[i] === ":") {
    return i + 1;
  }
  return undefined;
}

/** userinfo = *( unreserved / pct-encoded / sub-delims / ":" ). */
export function isValidUserinfo(value: string): boolean {
  return scanComponent(value, (c) => isUnreserved(c) || isSubDelim(c) || c === ":");
}

/** reg-name = *( unreserved / pct-encoded / sub-delims ). */
export function isValidRegName(value: string): boolean {
  return scanComponent(value, (c) => isUnreserved(c) || isSubDelim(c));
}

/** port = *DIGIT (may be empty). */
export function isValidPort(value: string): boolean {
  for (const c of value) {
    if (!isDigit(c)) {
      return false;
    }
  }
  return true;
}

/** One dec-octet (0-255, no leading zeros): DIGIT / %x31-39 DIGIT / "1" 2DIGIT / "2" %x30-34 DIGIT / "25" %x30-35. */
function isDecOctet(s: string): boolean {
  const n = s.length;
  if (n < 1 || n > 3) {
    return false;
  }
  for (const c of s) {
    if (!isDigit(c)) {
      return false;
    }
  }
  if (n === 1) {
    return true;
  }
  if (s[0] === "0") {
    return false; // no leading zeros
  }
  if (n === 2) {
    return true; // %x31-39 DIGIT
  }
  // n === 3
  const a = s[0]!;
  const b = s[1]!;
  const c = s[2]!;
  if (a === "1") {
    return true; // 1 2DIGIT
  }
  if (a === "2") {
    if (b >= "0" && b <= "4") {
      return true; // 2 %x30-34 DIGIT
    }
    return b === "5" && c >= "0" && c <= "5"; // 25 %x30-35
  }
  return false;
}

/** IPv4address = dec-octet "." dec-octet "." dec-octet "." dec-octet. */
export function isValidIpv4(value: string): boolean {
  const parts = value.split(".");
  if (parts.length !== 4) {
    return false;
  }
  return parts.every(isDecOctet);
}

/** One IPv6 hextet: 1*4HEXDIG. */
export function isValidHextet(value: string): boolean {
  if (value.length < 1 || value.length > 4) {
    return false;
  }
  for (const c of value) {
    if (!isHexDigit(c)) {
      return false;
    }
  }
  return true;
}

/** IPvFuture = "v" 1*HEXDIG "." 1*( unreserved / sub-delims / ":" ). */
export function isValidIpvFuture(value: string): boolean {
  if (value.length === 0 || (value[0] !== "v" && value[0] !== "V")) {
    return false;
  }
  let i = 1;
  const hexStart = i;
  while (i < value.length && isHexDigit(value[i]!)) {
    i += 1;
  }
  if (i === hexStart) {
    return false; // 1*HEXDIG requires at least one
  }
  // '.' is not a HEXDIG, so the maximal hex run above is the only place the
  // regex's `\.` can match — same no-backtracking argument as the scheme.
  if (i >= value.length || value[i] !== ".") {
    return false;
  }
  i += 1; // past '.'
  let tailChars = 0;
  while (i < value.length) {
    const c = value[i]!;
    if (c === "%") {
      if (i + 2 >= value.length || !isHexDigit(value[i + 1]!) || !isHexDigit(value[i + 2]!)) {
        return false;
      }
      i += 3;
      tailChars += 1;
    } else if (isUnreserved(c) || isSubDelim(c) || c === ":") {
      i += 1;
      tailChars += 1;
    } else {
      return false;
    }
  }
  return tailChars > 0; // 1*( ... )
}

/** ZoneID (RFC 6874), without the leading "%25": 1*( unreserved / pct-encoded ). */
export function isValidZoneId(value: string): boolean {
  return value.length > 0 && scanComponent(value, isUnreserved);
}

/** segment = *pchar, where pchar = unreserved / pct-encoded / sub-delims / ":" / "@". */
export function isValidSegment(value: string): boolean {
  return scanComponent(value, (c) => isUnreserved(c) || isSubDelim(c) || c === ":" || c === "@");
}

/** segment-nz-nc = 1*( unreserved / pct-encoded / sub-delims / "@" ) — the first segment of a relative path-noscheme (no ":" allowed). */
export function isValidSegmentNzNc(value: string): boolean {
  return value.length > 0 && scanComponent(value, (c) => isUnreserved(c) || isSubDelim(c) || c === "@");
}

/** query / fragment = *( pchar / "/" / "?" ). */
export function isValidQueryOrFragment(value: string): boolean {
  return scanComponent(value, (c) => isUnreserved(c) || isSubDelim(c) || c === ":" || c === "@" || c === "/" || c === "?");
}

/** A query-pair key (builder): 1*( unreserved / sub-delims / pct-encoded ). */
export function isValidQueryKey(value: string): boolean {
  return value.length > 0 && scanComponent(value, (c) => isUnreserved(c) || isSubDelim(c));
}

/** A fragment value: same charset as query (pchar / "/" / "?"). */
export function isValidFragmentValue(value: string): boolean {
  return isValidQueryOrFragment(value);
}

/**
 * Whether every "%" in `value` starts a valid pct-encoded triple "%" HEXDIG
 * HEXDIG. Port of counting `RE_PCT_MARK.find_iter` vs `RE_PCT_ENCODED.find_iter`:
 * the regex matches are non-overlapping and leftmost-first, so the scan below
 * (advance 3 on a match, else 1) counts exactly the same matches.
 */
export function hasOnlyValidPct(value: string): boolean {
  let marks = 0;
  for (const c of value) {
    if (c === "%") {
      marks += 1;
    }
  }
  let matches = 0;
  let i = 0;
  while (i < value.length) {
    if (value[i] === "%" && i + 2 < value.length && isHexDigit(value[i + 1]!) && isHexDigit(value[i + 2]!)) {
      matches += 1;
      i += 3;
    } else {
      i += 1;
    }
  }
  return marks === matches;
}

// --- splitter accessors (pub(crate) in Rust; used by the parser and ip.ts) --

/** Splits off the fragment at the first "#". */
export function splitFragment(input: string): [string, string | undefined] {
  const idx = input.indexOf("#");
  if (idx < 0) {
    return [input, undefined];
  }
  return [input.slice(0, idx), input.slice(idx + 1)];
}

/** Splits off the query at the first "?". */
export function splitQuery(input: string): [string, string | undefined] {
  const idx = input.indexOf("?");
  if (idx < 0) {
    return [input, undefined];
  }
  return [input.slice(0, idx), input.slice(idx + 1)];
}

/** Whether `input` starts with the "//" authority prefix. */
export function startsWithAuthority(input: string): boolean {
  return input.startsWith("//");
}

/** Splits authority from path at the first "/" (the "/" stays on the path). */
export function splitAuthorityFromPath(input: string): [string, string] {
  const idx = input.indexOf("/");
  if (idx < 0) {
    return [input, ""];
  }
  return [input.slice(0, idx), input.slice(idx)];
}

/** Splits userinfo from host at the first "@". */
export function splitUserinfo(input: string): [string | undefined, string] {
  const idx = input.indexOf("@");
  if (idx < 0) {
    return [undefined, input];
  }
  return [input.slice(0, idx), input.slice(idx + 1)];
}

/** Splits host from port at the first ":" (non-literal hosts cannot contain ":"). */
export function splitPort(input: string): [string, string | undefined] {
  const idx = input.indexOf(":");
  if (idx < 0) {
    return [input, undefined];
  }
  return [input.slice(0, idx), input.slice(idx + 1)];
}

/** Splits a path into segments on "/". */
export function splitPathSegments(path: string): string[] {
  return path.split("/");
}

/** Splits at the first "::" (the IPv6 compression marker). */
export function splitIpv6Compression(input: string): [string, string | undefined] {
  const idx = input.indexOf("::");
  if (idx < 0) {
    return [input, undefined];
  }
  return [input.slice(0, idx), input.slice(idx + 2)];
}

/** Splits at the first "%25" (the RFC 6874 zone-id separator). */
export function splitZone(input: string): [string, string | undefined] {
  const idx = input.indexOf("%25");
  if (idx < 0) {
    return [input, undefined];
  }
  return [input.slice(0, idx), input.slice(idx + 3)];
}

/** Splits IPv6 groups on ":". */
export function splitGroups(side: string): string[] {
  return side.split(":");
}
