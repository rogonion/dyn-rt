//! Shared adapter-level error vocabulary for the notebook-runtime module
//! (ADR 0002/0011). Each PORT owns its base error enum next to the port
//! definition in `ports/` (one error enum per port, `#[non_exhaustive]`,
//! extended by adapters through the `Adapter(Box<dyn Error>)` variant —
//! `Error::source()` chains to it). The standard adapter-level errors below
//! live here for adapters to reuse; adapters may equally box their own error
//! enums.

use std::fmt;

/// Standard error code for [`UnsupportedSignature`].
pub const ERR_UNSUPPORTED_SIGNATURE: &str = "unsupported_signature";
/// Standard error code for [`CapabilityNotFound`].
pub const ERR_CAPABILITY_NOT_FOUND: &str = "capability_not_found";

/// Standard adapter error: the dispatcher does not serve this execution kind —
/// never a silent fallback to another kind. Boxed into
/// [`super::ports::dispatcher::KernelDispatcherError::Adapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedSignature(pub String);

impl fmt::Display for UnsupportedSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unsupported signature: {}", self.0)
    }
}

impl std::error::Error for UnsupportedSignature {}

/// Standard adapter error: a context capability lookup missed (capability
/// must exist — a miss is explicit). Boxed into
/// [`super::ports::dispatcher::KernelDispatcherError::Adapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityNotFound(pub String);

impl fmt::Display for CapabilityNotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "capability not found: {}", self.0)
    }
}

impl std::error::Error for CapabilityNotFound {}

/// Standard error code for [`NotImplemented`].
pub const ERR_NOT_IMPLEMENTED: &str = "not_implemented";

/// Standard adapter error: the port method has no implementation here (the
/// trait's default body). Boxed into the port error's `Adapter` variant —
/// this is how OPTIONAL port methods (e.g. the registry-like
/// `NotebookRuntime::register_*`) signal "not supported by this runtime".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotImplemented(pub String);

impl fmt::Display for NotImplemented {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "operation not implemented: {}", self.0)
    }
}

impl std::error::Error for NotImplemented {}
