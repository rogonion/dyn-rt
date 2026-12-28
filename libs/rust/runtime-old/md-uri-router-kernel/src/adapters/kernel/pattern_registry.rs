//! The default [`UriKernelRegistry`] implementation (ADR 0018): a registration-
//! ordered list of entries, each with parsed uri patterns (via
//! `dyn-rt-uri-matcher`) and/or format tokens, mapped to a kernel spec name.
//! Matching: within a dimension XOR (any pattern matches / format membership),
//! across dimensions AND (when both declared, both must match the same
//! directive); first matching entry wins. Interior mutability so registration
//! works through the shared `Arc<dyn UriKernelRegistry>` the router exposes.

use std::sync::Mutex;

use dyn_rt_uri::domain::Uri;
use dyn_rt_uri_matcher::application::{matches, parse_pattern};
use dyn_rt_uri_matcher::domain::UriPattern;

use crate::domain::kernel::UriKernelRegistry;
use crate::error::MdUriRouterKernelError;

/// One registry entry.
#[derive(Debug, Clone)]
struct Entry {
    patterns: Vec<UriPattern>,
    formats: Vec<String>,
    kernel: String,
}

impl Entry {
    /// Whether this entry matches the directive (`uri`, `format`): every
    /// declared dimension must match — XOR within, AND across.
    fn matches(&self, uri: &Uri, format: &str) -> bool {
        let uri_hit = self.patterns.is_empty() || self.patterns.iter().any(|p| matches(p, uri));
        let format_hit = self.formats.is_empty() || self.formats.iter().any(|f| f == format);
        uri_hit && format_hit
    }
}

/// The default [`UriKernelRegistry`]: uri-matcher patterns + format tokens.
#[derive(Debug, Default)]
pub struct PatternUriKernelRegistry {
    entries: Mutex<Vec<Entry>>,
}

impl PatternUriKernelRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        PatternUriKernelRegistry {
            entries: Mutex::new(Vec::new()),
        }
    }
}

impl UriKernelRegistry for PatternUriKernelRegistry {
    fn register(
        &self,
        uri_patterns: &[&str],
        formats: &[&str],
        kernel: &str,
    ) -> Result<(), MdUriRouterKernelError> {
        if uri_patterns.is_empty() && formats.is_empty() {
            return Err(MdUriRouterKernelError::InvalidRegistration {
                message: format!(
                    "registering kernel {kernel:?} needs at least one uri pattern or format"
                ),
            });
        }
        let mut patterns = Vec::new();
        for raw in uri_patterns {
            let pattern =
                parse_pattern(raw).map_err(|err| MdUriRouterKernelError::InvalidPattern {
                    value: raw.to_string(),
                    message: err.to_string(),
                })?;
            patterns.push(pattern);
        }
        let entry = Entry {
            patterns,
            formats: formats.iter().map(|f| f.to_string()).collect(),
            kernel: kernel.to_string(),
        };
        self.entries
            .lock()
            .map_err(|_| MdUriRouterKernelError::Adapter("registry lock poisoned".into()))?
            .push(entry);
        Ok(())
    }

    fn find(&self, uri: &Uri, format: &str) -> Option<String> {
        let entries = self.entries.lock().map_err(|_| ()).ok()?;
        entries
            .iter()
            .find(|entry| entry.matches(uri, format))
            .map(|entry| entry.kernel.clone())
    }

    fn len(&self) -> usize {
        self.entries.lock().map(|e| e.len()).unwrap_or(0)
    }
}
