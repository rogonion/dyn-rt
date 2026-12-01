//! Client-face adapters (client↔server seam implementations).

pub mod in_program;

pub use in_program::{InProgramChannel, InProgramClient};
