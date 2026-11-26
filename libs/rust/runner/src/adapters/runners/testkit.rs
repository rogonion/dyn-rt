//! Testkit fakes for the runner ports — together a complete mock runner to
//! wire into `Runner::new` in tests and examples. `MockLocator` is
//! map-backed; `MockKernel` is a small registry (entries by slug, resolved
//! from the cell's `kernel` hint or the first entry) serving the `script`
//! and `callable` execution models and driving the caller's hooks;
//! `MockHook` is a scripted [`Hook`]. Drive runs with
//! [`crate::adapters::block_on::block_on`], a std-only driver for the ports'
//! boxed futures (fine for fakes whose futures never actually pend on IO).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Mutex;

use crate::domain::{
    BoxFuture, CallbackError, EntityMap, Hook, Hooks, Kernel, KernelError, KernelExecution,
    Locator, LocatorError, OutputStream,
};
use crate::entity_map;

// ---------------------------------------------------------------------------
// MockLocator: reference entity {notebook, cell} → key "notebook/cell"
// ---------------------------------------------------------------------------

pub struct MockLocator {
    pub cells: HashMap<String, EntityMap>,
}

impl MockLocator {
    pub fn new() -> Self {
        MockLocator {
            cells: HashMap::new(),
        }
    }

    /// Register `cell` under the reference `{notebook, cell}` it resolves to.
    pub fn add(&mut self, notebook: &str, cell: &str, resolved: EntityMap) {
        self.cells.insert(format!("{notebook}/{cell}"), resolved);
    }
}

impl Default for MockLocator {
    fn default() -> Self {
        Self::new()
    }
}

impl Locator for MockLocator {
    fn locate<'a>(
        &'a self,
        reference: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, LocatorError>> {
        Box::pin(async move {
            let notebook = reference.get_str("notebook").unwrap_or("");
            let cell = reference.get_str("cell").unwrap_or("");
            let key = format!("{notebook}/{cell}");
            self.cells
                .get(&key)
                .cloned()
                .ok_or(LocatorError::NotFound(key))
        })
    }
}

// ---------------------------------------------------------------------------
// MockKernel: a registry of entries serving the script and callable models,
// driving the caller's hooks (begin/output/end). Records the last executed
// cell and every entity an output hook returned.
// ---------------------------------------------------------------------------

pub struct MockKernelEntry {
    pub slug: String,
    /// Output items streamed by the `script` model on success.
    pub items: Vec<EntityMap>,
    /// When set, `script` fails with this error instead of streaming.
    pub error: Option<KernelError>,
    /// The result entity the `callable` model returns; `None` = the model is
    /// unsupported for this entry (`UnsupportedSignature`).
    pub fn_result: Option<EntityMap>,
}

impl MockKernelEntry {
    pub fn streaming(slug: &str, items: Vec<EntityMap>) -> Self {
        MockKernelEntry {
            slug: slug.to_string(),
            items,
            error: None,
            fn_result: None,
        }
    }

    pub fn failing(slug: &str, error: KernelError) -> Self {
        MockKernelEntry {
            slug: slug.to_string(),
            items: Vec::new(),
            error: Some(error),
            fn_result: None,
        }
    }

    pub fn callable(slug: &str, result: EntityMap) -> Self {
        MockKernelEntry {
            slug: slug.to_string(),
            items: Vec::new(),
            error: None,
            fn_result: Some(result),
        }
    }
}

pub struct MockKernel {
    pub entries: Vec<MockKernelEntry>,
    last_cell: Mutex<Option<EntityMap>>,
    /// Entities returned by `output` hooks, in order.
    pub hook_results: Rc<RefCell<Vec<EntityMap>>>,
    /// One entry per hook invocation: `"begin:none"`, `"output:some"`, …
    pub hook_calls: Rc<RefCell<Vec<String>>>,
}

impl MockKernel {
    pub fn new(entries: Vec<MockKernelEntry>) -> Self {
        MockKernel {
            entries,
            last_cell: Mutex::new(None),
            hook_results: Rc::new(RefCell::new(Vec::new())),
            hook_calls: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Resolve the entry for `cell`: its `kernel` hint slug, else the first.
    fn resolve_entry<'a>(
        &'a self,
        cell: &'a EntityMap,
    ) -> Result<&'a MockKernelEntry, KernelError> {
        match cell.get_str("kernel") {
            Some(slug) => self
                .entries
                .iter()
                .find(|e| e.slug == slug)
                .ok_or_else(|| KernelError::NotFound(format!("no kernel with slug {slug:?}"))),
            None => self
                .entries
                .first()
                .ok_or_else(|| KernelError::NotFound("registry is empty".to_string())),
        }
    }

    fn record_call(&self, call: String) {
        self.hook_calls.borrow_mut().push(call);
    }

    async fn drive_hook(
        &self,
        hooks: Option<&Hooks>,
        key: &str,
        input: Option<&EntityMap>,
    ) -> Result<Option<EntityMap>, KernelError> {
        let Some(hooks) = hooks else { return Ok(None) };
        let Some(hook) = hooks.get(key) else {
            return Ok(None);
        };
        self.record_call(format!(
            "{key}:{}",
            if input.is_some() { "some" } else { "none" }
        ));
        hook.call(input).await.map_err(KernelError::Hook)
    }
}

impl Kernel for MockKernel {
    fn descriptor(&self) -> EntityMap {
        entity_map! { "kind" => "mock-registry".to_string() }
    }

    fn last_cell(&self) -> Option<EntityMap> {
        self.last_cell.lock().unwrap().clone()
    }

    fn script<'a>(
        &'a self,
        cell: &'a EntityMap,
        _args: &'a EntityMap,
        hooks: Option<&'a Hooks>,
    ) -> BoxFuture<'a, Result<KernelExecution, KernelError>> {
        Box::pin(async move {
            *self.last_cell.lock().unwrap() = Some(cell.clone());
            let entry = self.resolve_entry(cell)?;
            if let Some(error) = &entry.error {
                return Err(error.clone());
            }
            self.drive_hook(hooks, Hooks::BEGIN, None).await?;
            // with an output hook, the kernel consumes the stream itself,
            // driving the hook per item; otherwise the caller drains it
            let mut remaining = entry.items.clone();
            if hooks.is_some_and(|h| h.get(Hooks::OUTPUT).is_some()) {
                for item in std::mem::take(&mut remaining) {
                    if let Some(result) = self.drive_hook(hooks, Hooks::OUTPUT, Some(&item)).await?
                    {
                        self.hook_results.borrow_mut().push(result);
                    }
                }
            }
            self.drive_hook(hooks, Hooks::END, None).await?;
            Ok(KernelExecution {
                descriptor: entity_map! { "slug" => entry.slug.clone() },
                stream: Box::new(MockStream::new(remaining)),
            })
        })
    }

    fn callable<'a>(
        &'a self,
        cell: &'a EntityMap,
        _args: &'a EntityMap,
        hooks: Option<&'a Hooks>,
    ) -> BoxFuture<'a, Result<EntityMap, KernelError>> {
        Box::pin(async move {
            *self.last_cell.lock().unwrap() = Some(cell.clone());
            let entry = self.resolve_entry(cell)?;
            let Some(mut result) = entry.fn_result.clone() else {
                return Err(KernelError::UnsupportedSignature("callable".to_string()));
            };
            self.drive_hook(hooks, Hooks::BEGIN, None).await?;
            if let Some(transformed) = self.drive_hook(hooks, Hooks::OUTPUT, Some(&result)).await? {
                result = transformed;
                self.hook_results.borrow_mut().push(result.clone());
            }
            self.drive_hook(hooks, Hooks::END, None).await?;
            Ok(result)
        })
    }
}

// ---------------------------------------------------------------------------
// MockStream: pops items front to back
// ---------------------------------------------------------------------------

pub struct MockStream {
    items: VecDeque<EntityMap>,
}

impl MockStream {
    pub fn new(items: Vec<EntityMap>) -> Self {
        MockStream {
            items: items.into(),
        }
    }
}

impl OutputStream for MockStream {
    fn next<'a>(&'a mut self) -> BoxFuture<'a, Option<EntityMap>> {
        Box::pin(async move { self.items.pop_front() })
    }
}

// ---------------------------------------------------------------------------
// MockHook: scripted Hook — records each call's input shape ("some"/"none"),
// then either fails, returns nothing (sink), or returns a fixed entity
// (transform/producer)
// ---------------------------------------------------------------------------

pub struct MockHook {
    pub calls: Rc<RefCell<Vec<String>>>,
    pub respond: Option<EntityMap>,
    pub fail: Option<CallbackError>,
}

impl MockHook {
    /// Void form: accepts input or not, returns nothing.
    pub fn sink() -> (Self, Rc<RefCell<Vec<String>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        (
            MockHook {
                calls: calls.clone(),
                respond: None,
                fail: None,
            },
            calls,
        )
    }

    /// Transform/producer form: returns a fixed entity.
    pub fn transform(result: EntityMap) -> (Self, Rc<RefCell<Vec<String>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        (
            MockHook {
                calls: calls.clone(),
                respond: Some(result),
                fail: None,
            },
            calls,
        )
    }

    /// Failing form.
    pub fn failing(error: CallbackError) -> (Self, Rc<RefCell<Vec<String>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        (
            MockHook {
                calls: calls.clone(),
                respond: None,
                fail: Some(error),
            },
            calls,
        )
    }
}

impl Hook for MockHook {
    fn call<'a>(
        &'a self,
        input: Option<&'a EntityMap>,
    ) -> BoxFuture<'a, Result<Option<EntityMap>, CallbackError>> {
        Box::pin(async move {
            self.calls.borrow_mut().push(if input.is_some() {
                "some".to_string()
            } else {
                "none".to_string()
            });
            if let Some(error) = &self.fail {
                return Err(error.clone());
            }
            Ok(self.respond.clone())
        })
    }
}
