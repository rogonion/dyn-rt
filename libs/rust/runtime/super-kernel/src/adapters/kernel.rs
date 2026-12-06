//! The super-kernel adapter for the jupyter-server: a [`KernelProvisioner`]
//! that launches [`SuperKernel`]s for the `dynrt` kernel spec. Handlers are
//! registered as factories (one fresh handler instance per launched kernel,
//! since `KernelProvisioner::launch` takes `&self`).

use std::collections::HashMap;

use dyn_rt_jupyter_server::domain::server::{KernelBackend, KernelProvisioner, KernelSpec};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, entity_map};

use crate::application::kernel::{SUPER_KERNEL_NAME, SuperKernel};
use crate::domain::kernel::DirectiveHandler;

/// A factory producing one fresh handler instance per launched kernel.
pub type HandlerFactory = Box<dyn Fn() -> Box<dyn DirectiveHandler> + Send + Sync>;

/// Launches [`SuperKernel`]s under the `dynrt` kernel spec (configurable).
pub struct SuperKernelProvisioner {
    spec_name: String,
    factories: HashMap<String, HandlerFactory>,
    default_factory: Option<HandlerFactory>,
}

impl Default for SuperKernelProvisioner {
    fn default() -> Self {
        SuperKernelProvisioner::new()
    }
}

impl SuperKernelProvisioner {
    /// A provisioner for the `dynrt` spec with no handlers.
    pub fn new() -> Self {
        SuperKernelProvisioner {
            spec_name: SUPER_KERNEL_NAME.to_string(),
            factories: HashMap::new(),
            default_factory: None,
        }
    }

    /// Overrides the kernel-spec name (default [`SUPER_KERNEL_NAME`]).
    pub fn with_spec_name(mut self, name: &str) -> Self {
        self.spec_name = name.to_string();
        self
    }

    /// Registers a handler factory under `name` (the `dynrt:kernel` value it
    /// answers to).
    pub fn register_handler(
        &mut self,
        name: &str,
        factory: impl Fn() -> Box<dyn DirectiveHandler> + Send + Sync + 'static,
    ) {
        self.factories.insert(name.to_string(), Box::new(factory));
    }

    /// Sets the default-handler factory (cells without `dynrt:kernel`).
    pub fn set_default_handler(
        &mut self,
        factory: impl Fn() -> Box<dyn DirectiveHandler> + Send + Sync + 'static,
    ) {
        self.default_factory = Some(Box::new(factory));
    }
}

impl KernelProvisioner for SuperKernelProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: self.spec_name.clone(),
            display_name: "dyn-rt (markdown directives)".to_string(),
            language: "markdown".to_string(),
            metadata: entity_map! {
                "directive_prefix" => "dynrt:".to_string(),
            },
        }])
    }

    fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        if kernel_name != self.spec_name {
            return Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            });
        }
        let mut kernel = SuperKernel::new();
        for factory in self.factories.values() {
            kernel.register_handler(factory());
        }
        if let Some(factory) = &self.default_factory {
            kernel.set_default_handler(factory());
        }
        Ok(Box::new(kernel))
    }
}
