// The directive model (ADR 0018/0019, rewritten), port of
// libs/rust/runtime/md-directive/src/domain.rs: a **directive** is a fenced
// code block in a code cell's markdown whose info string is
//
// ```text
// ```<format> <absolute-URI>        (spaced form)
// ```<format>?<absolute-URI>        (url-like form)
// ```
//
// - `<absolute-URI>` is the directive's REQUEST LINE, parsed by @dyn-rt/uri
//   (RFC 3986): scheme + authority + path address the target, `?query` carries
//   params. Any scheme works (`dynrt://…`, `https://…`, `mailto:…`) — this
//   module declares no scheme of its own. Only ABSOLUTE URIs tag a fence;
//   relative refs and scheme-less tokens are not tags.
// - `<format>` is the code-block type token — the body's content type — and is
//   REQUIRED: a fence without it is plain code, not a directive. It doubles as
//   a query dimension (`DirectiveQuery.format`).
// - The fenced literal is the optional BODY: present → payload directive,
//   empty → pure-URI directive (`body: undefined`).
//
// TS adaptation: the Rust struct becomes an interface with methods, built by
// the `directive()` factory (TS has no struct literals with impls); Rust
// `Option<String>` for the body is `string | undefined` at the boundary.
// `bodyReflect` lives on the same interface (in Rust it is an `impl Directive`
// block in application.rs; TS interfaces are declared in one place).

import type { Path, Uri } from "@dyn-rt/uri";
import { adapters as reflectAdapters } from "@dyn-rt/reflect";
import { authorityToUriString, hostToUriString, parse, queryPairs, uriToUriString } from "@dyn-rt/uri";
import { MdDirectiveError } from "./error.ts";

/** One directive: an absolute-URI tag plus a format and an optional body. */
export interface Directive {
  /** The request line (always an absolute URI). */
  uri: Uri;
  /** The code-block type token (the body's content type) — required. */
  format: string;
  /** The fenced literal (the body), trimmed; `undefined` = pure-URI directive. */
  body: string | undefined;

  /** Whether this directive carries a body (vs a pure-URI directive). */
  hasBody(): boolean;

  /**
   * Whether this directive addresses the same target as the absolute `uri`
   * string: scheme + authority + path equal (query and body are data, not
   * identity). `false` for invalid or relative `uri`.
   */
  is(uri: string): boolean;

  /**
   * Renders the directive as a fenced block, spaced form:
   * ```` ```toml dynrt://a/b?x=1\n<body>\n``` ````; a pure-URI directive
   * renders with no body line: ```` ```text mailto:a@b\n``` ````.
   */
  toFence(): string;

  /** Url-like form: ```` ```toml?dynrt://a/b\n<body>\n``` ````. */
  toFenceUrl(): string;

  /**
   * The body as a reflect tree, parsed as the declared `format` via reflect's
   * deser helpers (toml/yaml/json). `undefined` for a pure-URI directive (no
   * body). Throws `MdDirectiveError` PayloadParse when the body does not parse
   * as its declared format.
   */
  bodyReflect(): unknown;
}

/** Builds a directive from its parts (the Rust struct literal). */
export function directive(uri: Uri, format: string, body: string | undefined): Directive {
  return {
    uri,
    format,
    body,
    hasBody: () => body !== undefined,
    is: (uriStr: string) => {
      let other: Uri | undefined;
      try {
        const reference = parse(uriStr);
        if ("Absolute" in reference) {
          other = reference.Absolute;
        }
      } catch {
        return false; // invalid URI string
      }
      return other !== undefined && sameTarget(uri, other);
    },
    toFence: () => {
      const uriStr = uriToUriString(uri);
      if (body === undefined) {
        return `\`\`\`${format} ${uriStr}\n\`\`\`\n`;
      }
      return `\`\`\`${format} ${uriStr}\n${body.trimEnd()}\n\`\`\`\n`;
    },
    toFenceUrl: () => {
      const uriStr = uriToUriString(uri);
      if (body === undefined) {
        return `\`\`\`${format}?${uriStr}\n\`\`\`\n`;
      }
      return `\`\`\`${format}?${uriStr}\n${body.trimEnd()}\n\`\`\`\n`;
    },
    bodyReflect: () => {
      if (body === undefined) {
        return undefined;
      }
      if (format !== "json" && format !== "yaml" && format !== "toml") {
        throw MdDirectiveError.payloadParse(format, "unknown format (expected toml|json|yaml)");
      }
      try {
        return reflectAdapters.extensions.fromStrByFormat(body, format, false);
      } catch (err) {
        throw MdDirectiveError.payloadParse(format, err instanceof Error ? err.message : String(err));
      }
    },
  };
}

/** scheme + authority + path equality (query/fragment/body are data). */
export function sameTarget(a: Uri, b: Uri): boolean {
  return a.scheme === b.scheme && JSON.stringify(a.authority) === JSON.stringify(b.authority) && JSON.stringify(a.path) === JSON.stringify(b.path);
}

/** The parsed info string: the required format token plus the absolute URI. */
export interface CodeInfo {
  format: string;
  uri: Uri;
}

/**
 * Parses a fenced block's info string into `{ format, uri }`. The format
 * token is REQUIRED. The URI is the first token — in the first token's
 * `?`-query (url-like form) or a later whitespace-separated token (spaced
 * form) — that parses as an ABSOLUTE URI via @dyn-rt/uri. Returns `undefined`
 * when no absolute-URI tag is present.
 */
export function parseCodeInfo(info: string): CodeInfo | undefined {
  const trimmed = info.trim();
  const first = trimmed.split(/\s+/)[0] ?? "";
  const qIndex = first.indexOf("?");
  const format = qIndex >= 0 ? first.slice(0, qIndex) : first;
  const inline = qIndex >= 0 ? first.slice(qIndex + 1) : "";
  if (format === "") {
    return undefined;
  }
  const inlineUri = parseAbsolute(inline);
  if (inlineUri !== undefined) {
    return { format, uri: inlineUri };
  }
  for (const token of trimmed.slice(first.length).split(/\s+/)) {
    if (token === "") {
      continue;
    }
    const uri = parseAbsolute(token);
    if (uri !== undefined) {
      return { format, uri };
    }
  }
  return undefined;
}

/** Parses `token` as an absolute URI (a relative reference is not a tag). */
function parseAbsolute(token: string): Uri | undefined {
  try {
    const reference = parse(token);
    if ("Absolute" in reference) {
      return reference.Absolute;
    }
  } catch {
    // not a valid URI reference
  }
  return undefined;
}

/** The path's segments in any of its grammar forms (`undefined` for Empty). */
function pathSegments(path: Path): string[] | undefined {
  if (path === "Empty") {
    return undefined;
  }
  if ("Abempty" in path) {
    return path.Abempty;
  }
  if ("Absolute" in path) {
    return path.Absolute;
  }
  if ("Rootless" in path) {
    return path.Rootless;
  }
  return path.Noscheme;
}

/**
 * A composable query over a cell's directives. Two kinds of dimensions:
 * URI dimensions (`scheme`/`authority`/`authorityPrefix`/`path`/`param`)
 * mapped onto the URI tree, and fence-level dimensions (`format` = code-block
 * type, `hasBody`). Every set condition is ANDed in `matches`. Chainable:
 * `new DirectiveQuery().scheme("dynrt").path("config")`.
 */
export class DirectiveQuery {
  private schemeValue: string | undefined;
  private authorityValue: string | undefined;
  private authorityPrefixValue: string | undefined;
  private pathValue: string | undefined;
  private formatValue: string | undefined;
  private hasBodyValue: boolean | undefined;
  private params: [string, string | undefined][] = [];

  /** Exact scheme match (`dynrt`). */
  scheme(scheme: string): this {
    this.schemeValue = scheme;
    return this;
  }

  /** Exact authority match (`user@host:8080` — the full rendered authority). */
  authority(authority: string): this {
    this.authorityValue = authority;
    return this;
  }

  /** Dot-label prefix on the authority's host (`md-router-kernel` matches `md-router-kernel.config`). */
  authorityPrefix(prefix: string): this {
    this.authorityPrefixValue = prefix;
    return this;
  }

  /** Exact single-segment path match (`config` for path ["config"]). */
  path(path: string): this {
    this.pathValue = path;
    return this;
  }

  /** Code-block type / content-type filter (`format("toml")`). */
  format(format: string): this {
    this.formatValue = format;
    return this;
  }

  /** Body presence: `hasBody(true)` = payload directives only, `hasBody(false)` = pure-URI directives only. */
  hasBody(hasBody: boolean): this {
    this.hasBodyValue = hasBody;
    return this;
  }

  /**
   * URI query param: `param("op", "run")` matches `?op=run` (percent-decoded);
   * `param("op")` matches param presence.
   */
  param(key: string, value?: string): this {
    this.params.push([key, value]);
    return this;
  }

  /** Whether `directive` satisfies every condition set on this query. */
  matches(directive: Directive): boolean {
    const uri = directive.uri;
    if (this.schemeValue !== undefined && uri.scheme !== this.schemeValue) {
      return false;
    }
    if (this.authorityValue !== undefined) {
      const rendered = uri.authority !== null ? authorityToUriString(uri.authority) : "";
      if (rendered !== this.authorityValue) {
        return false;
      }
    }
    if (this.authorityPrefixValue !== undefined) {
      const prefix = this.authorityPrefixValue;
      const host = uri.authority !== null ? hostToUriString(uri.authority.host) : "";
      const matches = host === prefix || (host.startsWith(prefix) && host.charAt(prefix.length) === ".");
      if (!matches) {
        return false;
      }
    }
    if (this.pathValue !== undefined) {
      const segments = pathSegments(uri.path);
      const single = segments !== undefined && segments.length === 1 && segments[0] === this.pathValue;
      if (!single) {
        return false;
      }
    }
    if (this.formatValue !== undefined && directive.format !== this.formatValue) {
      return false;
    }
    if (this.hasBodyValue !== undefined && directive.hasBody() !== this.hasBodyValue) {
      return false;
    }
    if (this.params.length > 0) {
      const pairs = queryPairs(uri) ?? [];
      for (const [key, value] of this.params) {
        const found = pairs.find(([pairKey]) => pairKey === key)?.[1];
        if (value !== undefined) {
          if (found !== value) {
            return false;
          }
        } else if (found === undefined) {
          return false;
        }
      }
    }
    return true;
  }
}
