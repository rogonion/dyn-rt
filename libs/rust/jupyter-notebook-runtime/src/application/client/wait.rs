//! Client-side reply waiting (ADR 0018): correlate replies to requests by
//! `parent_header.msg_id`, with deadline and withdraw. In-program
//! implementation over a shared message log (a WS adapter would wait on the
//! socket instead — same logic, different transport, per the callback seam).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::domain::wire::JupyterMessage;

/// A waiter over a shared incoming-message log: `register` a request,
/// `wait_for_reply` blocks (in-program) until the correlated reply arrives,
/// the deadline passes, or the request is withdrawn.
pub struct ReplyWaiter {
    log: Rc<RefCell<Vec<JupyterMessage>>>,
    pending: Rc<RefCell<Vec<String>>>,
}

impl ReplyWaiter {
    pub fn new(log: Rc<RefCell<Vec<JupyterMessage>>>) -> Self {
        ReplyWaiter {
            log,
            pending: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Mark a request msg_id as pending.
    pub fn register(&self, request_msg_id: &str) {
        self.pending.borrow_mut().push(request_msg_id.to_string());
    }

    /// Withdraw a pending request (e.g. user navigated away).
    pub fn withdraw(&self, request_msg_id: &str) -> bool {
        let mut pending = self.pending.borrow_mut();
        if let Some(pos) = pending.iter().position(|id| id == request_msg_id) {
            pending.remove(pos);
            true
        } else {
            false
        }
    }

    /// Wait for the reply whose `parent_header.msg_id == request_msg_id`.
    /// Returns `None` on deadline or withdrawal.
    pub fn wait_for_reply(
        &self,
        request_msg_id: &str,
        timeout: Duration,
    ) -> Option<JupyterMessage> {
        self.wait_for_reply_type(request_msg_id, None, timeout)
    }

    /// Wait for a correlated frame of a specific `msg_type` (e.g.
    /// `execute_reply` on shell — iopub broadcasts correlate too but are not
    /// replies). Returns `None` on deadline or withdrawal.
    pub fn wait_for_reply_type(
        &self,
        request_msg_id: &str,
        msg_type: Option<&str>,
        timeout: Duration,
    ) -> Option<JupyterMessage> {
        let deadline = Instant::now() + timeout;
        loop {
            if !self.pending.borrow().iter().any(|id| id == request_msg_id) {
                return None; // withdrawn
            }
            let found = {
                let log = self.log.borrow();
                log.iter()
                    .find(|m| {
                        m.parent_header
                            .as_ref()
                            .is_some_and(|parent| parent.msg_id == request_msg_id)
                            && msg_type.is_none_or(|t| m.header.msg_type == t)
                    })
                    .cloned()
            };
            if let Some(msg) = found {
                return Some(msg);
            }
            if Instant::now() >= deadline {
                return None; // deadline
            }
            std::thread::yield_now();
        }
    }
}
