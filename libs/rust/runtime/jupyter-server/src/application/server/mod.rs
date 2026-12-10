//! jupyter-server application, server subdomain (ADR 0019/0024): the use-case
//! layer is now the domain ports' default methods (see the composite `Server`
//! port in `domain/server/ports.rs`); the concrete default implementations
//! (contents store, kernel manager, session manager, dispatch) live in
//! `adapters/server/` as the default adapters.
