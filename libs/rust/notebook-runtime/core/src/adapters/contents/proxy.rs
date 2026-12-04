//! `ProxyContents` (ADR 0011 amendment 19): the DEFAULT dumb `ContentsService`
//! — a pure proxy that forwards `retrieve` to the shared `SourceRegistry` and
//! leaves CRUD at the `NotImplemented` default. For runtimes/testkit setups
//! that need a `contents()` but have no curated contents of their own: the
//! pipeline then behaves exactly as if lookups went straight to the sources.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use crate::adapters::sources::registry::SourceRegistry;
use crate::domain::{ContentsError, ContentsService, SourceService};

/// The default proxy contents: `retrieve` = source-registry retrieve.
pub struct ProxyContents {
    sources: Rc<SourceRegistry>,
}

impl ProxyContents {
    pub fn new(sources: Rc<SourceRegistry>) -> Self {
        ProxyContents { sources }
    }
}

#[async_trait(?Send)]
impl ContentsService for ProxyContents {
    fn id(&self) -> &str {
        "proxy-contents"
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, ContentsError> {
        SourceService::retrieve(&*self.sources, reference)
            .await
            .map_err(ContentsError::Source)
    }
}
