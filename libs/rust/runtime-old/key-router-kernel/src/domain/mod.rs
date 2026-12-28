//! key-router-kernel domain layer (ADR 0002/0023): `kernel` — op URIs,
//! `ReflectKey`/`LookupKey`, `ResolvedDirective`, and the composite
//! `KeyRouterKernel` port; `processor` — the `LookupRegistry` + `LookupProcessor`
//! ports + `RegisterMode`; `lookup` — the lookup directive grammar + AST
//! injection.

pub mod kernel;
pub mod lookup;
pub mod processor;

pub use kernel::*;
pub use lookup::*;
pub use processor::*;
