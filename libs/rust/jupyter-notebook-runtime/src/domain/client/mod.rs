//! Client face: client↔server seam ports (requester's life).

pub mod error;
pub mod ports;

pub use error::ClientError;
pub use ports::{ClientChannel, ContentsClient, KernelClient, SessionClient};
