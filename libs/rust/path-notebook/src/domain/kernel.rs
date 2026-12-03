//! The KERNEL seam of path-notebook (mirrors jupyter-notebook-runtime's
//! `domain::kernel`): how a reference maps to the kernel-bound frame —
//! [`reference_request`] builds the `execute_request` for a reference:
//! `fn` refs → `metadata.dynrt {fn, args}` (args merged: the reference's own
//! `args` first, call-time args override), `cell` refs → `content.cell_id`
//! (the server locates the cell in the stored notebook). The client-face
//! executor (`adapters::client::channel`) sends this frame; the kernel backend
//! answers it.

use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{EntityMap, box_reflect};

use super::reference::{
    PathNotebookError, REF_ARGS, REF_CELL, REF_FN, REFERENCE_SCHEME, SCHEME_CELL, SCHEME_FN,
};

/// Build the `execute_request` frame for a reference (with optional call-time
/// args merged into the `fn` scheme's `metadata.dynrt.args`).
pub fn reference_request(
    reference: &EntityMap,
    args: Option<&EntityMap>,
    session_id: &str,
) -> Result<JupyterMessage, PathNotebookError> {
    let scheme = reference.get_str(REFERENCE_SCHEME).unwrap_or("");
    let mut content = EntityMap::new();
    let mut dynrt = EntityMap::new();
    match scheme {
        SCHEME_FN => {
            let slug = reference.get_str(REF_FN).ok_or_else(|| {
                PathNotebookError::UnsupportedScheme("fn ref without fn slug".to_string())
            })?;
            content.insert(CONTENT_CODE, box_reflect(slug.to_string()));
            dynrt.insert(DYNRT_FN, box_reflect(slug.to_string()));
            let mut merged = reference
                .get(REF_ARGS)
                .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
                .unwrap_or_default();
            if let Some(args) = args {
                for (key, value) in args.iter() {
                    merged.insert(key, value.reflect_clone());
                }
            }
            dynrt.insert(DYNRT_ARGS, box_reflect(merged));
        }
        SCHEME_CELL => {
            let cell = reference.get_str(REF_CELL).ok_or_else(|| {
                PathNotebookError::UnsupportedScheme("cell ref without cell id".to_string())
            })?;
            content.insert(CONTENT_CELL_ID, box_reflect(cell.to_string()));
            content.insert(CONTENT_CODE, box_reflect(cell.to_string()));
        }
        other => return Err(PathNotebookError::UnsupportedScheme(other.to_string())),
    }
    let mut metadata = EntityMap::new();
    if !dynrt.is_empty() {
        metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    }
    let mut req = request(
        session_id,
        MSG_EXECUTE_REQUEST,
        content,
        JupyterChannel::Shell,
    );
    req.metadata = metadata;
    Ok(req)
}
