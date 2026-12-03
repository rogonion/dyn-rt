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
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::ClientChannel;
use dyn_rt_jupyter_notebook_runtime::domain::models::ExecutionContext;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::EntityMap;

use crate::domain::{PathNotebookError, ReferenceExecutor, reference_request};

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
        // the reference → frame mapping lives in the kernel seam of the domain
        let req = reference_request(reference, args, &self.ctx.session_id)?;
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
