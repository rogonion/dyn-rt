//! The top of the tree: URI-reference = URI / relative-ref (RFC 3986
//! section 4.1), rendered per section 5.3 (component recomposition).

use super::authority::Authority;
use super::path::Path;

/// A URI reference (RFC 3986 section 4.1): an absolute URI or a relative reference.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UriReference {
    /// scheme ":" hier-part [ "?" query ] [ "#" fragment ].
    Absolute(Uri),
    /// relative-part [ "?" query ] [ "#" fragment ].
    Relative(RelativeRef),
}

/// An absolute URI.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Uri {
    pub scheme: String,
    pub authority: Option<Authority>,
    pub path: Path,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

/// A relative reference (section 4.1): relative-part [ "?" query ] [ "#" fragment ].
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RelativeRef {
    pub authority: Option<Authority>,
    pub path: Path,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

impl Uri {
    /// Renders the absolute URI (section 5.3 recomposition).
    pub fn to_uri_string(&self) -> String {
        let mut out = format!("{}:", self.scheme);
        if let Some(authority) = &self.authority {
            out.push_str("//");
            out.push_str(&authority.to_uri_string());
        }
        out.push_str(&self.path.to_uri_string());
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }
}

impl RelativeRef {
    /// Renders the relative reference (section 5.3 recomposition).
    pub fn to_uri_string(&self) -> String {
        let mut out = String::new();
        if let Some(authority) = &self.authority {
            out.push_str("//");
            out.push_str(&authority.to_uri_string());
        }
        out.push_str(&self.path.to_uri_string());
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }
}

impl UriReference {
    /// Renders the URI reference back to its canonical string form.
    pub fn to_uri_string(&self) -> String {
        match self {
            UriReference::Absolute(uri) => uri.to_uri_string(),
            UriReference::Relative(reference) => reference.to_uri_string(),
        }
    }
}
