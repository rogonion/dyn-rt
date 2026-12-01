//! jupyter-notebook-runtime domain (ADR 0017/0018): the universal wire contract
//! at the root (shared by both seams), and the ports split by ROLE —
//! `client/` (client↔server seam), `server/` (the hub), `kernel/` (server↔
//! kernel seam + the absorbed in-process execution core). Std-only plus
//! `dyn-rt-reflect` and `async-trait` (both std-only underneath — ADR 0002
//! amended); no transport, no JSON, no runtime.

pub mod client;
pub mod error;
pub mod kernel;
pub mod models;
pub mod server;
pub mod wire;

pub use dyn_rt_reflect::{EntityMap, box_reflect};
pub use models::{
    Checkpoint, ContentModel, ContentType, CreateSessionRequest, ExecutionContext, ExecutionState,
    KernelInfo, KernelModel, KernelSelection, KernelSpec, LanguageInfo, PatchSessionRequest,
    SessionModel,
};
pub use wire::{
    DYNRT_EXPOSE, DYNRT_METADATA, JupyterChannel, JupyterHeader, JupyterMessage, NB_CELLS,
    NB_METADATA, PROTOCOL_VERSION, Side, declared_side, error_msg, header, iso8601_from_unix,
    iso8601_now, next_msg_id, reply, request, set_dynrt, status, stream,
};
