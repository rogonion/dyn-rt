//! Cell-directive extraction for the md router kernel (ADR 0018): the generic
//! machinery (tag grammar, comrak `PostProcessor` extraction, `DirectiveManager`)
//! lives in `dyn-rt-md-directive-old`; here we only fold the extracted directives
//! into md-router-kernel's own [`CellDirectives`]: the FIRST
//! `dynrt.md-router-kernel.config` snippet becomes the kernel request
//! (first-come-first-serve; later same-tag snippets are ignored), everything
//! else is an instruction directive passed through raw.

use dyn_rt_comrak_markdown::domain::MarkdownParser;
use dyn_rt_jupyter_server::domain::server::KernelSpec;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, as_sequence, box_reflect};

use crate::domain::kernel::{CellDirectives, DirectiveKernelRequest, KERNEL_CONFIG_KEY};
use crate::error::MdRouterKernelError;

/// Parses `code` (a code cell's markdown) and folds the extracted directives into
/// a [`CellDirectives`]: the first `dynrt.md-router-kernel.config` snippet is the
/// kernel request (format/raw provenance kept); every other directive is an
/// instruction, in document order.
pub fn extract_cell(
    parser: &dyn MarkdownParser,
    code: &str,
) -> Result<CellDirectives, MdRouterKernelError> {
    dyn_rt_md_directive_old::application::with_parsed_directives(
        parser,
        code,
        |_root, directives| {
            let mut cell = CellDirectives::default();
            for directive in directives {
                if directive.key.domain == KERNEL_CONFIG_KEY {
                    // first-come-first-serve: only the FIRST kernel-config snippet is
                    // processed; later ones with the same tag are ignored
                    if cell.kernel_request.is_none() {
                        cell.kernel_request = Some(DirectiveKernelRequest {
                            name: None,
                            tags: Vec::new(),
                            capabilities: Vec::new(),
                            format: directive.format.clone(),
                            raw: directive.value.clone(),
                        });
                    }
                    continue;
                }
                cell.instructions.push(directive.clone());
            }
            cell
        },
    )
    .map_err(MdRouterKernelError::from)
}

/// Parses a kernel-config snippet as its declared format into a reflect-able
/// tree (normalized cross-format tree, `native=false`). Uses the reflect
/// module's deser helpers (features `toml` / `yaml` / `json` of this crate
/// map to reflect's `serde-toml` / `serde-yaml` / `serde-json`).
pub fn parse_kernel_config(
    format: &str,
    raw: &str,
) -> Result<Box<dyn Reflect>, MdRouterKernelError> {
    #[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
    {
        dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(format, raw, false).map_err(
            |err| MdRouterKernelError::ConfigParse {
                format: format.to_string(),
                message: err.to_string(),
            },
        )
    }
    #[cfg(not(any(feature = "toml", feature = "yaml", feature = "json")))]
    {
        Err(MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: "no config format feature enabled (toml/yaml/json)".to_string(),
        })
    }
}

/// Reads a parsed kernel-config tree into a [`DirectiveKernelRequest`]: `name` (string),
/// `tags` and `capabilities` (string arrays), plus the format/raw provenance.
pub fn kernel_request_of(
    config: &dyn Reflect,
    format: &str,
    raw: &str,
) -> Result<DirectiveKernelRequest, MdRouterKernelError> {
    let mut request = DirectiveKernelRequest {
        name: None,
        tags: Vec::new(),
        capabilities: Vec::new(),
        format: format.to_string(),
        raw: raw.to_string(),
    };
    let map = as_map(config).ok_or_else(|| MdRouterKernelError::ConfigParse {
        format: format.to_string(),
        message: "kernel config is not a map/table".to_string(),
    })?;
    if let Some(name) = map.reflect_get(&box_reflect("name".to_string())) {
        request.name = name.reflect_scalar_string();
    }
    for key in ["tags", "capabilities"] {
        if let Some(value) = map.reflect_get(&box_reflect(key.to_string())) {
            let seq = as_sequence(value).ok_or_else(|| MdRouterKernelError::ConfigParse {
                format: format.to_string(),
                message: format!("kernel config '{key}' is not an array"),
            })?;
            let entries: Vec<String> = seq
                .reflect_iter()
                .filter_map(|item| item.reflect_scalar_string())
                .collect();
            if key == "tags" {
                request.tags = entries;
            } else {
                request.capabilities = entries;
            }
        }
    }
    Ok(request)
}

/// Folds a cell's directives into the `EntityMap` handlers receive: the parsed
/// kernel config tree under `kernel` (when the cell declares a kernel
/// request), plus each instruction directive's raw payload under its full
/// canonical key (last occurrence wins).
pub fn directives_map(cell: &CellDirectives, kernel_config: Option<Box<dyn Reflect>>) -> EntityMap {
    let mut map = EntityMap::new();
    if let Some(config) = kernel_config {
        map.insert("kernel", config);
    }
    for directive in &cell.instructions {
        map.insert(
            &directive.key.to_tag_string(),
            box_reflect(directive.value.clone()),
        );
    }
    map
}

/// Reads a string array from a kernelspec metadata map (`tags` /
/// `capabilities`), empty when absent or not an array.
fn spec_meta_strings(metadata: &EntityMap, key: &str) -> Vec<String> {
    metadata
        .get(key)
        .and_then(as_sequence)
        .map(|seq| {
            seq.reflect_iter()
                .filter_map(|item| item.reflect_scalar_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Resolves a kernel request against the server's kernelspecs: exact `name`
/// match first, then the request's tags in declared order matched against each
/// spec's `metadata.tags`, then likewise for capabilities against
/// `metadata.capabilities`. Returns the selected spec's name.
pub fn select_spec(specs: &[KernelSpec], request: &DirectiveKernelRequest) -> Option<String> {
    if let Some(name) = &request.name {
        if let Some(spec) = specs.iter().find(|s| s.name == *name) {
            return Some(spec.name.clone());
        }
    }
    for tag in &request.tags {
        if let Some(spec) = specs.iter().find(|s| {
            spec_meta_strings(&s.metadata, "tags")
                .iter()
                .any(|t| t == tag)
        }) {
            return Some(spec.name.clone());
        }
    }
    for capability in &request.capabilities {
        if let Some(spec) = specs.iter().find(|s| {
            spec_meta_strings(&s.metadata, "capabilities")
                .iter()
                .any(|c| c == capability)
        }) {
            return Some(spec.name.clone());
        }
    }
    None
}
