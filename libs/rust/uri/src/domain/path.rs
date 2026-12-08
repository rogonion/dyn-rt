//! The path, in one of its grammar forms (RFC 3986 section 3.3, and
//! path-noscheme for relative references, section 4.1). Segments keep their
//! raw text (pct-encoded intact).

/// The path, in one of its grammar forms.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Path {
    /// path-abempty = *( "/" segment ) — only after an authority; may be empty.
    Abempty(Vec<String>),
    /// path-absolute = "/" [ segment-nz *( "/" segment ) ].
    Absolute(Vec<String>),
    /// path-rootless = segment-nz *( "/" segment ) — the `mailto:`-style case.
    Rootless(Vec<String>),
    /// path-noscheme = segment-nz-nc *( "/" segment ) — relative refs only.
    Noscheme(Vec<String>),
    /// path-empty.
    Empty,
}

impl Path {
    /// Renders the path per its form (section 3.3 / 5.3).
    pub fn to_uri_string(&self) -> String {
        match self {
            Path::Abempty(segments) => segments
                .iter()
                .map(|segment| format!("/{segment}"))
                .collect(),
            Path::Absolute(segments) | Path::Rootless(segments) | Path::Noscheme(segments) => {
                let mut out = segments.join("/");
                if matches!(self, Path::Absolute(_)) && !out.starts_with('/') {
                    out.insert(0, '/');
                }
                out
            }
            Path::Empty => String::new(),
        }
    }
}
