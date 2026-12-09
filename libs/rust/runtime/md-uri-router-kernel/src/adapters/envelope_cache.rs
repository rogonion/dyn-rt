//! Envelope-metadata cache of a cell's parsed directives (feature `serde-json`;
//! serde_json is imported ONLY here — ADR 0002/0003). The router writes the
//! cache under [`DIRECTIVES_CACHE_KEY`] when forwarding; downstream kernels read
//! it with [`cached_directives`] and skip re-parsing the markdown. The value is
//! a JSON string, so it is uniform across in-process (EntityMap) and wire (JSON
//! envelope metadata) transports.

use dyn_rt_md_directive::application::Directives;
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_reflect::{EntityMap, box_reflect};
use dyn_rt_uri::domain::UriReference;
use serde::{Deserialize, Serialize};

use crate::domain::kernel::DIRECTIVES_CACHE_KEY;
use crate::error::MdUriRouterKernelError;

/// The JSON wire shape of one cached directive.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedDirective {
    uri: String,
    format: String,
    body: Option<String>,
}

/// Serializes `set` as JSON and stores it under [`DIRECTIVES_CACHE_KEY`].
pub fn cache_directives(
    metadata: &mut EntityMap,
    set: &Directives,
) -> Result<(), MdUriRouterKernelError> {
    let cached: Vec<CachedDirective> = set
        .iter()
        .map(|d| CachedDirective {
            uri: d.uri.to_uri_string(),
            format: d.format.clone(),
            body: d.body.clone(),
        })
        .collect();
    let json = serde_json::to_string(&cached)
        .map_err(|err| MdUriRouterKernelError::Adapter(Box::new(err)))?;
    metadata.insert(DIRECTIVES_CACHE_KEY, box_reflect(json));
    Ok(())
}

/// Reads the cached directives from envelope metadata, if present and valid.
/// `None` when absent/malformed — callers then parse the code themselves.
pub fn cached_directives(metadata: &EntityMap) -> Option<Directives> {
    let raw = metadata.get_str(DIRECTIVES_CACHE_KEY)?;
    let cached: Vec<CachedDirective> = serde_json::from_str(raw).ok()?;
    let mut directives = Vec::new();
    for entry in cached {
        if let Ok(UriReference::Absolute(uri)) = dyn_rt_uri::application::parse(&entry.uri) {
            directives.push(Directive {
                uri,
                format: entry.format,
                body: entry.body,
            });
        }
    }
    Some(Directives::from_directives(directives))
}
