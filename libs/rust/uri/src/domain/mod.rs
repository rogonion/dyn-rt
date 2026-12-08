//! The RFC 3986 (STD 66) URI tree and grammar (ADR 0005: named single-purpose
//! regexes, applied in an explicit ordered sequence by the parser in
//! `application`). The tree is the module's domain model; `to_uri_string()`
//! methods render it back per RFC 3986 section 5.3 (component recomposition).
//!
//! ```text
//! URI-reference = URI / relative-ref
//! URI           = scheme ":" hier-part [ "?" query ] [ "#" fragment ]
//! hier-part     = "//" authority path-abempty / path-absolute / path-rootless / path-empty
//! authority     = [ userinfo "@" ] host [ ":" port ]
//! host          = IP-literal / IPv4address / reg-name
//! ```
//!
//! Split by concern: `grammar` (regexes + validators + splitters), `ip`
//! (IP-literal / IPv4 / IPv6), `authority`, `path`, `reference` (Uri /
//! RelativeRef / UriReference).

pub mod authority;
pub mod builder;
pub mod grammar;
pub mod ip;
pub mod path;
pub mod reference;

pub use authority::*;
pub use builder::*;
pub use ip::*;
pub use path::*;
pub use reference::*;

pub use grammar::{
    has_only_valid_pct, is_valid_fragment_value, is_valid_hextet, is_valid_ipv_future,
    is_valid_ipv4, is_valid_port, is_valid_query_key, is_valid_query_or_fragment,
    is_valid_reg_name, is_valid_scheme, is_valid_segment, is_valid_segment_nz_nc,
    is_valid_userinfo, is_valid_zone_id, scheme_prefix_len,
};

pub(crate) use grammar::{
    split_authority_from_path, split_fragment, split_path_segments, split_port, split_query,
    split_userinfo, starts_with_authority,
};
