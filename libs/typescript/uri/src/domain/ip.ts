//! The IP side of `host`: IP-literal = "[" ( IPv6address / IPvFuture ) "]",
//! and IPv4address (port of libs/rust/uri/src/domain/ip.rs). IPv6 follows
//! RFC 4291 section 2.2 (hextets, one "::" compression, optional trailing
//! IPv4) plus the RFC 6874 "%25zone" suffix.
//!
//! TS adaptation: the Rust structs become classes with `parse()` /
//! `toUriString()`, but their public fields keep the Rust serde field names
//! (`octets`; `groups` + `zone`) so `JSON.stringify` of a tree emits exactly
//! the tagged JSON shapes in libs/testdata/uri/cases.json, e.g.
//! `{"Ipv4": {"octets": [192, 168, 0, 1]}}` and
//! `{"IpLiteral": {"Ipv6": {"groups": [...], "zone": null}}}`.

import { isValidHextet, isValidIpv4, isValidIpvFuture, isValidZoneId, splitGroups, splitIpv6Compression, splitZone } from "./grammar.ts";

/** IP-literal = "[" ( IPv6address / IPvFuture ) "]" (serde: externally tagged). */
export type IpLiteral = { Ipv6: Ipv6Address } | { IpvFuture: string };

/** IPv4address: four dec-octets. Serializes as `{"octets": [a, b, c, d]}`. */
export class Ipv4Address {
  octets: number[];

  constructor(octets: number[]) {
    this.octets = octets;
  }

  /**
   * Parses a dotted-quad IPv4address into octets; `undefined` when an octet
   * is out of range or the shape is wrong (Rust `Option<Self>` -> `| undefined`).
   */
  static parse(value: string): Ipv4Address | undefined {
    if (!isValidIpv4(value)) {
      return undefined;
    }
    const parts = value.split(".");
    // isValidIpv4 guarantees 4 dec-octets, so parseInt cannot fail.
    return new Ipv4Address([Number(parts[0]), Number(parts[1]), Number(parts[2]), Number(parts[3])]);
  }

  /** Renders the dotted-quad form. */
  toUriString(): string {
    return `${this.octets[0]}.${this.octets[1]}.${this.octets[2]}.${this.octets[3]}`;
  }
}

/**
 * IPv6address (RFC 4291 section 2.2) with the `::` compression resolved into
 * 8 hextets, plus the optional RFC 6874 zone id (without the "%25" prefix,
 * serialized as `null` when absent — Rust `Option<String>` serializes as null).
 */
export class Ipv6Address {
  /** Always exactly 8 hextets. */
  groups: number[];
  zone: string | null;

  constructor(groups: number[], zone: string | null) {
    this.groups = groups;
    this.zone = zone;
  }

  /**
   * Parses an IPv6address (RFC 4291 section 2.2, with the RFC 6874 "%25zone"
   * suffix): hextets, at most one "::" compression, optional trailing IPv4
   * (counts as two hextets). Returns `undefined` when malformed.
   */
  static parse(value: string): Ipv6Address | undefined {
    // zone id first: the address itself cannot contain '%'
    const [addr, zone] = splitZone(value);
    if (addr.includes("%")) {
      return undefined;
    }
    if (zone !== undefined && !isValidZoneId(zone)) {
      return undefined;
    }
    const [left, right] = splitIpv6Compression(addr);
    if (right !== undefined && right.includes("::")) {
      return undefined;
    }
    // parse one side into hextets; a trailing IPv4 group counts as two
    const parseSide = (side: string): number[] | undefined => {
      if (side === "") {
        return [];
      }
      const groups = splitGroups(side);
      const out: number[] = [];
      for (let i = 0; i < groups.length; i++) {
        const group = groups[i]!;
        const isLast = i === groups.length - 1;
        if (isLast && isValidIpv4(group)) {
          const ipv4 = Ipv4Address.parse(group)!; // dec-octets checked
          const o = ipv4.octets;
          out.push((o[0]! << 8) | o[1]!, (o[2]! << 8) | o[3]!);
        } else if (isValidHextet(group)) {
          out.push(Number.parseInt(group, 16)); // hextet checked
        } else {
          return undefined;
        }
      }
      return out;
    };
    const leftGroups = parseSide(left);
    if (leftGroups === undefined) {
      return undefined;
    }
    const rightGroups = right === undefined ? [] : parseSide(right);
    if (rightGroups === undefined) {
      return undefined;
    }
    const groups: number[] = [0, 0, 0, 0, 0, 0, 0, 0];
    if (right !== undefined) {
      // with "::": explicit groups must total at most 7 ("::" stands for
      // one or more zero groups)
      const total = leftGroups.length + rightGroups.length;
      if (total > 7) {
        return undefined;
      }
      const zeros = 8 - total;
      for (let i = 0; i < leftGroups.length; i++) {
        groups[i] = leftGroups[i]!;
      }
      for (let i = 0; i < rightGroups.length; i++) {
        groups[leftGroups.length + zeros + i] = rightGroups[i]!;
      }
    } else {
      // without "::": exactly 8 hextets (an IPv4 tail counts as two)
      if (leftGroups.length !== 8) {
        return undefined;
      }
      for (let i = 0; i < 8; i++) {
        groups[i] = leftGroups[i]!;
      }
    }
    return new Ipv6Address(groups, zone ?? null);
  }

  /**
   * Renders the canonical compressed form (RFC 4291 section 2.2: "::" for
   * the longest zero run, at least two groups, first on ties), lowercase
   * hex, plus the "%25zone" suffix when present.
   */
  toUriString(): string {
    let out = "";
    // longest run of zero groups (length >= 2), first on ties
    let bestStart = 0;
    let bestLen = 0;
    let i = 0;
    while (i < 8) {
      if (this.groups[i] === 0) {
        const start = i;
        while (i < 8 && this.groups[i] === 0) {
          i += 1;
        }
        const len = i - start;
        if (len > bestLen) {
          bestStart = start;
          bestLen = len;
        }
      } else {
        i += 1;
      }
    }
    const compress = bestLen >= 2;
    i = 0;
    while (i < 8) {
      if (compress && i === bestStart) {
        out += "::";
        i += bestLen;
        continue;
      }
      if (i > 0 && !out.endsWith("::")) {
        out += ":";
      }
      out += (this.groups[i] ?? 0).toString(16); // Rust `{:x}`
      i += 1;
    }
    if (this.zone !== null) {
      out += "%25";
      out += this.zone;
    }
    return out;
  }
}

/** Whether `input` is a valid bracketed IP-literal content (IPv6 or IPvFuture). */
export function isValidIpLiteral(input: string): boolean {
  return Ipv6Address.parse(input) !== undefined || isValidIpvFuture(input);
}
