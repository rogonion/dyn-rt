//! `ChannelReferenceExecutor` (ADR 0018 amendment 3): the reference executor
//! that runs a reference as PROTOCOL FRAMES over a client channel to the
//! server — `fn` references become `execute_request` + `metadata.dynrt
//! {fn, args}`, `cell` references become `execute_request` + `content.cell_id`
//! (the server locates the cell in the stored notebook). The result entity
//! comes back on the correlated `execute_reply` at `dynrt.result`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use async_trait::async_trait;
use dyn_rt_jupyter_notebook_runtime::application::client::ReplyWaiter;
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::ClientChannel;
use dyn_rt_jupyter_notebook_runtime::domain::models::ExecutionContext;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{EntityMap, box_reflect};

use crate::domain::{
    PathNotebookError, REF_ARGS, REF_CELL, REF_FN, REFERENCE_SCHEME, ReferenceExecutor,
    SCHEME_CELL, SCHEME_FN,
};

type MessageLog = Rc<RefCell<Vec<JupyterMessage>>>;

/// Executes references by sending `execute_request` frames over a client
/// channel (in-program direct, or over a `ComposedServer`) and awaiting the
/// correlated `execute_reply`.
pub struct ChannelReferenceExecutor {
    channel: Box<dyn ClientChannel>,
    ctx: ExecutionContext,
    log: MessageLog,
    timeout: Duration,
}

impl ChannelReferenceExecutor {
    /// Wrap a connected client channel; every frame the kernel emits is logged
    /// (the executor subscribes at construction so the `ReplyWaiter` sees all
    /// replies).
    pub fn new(channel: Box<dyn ClientChannel>, ctx: ExecutionContext) -> Self {
        let log: MessageLog = Rc::new(RefCell::new(Vec::new()));
        let log2 = log.clone();
        channel.subscribe(Rc::new(move |msg| log2.borrow_mut().push(msg)));
        ChannelReferenceExecutor {
            channel,
            ctx,
            log,
            timeout: Duration::from_secs(30),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The log of every frame seen on the channel (for inspection/tests).
    pub fn log(&self) -> MessageLog {
        self.log.clone()
    }
}

#[async_trait(?Send)]
impl ReferenceExecutor for ChannelReferenceExecutor {
    async fn execute(
        &self,
        reference: &EntityMap,
        args: Option<&EntityMap>,
    ) -> Result<EntityMap, PathNotebookError> {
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
                // args: the reference's own args first, call-time args override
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
            &self.ctx.session_id,
            MSG_EXECUTE_REQUEST,
            content,
            JupyterChannel::Shell,
        );
        req.metadata = metadata;
        let req_id = req.header.msg_id.clone();
        let waiter = ReplyWaiter::new(self.log.clone());
        waiter.register(&req_id);
        self.channel
            .send(req, &self.ctx)
            .await
            .map_err(|e| PathNotebookError::ExecutionFailed(format!("send: {e}")))?;
        let reply = waiter
            .wait_for_reply_type(&req_id, Some(MSG_EXECUTE_REPLY), self.timeout)
            .ok_or_else(|| PathNotebookError::Timeout(req_id.clone()))?;
        let status = reply.content.get_str(CONTENT_STATUS).unwrap_or("");
        if status == "error" {
            let ename = reply.content.get_str(CONTENT_ENAME).unwrap_or("Error");
            let evalue = reply.content.get_str(CONTENT_EVALUE).unwrap_or("");
            return Err(PathNotebookError::ExecutionFailed(format!(
                "{ename}: {evalue}"
            )));
        }
        // the result entity rides the reply at dynrt.result (absent when the
        // handler produced only iopub outputs — a vacuous ok)
        Ok(reply
            .content
            .get(DYNRT_RESULT)
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
            .unwrap_or_default())
    }
}
