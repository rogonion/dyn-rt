//! jupyter-notebook-runtime domain (ADR 0017/0018): the universal wire contract
//! at the root (shared by both seams), and the ports split by ROLE —
//! `client/` (client↔server seam), `server/` (the hub), `kernel/` (server↔
//! kernel seam + the absorbed in-process execution core). Std-only plus
//! `dyn-rt-reflect` and `async-trait` (both std-only underneath — ADR 0002
//! amended); no transport, no JSON, no runtime.
//!
//! The role modules are also glob re-exported at this root, so the absorbed
//! execution core keeps its historical flat paths (`domain::Context`,
//! `domain::KernelDispatcher`, `domain::LocatorError`, …).

pub mod client;
pub mod error;
pub mod kernel;
pub mod models;
pub mod server;
pub mod wire;

pub use dyn_rt_reflect::{EntityMap, box_reflect};
// flatten each role's error/ports contents at the root (glob re-exporting the
// whole role modules would make the `ports`/`error` submodule names ambiguous)
pub use client::{error::*, ports::*};
pub use kernel::{error::*, ports::*};
pub use models::{
    Checkpoint, ContentModel, ContentType, CreateSessionRequest, ExecutionContext, ExecutionState,
    KernelInfo, KernelModel, KernelSelection, KernelSpec, LanguageInfo, PatchSessionRequest,
    SessionModel,
};
pub use server::{error::*, ports::*};
pub use wire::{
    DYNRT_EXPOSE, DYNRT_METADATA, JupyterChannel, JupyterHeader, JupyterMessage, NB_CELLS,
    NB_METADATA, PROTOCOL_VERSION, Side, declared_side, error_msg, header, iso8601_from_unix,
    iso8601_now, kernel_id_of, next_msg_id, reply, request, set_dynrt, status, stream,
};
