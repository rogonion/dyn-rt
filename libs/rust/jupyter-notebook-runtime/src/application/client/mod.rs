//! Client-side application: reply waiting (deadline/withdraw) and the
//! outputs save-back merge into the notebook document.

pub mod outputs;
pub mod wait;

pub use outputs::apply_execution_outputs;
pub use wait::ReplyWaiter;
