//! `LocalReferenceExecutor`: the LOCAL [`ReferenceExecutor`] adapter —
//! executes `fn` references by calling the in-process [`FnRegistry`] DIRECTLY
//! (no wire frames, no server, no kernel process). This is the other door of
//! the executor seam: `ChannelReferenceExecutor` runs references REMOTELY as
//! `execute_request` frames through a server to a kernel; this one runs them
//! LOCALLY as plain function calls. Both execute the SAME handlers (the fn
//! registry is shared), and schema/path-notebook consumers cannot tell them
//! apart — the port signature has no wire types.
//!
//! `cell` references are inherently server-side (the server locates the cell
//! in the stored notebook via `content.cell_id`), so locally they are an
//! explicit [`PathNotebookError::UnsupportedScheme`].

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_jupyter_notebook_runtime::domain::extensions::FnRegistry;
use dyn_rt_reflect::EntityMap;

use crate::domain::{
    PathNotebookError, REF_ARGS, REF_FN, REFERENCE_SCHEME, ReferenceExecutor, SCHEME_FN,
};

/// Executes references locally against an in-process fn registry.
pub struct LocalReferenceExecutor {
    fns: Rc<dyn FnRegistry>,
}

impl LocalReferenceExecutor {
    pub fn new(fns: Rc<dyn FnRegistry>) -> Self {
        LocalReferenceExecutor { fns }
    }
}

#[async_trait(?Send)]
impl ReferenceExecutor for LocalReferenceExecutor {
    async fn execute(
        &self,
        reference: &EntityMap,
        args: Option<&EntityMap>,
    ) -> Result<EntityMap, PathNotebookError> {
        let scheme = reference.get_str(REFERENCE_SCHEME).unwrap_or("");
        if scheme != SCHEME_FN {
            return Err(PathNotebookError::UnsupportedScheme(format!(
                "{scheme:?} (local execution supports fn references only; cell references need the server's stored notebook)"
            )));
        }
        let slug = reference.get_str(REF_FN).ok_or_else(|| {
            PathNotebookError::UnsupportedScheme("fn ref without fn slug".to_string())
        })?;
        // args: the reference's own args first, call-time args override —
        // same merge as the kernel seam's reference_request
        let mut merged = reference
            .get(REF_ARGS)
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
            .unwrap_or_default();
        if let Some(args) = args {
            for (key, value) in args.iter() {
                merged.insert(key, value.reflect_clone());
            }
        }
        self.fns
            .invoke_fn(slug, &merged)
            .map_err(|err| PathNotebookError::ExecutionFailed(err.to_string()))
    }
}
