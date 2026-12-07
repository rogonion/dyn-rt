//! The standalone ReferenceRegistry (ADR 0018/0019): `db_type ->
//! Arc<dyn ReferenceProvider>`, shareable across kernel instances. jsonpath
//! plugs in as one provider; bespoke databases register under their own type.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::domain::kernel::{Reference, ReferenceProvider};
use crate::error::ReferenceRouterError;

/// The shared registry of reference providers, keyed by db type. Not
/// `Send`/`Sync` (Reflect values are not `Send`) — fine for the single-threaded
/// in-process server.
#[derive(Default)]
pub struct ReferenceRegistry {
    providers: Mutex<HashMap<String, Arc<dyn ReferenceProvider>>>,
}

impl ReferenceRegistry {
    pub fn new() -> Self {
        ReferenceRegistry {
            providers: Mutex::new(HashMap::new()),
        }
    }

    /// Registers a provider under its `db_type()` (replacing any existing).
    pub fn register_provider(&self, provider: Arc<dyn ReferenceProvider>) {
        self.providers
            .lock()
            .expect("providers lock")
            .insert(provider.db_type().to_string(), provider);
    }

    /// The provider for a db type, if registered.
    pub fn provider(&self, db_type: &str) -> Option<Arc<dyn ReferenceProvider>> {
        self.providers
            .lock()
            .expect("providers lock")
            .get(db_type)
            .cloned()
    }

    /// The registered db types (sorted).
    pub fn db_types(&self) -> Vec<String> {
        let mut types: Vec<String> = self
            .providers
            .lock()
            .expect("providers lock")
            .keys()
            .cloned()
            .collect();
        types.sort();
        types
    }

    /// Resolves `raw_params` through the provider for `db_type`.
    pub fn resolve(
        &self,
        db_type: &str,
        format: &str,
        raw_params: &str,
    ) -> Result<Option<Reference>, ReferenceRouterError> {
        let known = self.db_types();
        let provider =
            self.provider(db_type)
                .ok_or_else(|| ReferenceRouterError::UnknownDbType {
                    db_type: db_type.to_string(),
                    known,
                })?;
        provider.find(format, raw_params)
    }
}
