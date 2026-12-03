//! jupyter-notebook-runtime domain (ADR 0017/0018): the universal wire contract
//! at the root (shared by both seams), and the ports split by ROLE —
//! `client/` (client↔server seam), `server/` (the hub), `kernel/` (server↔
//! kernel seam + the absorbed in-process execution core), and `extensions/`
//! (vendor protocol extensions: `kernel_registry` extends the server hub,
//! `fn_registry` extends the kernel backend). Std-only plus
//! `dyn-rt-reflect` and `async-trait` (both std-only underneath — ADR 0002
//! amended); no transport, no JSON, no runtime.
//!
//! The role modules are also glob re-exported at this root, so the absorbed
//! execution core keeps its historical flat paths (`domain::Context`,
//! `domain::KernelDispatcher`, `domain::LocatorError`, …).

pub mod client;
pub mod error;
pub mod extensions;
pub mod kernel;
pub mod models;
pub mod server;
pub mod wire;

pub use dyn_rt_reflect::{EntityMap, box_reflect};
// flatten each role's error/ports contents at the root (glob re-exporting the
// whole role modules would make the `ports`/`error` submodule names ambiguous)
pub use client::{error::*, ports::*};
pub use extensions::*;
pub use kernel::{error::*, ports::*};
pub use models::{
    Checkpoint, ContentModel, ContentType, CreateSessionRequest, ExecutionContext, ExecutionState,
    KernelInfo, KernelModel, KernelSelection, KernelSpec, LanguageInfo, PatchSessionRequest,
    SessionModel,
};
pub use server::{error::*, ports::*};
pub use wire::{
    DYNRT_ENABLED, DYNRT_EXPOSE, DYNRT_FNS, DYNRT_KERNELS, DYNRT_METADATA, DYNRT_REGISTER,
    DYNRT_RESULT, DYNRT_SPEC, DYNRT_UNREGISTER, JupyterChannel, JupyterHeader, JupyterMessage,
    MSG_DYNRT_LIST_FNS_REPLY, MSG_DYNRT_LIST_FNS_REQUEST, MSG_DYNRT_LIST_KERNELS_REPLY,
    MSG_DYNRT_LIST_KERNELS_REQUEST, MSG_DYNRT_REGISTER_KERNEL_REPLY,
    MSG_DYNRT_REGISTER_KERNEL_REQUEST, MSG_DYNRT_REMOVE_KERNEL_REPLY,
    MSG_DYNRT_REMOVE_KERNEL_REQUEST, MSG_DYNRT_SET_KERNEL_ENABLED_REPLY,
    MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST, NB_CELLS, NB_METADATA, PROTOCOL_VERSION, Side,
    declared_side, error_msg, header, iso8601_from_unix, iso8601_now, next_msg_id, reply, request,
    status, stream,
};
