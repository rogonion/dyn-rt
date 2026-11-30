//! jupyter-notebook-runtime domain (ADR 0017): the Jupyter Messaging Protocol
//! wire contract, the server-side models, the ports, and the error vocabulary.
//! Std-only plus `dyn-rt-reflect` and `async-trait` (both std-only underneath —
//! ADR 0002 amended); no transport, no JSON, no runtime.

pub mod error;
pub mod models;
pub mod ports;
pub mod wire;

pub use dyn_rt_reflect::{EntityMap, box_reflect};
pub use error::{
    ContentsError, KernelBackendError, KernelManagerError, ProvisionerError, SessionError,
};
pub use models::{
    Checkpoint, ContentModel, ContentType, CreateSessionRequest, ExecutionContext, ExecutionState,
    KernelInfo, KernelModel, KernelSelection, KernelSpec, LanguageInfo, PatchSessionRequest,
    SessionModel,
};
pub use ports::{
    ChannelConnection, ContentsService, KernelBackend, KernelManager, KernelProvisioner,
    MessageSink, SessionManager,
};
pub use wire::{
    DYNRT_EXPOSE, DYNRT_METADATA, JupyterChannel, JupyterHeader, JupyterMessage, NB_CELLS,
    NB_METADATA, PROTOCOL_VERSION,
};
