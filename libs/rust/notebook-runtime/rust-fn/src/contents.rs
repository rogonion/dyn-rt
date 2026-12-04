//! The fn registry as a [`ContentsService`] (ADR 0011 amendment 18): the
//! slug registry is CONTENT — the [`FnSource`] owns the registry and still
//! owns cell resolution (`SourceService`); this impl exposes the same
//! registry through the contents port so the default runtime can route to it
//! like any other contents service:
//!
//! - `save({fn: slug}, cell)` registers the function — the cell must carry the
//!   handler at `metadata.dynrt.handler` plus optional
//!   `metadata.dynrt.required_args`
//! - `delete({fn: slug})` unregisters the slug
//! - `list()` returns the `{fn: slug}` references (sorted for determinism)
//! - `retrieve(reference)` proxies to the `SourceService` impl

use std::rc::Rc;

use async_trait::async_trait;

use crate::source::{FN_ID, FnSource};
use dyn_rt_notebook_runtime::adapters::keys::REF_FN;
use dyn_rt_notebook_runtime::adapters::runtimes::{Handler, InlineHandler};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_METADATA, DYNRT_HANDLER, DYNRT_METADATA, DYNRT_REQUIRED_ARGS,
};
use dyn_rt_notebook_runtime::domain::{
    ContentsError, ContentsService, Context, EntityMap, KernelDispatcherError, SourceService,
};
use dyn_rt_notebook_runtime::entity_map;

/// Adapt an `Rc<dyn Handler>` back into a `Box<dyn Handler>` for registration.
struct SharedHandler(Rc<dyn Handler>);

#[async_trait(?Send)]
impl Handler for SharedHandler {
    async fn call(
        &self,
        ctx: &dyn Context,
        args: &EntityMap,
    ) -> Result<EntityMap, KernelDispatcherError> {
        self.0.call(ctx, args).await
    }
}

#[async_trait(?Send)]
impl ContentsService for FnSource {
    fn id(&self) -> &str {
        FN_ID
    }

    fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => FN_ID.to_string(),
            "kind" => "contents".to_string(),
            "schemes" => vec!["fn".to_string()],
            "tags" => vec!["registry".to_string()],
        }
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, ContentsError> {
        SourceService::retrieve(self, reference)
            .await
            .map_err(ContentsError::Source)
    }

    async fn save(&self, reference: &EntityMap, content: &EntityMap) -> Result<(), ContentsError> {
        let slug = reference.get_str(REF_FN).ok_or_else(|| {
            ContentsError::UnsupportedReference("reference missing 'fn' slug".to_string())
        })?;
        let dynrt = content
            .get(CELL_METADATA)
            .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
            .and_then(|m| m.get(DYNRT_METADATA))
            .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
            .ok_or_else(|| {
                ContentsError::UnsupportedReference(
                    "content cell missing 'metadata.dynrt'".to_string(),
                )
            })?;
        let handler = dynrt
            .get(DYNRT_HANDLER)
            .and_then(|h| h.reflect_as_any().downcast_ref::<InlineHandler>())
            .ok_or_else(|| {
                ContentsError::UnsupportedReference(
                    "content cell missing 'metadata.dynrt.handler'".to_string(),
                )
            })?;
        let required_args: Vec<String> = dynrt
            .get(DYNRT_REQUIRED_ARGS)
            .and_then(|v| v.reflect_as_any().downcast_ref::<Vec<String>>())
            .cloned()
            .unwrap_or_default();
        let required_refs: Vec<&str> = required_args.iter().map(|s| s.as_str()).collect();
        self.registry().register(
            slug,
            &required_refs,
            Box::new(SharedHandler(handler.0.clone())),
        );
        Ok(())
    }

    async fn delete(&self, reference: &EntityMap) -> Result<(), ContentsError> {
        let slug = reference.get_str(REF_FN).ok_or_else(|| {
            ContentsError::UnsupportedReference("reference missing 'fn' slug".to_string())
        })?;
        if self.registry().remove(slug) {
            Ok(())
        } else {
            Err(ContentsError::NotFound(format!(
                "no fn registered for slug {slug:?}"
            )))
        }
    }

    async fn list(&self) -> Result<Vec<EntityMap>, ContentsError> {
        let mut slugs = self.registry().slugs();
        slugs.sort();
        Ok(slugs
            .into_iter()
            .map(|slug| entity_map! { REF_FN => slug })
            .collect())
    }
}
