//! Lookup parsing (ADR 0018/0019): the `dynrt.reference-router-kernel.lookup`
//! snippet carries the router-level fields (`reference_db_type` — optional when
//! the kernel has a default db — and `op`); the provider-params snippet
//! `dynrt.reference-router-kernel.lookup.<db_type>` is passed RAW to the
//! selected provider.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_md_router_kernel::application::kernel::extract_cell;
use dyn_rt_reflect::{Reflect, as_map, box_reflect};

use crate::domain::kernel::{LOOKUP_KEY, LookupSpec, OP_RESOLVE, OP_RUN, provider_section_key};
use crate::error::ReferenceRouterError;

/// A parsed lookup request: the resolved db type, the op, and the raw
/// provider-params snippet.
#[derive(Debug, Clone)]
pub struct LookupRequest {
    /// The db type that will resolve the key (explicit or the default).
    pub db_type: String,
    /// `resolve` (default) or `run`.
    pub op: String,
    /// The raw provider-params snippet text.
    pub params_raw: String,
    /// The provider-params snippet's format token (toml/json/yaml).
    pub params_format: String,
}

/// Parses a cell's lookup sections into a [`LookupRequest`].
/// `default_db` is the kernel instance's configured default db type.
pub fn parse_lookup(
    parser: &ComrakParser,
    code: &str,
    default_db: Option<&str>,
) -> Result<LookupRequest, ReferenceRouterError> {
    let cell = extract_cell(parser, code).map_err(|err| ReferenceRouterError::Markdown {
        message: err.to_string(),
    })?;
    let lookup = cell
        .instructions
        .iter()
        .find(|d| d.key == LOOKUP_KEY)
        .ok_or_else(|| ReferenceRouterError::LookupParse {
            message: format!("no dynrt.{LOOKUP_KEY} snippet in cell"),
        })?;
    let tree = parse_snippet(&lookup.format, &lookup.value)?;
    let map = as_map(&*tree).ok_or_else(|| ReferenceRouterError::LookupParse {
        message: "lookup snippet is not a table/map".to_string(),
    })?;
    let spec = LookupSpec {
        db_type: map
            .reflect_get(&box_reflect("reference_db_type".to_string()))
            .and_then(|v| v.reflect_scalar_string()),
        op: map
            .reflect_get(&box_reflect("op".to_string()))
            .and_then(|v| v.reflect_scalar_string())
            .unwrap_or_else(|| OP_RESOLVE.to_string()),
    };
    if spec.op != OP_RESOLVE && spec.op != OP_RUN {
        return Err(ReferenceRouterError::LookupParse {
            message: format!("unknown op '{}' (expected {OP_RESOLVE}|{OP_RUN})", spec.op),
        });
    }
    let db_type = match (&spec.db_type, default_db) {
        (Some(db), _) => db.clone(),
        (None, Some(db)) => db.to_string(),
        (None, None) => return Err(ReferenceRouterError::NoDefaultDb),
    };
    let section = provider_section_key(&db_type);
    let params = cell
        .instructions
        .iter()
        .find(|d| d.key == section)
        .ok_or_else(|| ReferenceRouterError::MissingProviderSection {
            section: section.clone(),
        })?;
    Ok(LookupRequest {
        db_type,
        op: spec.op,
        params_raw: params.value.clone(),
        params_format: params.format.clone(),
    })
}

/// Parses a snippet payload as its declared format into a reflect tree
/// (normalized cross-format) via reflect's deser helpers.
pub fn parse_snippet(
    format: &str,
    payload: &str,
) -> Result<Box<dyn Reflect>, ReferenceRouterError> {
    #[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
    {
        dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(format, payload, false)
            .map_err(|err| ReferenceRouterError::LookupParse {
                message: err.to_string(),
            })
    }
    #[cfg(not(any(feature = "toml", feature = "yaml", feature = "json")))]
    {
        Err(ReferenceRouterError::LookupParse {
            message: "no snippet format feature enabled (toml/yaml/json)".to_string(),
        })
    }
}
