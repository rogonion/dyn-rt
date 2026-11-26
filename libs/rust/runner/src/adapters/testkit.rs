//! Testkit fakes for the runner ports (ADR 0011): an in-memory `MockLocator`
//! (map-backed), a `MockKernel` (a small registry: entries by slug, resolved
//! from the cell's `kernel` hint or the first entry), a `MockStream`, and a
//! scripted `MockPost`. Plus `block_on`, a std-only driver for the ports'
//! boxed futures — fine for fakes whose futures never actually pend on IO.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use crate::domain::{
    BoxFuture, EntityMap, Kernel, KernelError, KernelExecution, Locator, LocatorError,
    OutputStream, Ports, PostError, PostHandler,
};
use crate::entity_map;

/// Drive a future to completion with a no-op waker. Only for futures that
/// never genuinely pend on external IO (all testkit fakes qualify).
pub fn block_on<F: Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn clone_raw(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    fn no_op(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone_raw, no_op, no_op, no_op);

    // SAFETY: the vtable functions never dereference the null data pointer;
    // the waker is only used to satisfy `Context::from_waker`.
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match Pin::new(&mut future).poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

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
// MockKernel: a registry of entries; the cell's "kernel" hint picks the slug,
// otherwise the first entry. Records the last executed cell.
// ---------------------------------------------------------------------------

pub struct MockKernelEntry {
    pub slug: String,
    /// Output items streamed on successful execution.
    pub items: Vec<EntityMap>,
    /// When set, `execute` fails with this error instead of streaming.
    pub error: Option<KernelError>,
}

impl MockKernelEntry {
    pub fn streaming(slug: &str, items: Vec<EntityMap>) -> Self {
        MockKernelEntry {
            slug: slug.to_string(),
            items,
            error: None,
        }
    }

    pub fn failing(slug: &str, error: KernelError) -> Self {
        MockKernelEntry {
            slug: slug.to_string(),
            items: Vec::new(),
            error: Some(error),
        }
    }
}

pub struct MockKernel {
    pub entries: Vec<MockKernelEntry>,
    last_cell: Mutex<Option<EntityMap>>,
}

impl MockKernel {
    pub fn new(entries: Vec<MockKernelEntry>) -> Self {
        MockKernel {
            entries,
            last_cell: Mutex::new(None),
        }
    }
}

impl Kernel for MockKernel {
    fn descriptor(&self) -> EntityMap {
        entity_map! { "kind" => "mock-registry".to_string() }
    }

    fn last_cell(&self) -> Option<EntityMap> {
        self.last_cell.lock().unwrap().clone()
    }

    fn execute<'a>(
        &'a self,
        cell: &'a EntityMap,
        _args: &'a EntityMap,
    ) -> BoxFuture<'a, Result<KernelExecution, KernelError>> {
        Box::pin(async move {
            *self.last_cell.lock().unwrap() = Some(cell.clone());
            let entry = match cell.get_str("kernel") {
                Some(slug) => self
                    .entries
                    .iter()
                    .find(|e| e.slug == slug)
                    .ok_or_else(|| {
                        KernelError::NotFound(format!("no kernel with slug {slug:?}"))
                    })?,
                None => self
                    .entries
                    .first()
                    .ok_or_else(|| KernelError::NotFound("registry is empty".to_string()))?,
            };
            if let Some(error) = &entry.error {
                return Err(error.clone());
            }
            Ok(KernelExecution {
                descriptor: entity_map! { "slug" => entry.slug.clone() },
                stream: Box::new(MockStream::new(entry.items.clone())),
            })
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
// MockPost: records every item it sees, then returns a scripted result entity
// per item. This is where "intelligent execution" lives in the fakes — e.g.
// `ProbePorts` drives a whole continuation (locate → execute → drain) itself
// through the ports, exactly like a real DAG-aware handler would.
// ---------------------------------------------------------------------------

pub enum MockPostBehavior {
    /// Return the item itself as the result entity.
    Echo,
    /// Return these result entities in order (the last one repeats).
    Fixed(Vec<EntityMap>),
    /// Fail every item with this error.
    Fail(PostError),
    /// On every item, resolve `reference` via the locator port, execute the
    /// resolved cell via the kernel port, drain its stream, and return a
    /// result entity recording what the continuation produced — proves the
    /// handler received working port access.
    ProbePorts { reference: EntityMap },
}

pub struct MockPost {
    seen: Mutex<Vec<EntityMap>>,
    behavior: MockPostBehavior,
}

impl MockPost {
    pub fn echo() -> Self {
        MockPost {
            seen: Mutex::new(Vec::new()),
            behavior: MockPostBehavior::Echo,
        }
    }

    pub fn fixed(results: Vec<EntityMap>) -> Self {
        MockPost {
            seen: Mutex::new(Vec::new()),
            behavior: MockPostBehavior::Fixed(results),
        }
    }

    pub fn fail(error: PostError) -> Self {
        MockPost {
            seen: Mutex::new(Vec::new()),
            behavior: MockPostBehavior::Fail(error),
        }
    }

    pub fn probe_ports(reference: EntityMap) -> Self {
        MockPost {
            seen: Mutex::new(Vec::new()),
            behavior: MockPostBehavior::ProbePorts { reference },
        }
    }

    /// Every output item this handler has seen, in order.
    pub fn seen(&self) -> Vec<EntityMap> {
        self.seen.lock().unwrap().clone()
    }
}

impl PostHandler for MockPost {
    fn handle<'a>(
        &'a self,
        ports: &'a Ports<'a>,
        _cell: &'a EntityMap,
        kernel_descriptor: &'a EntityMap,
        item: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, PostError>> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(item.clone());
            match &self.behavior {
                MockPostBehavior::Echo => Ok(item.clone()),
                MockPostBehavior::Fixed(results) => {
                    let count = self.seen.lock().unwrap().len();
                    let index = (count - 1).min(results.len() - 1);
                    Ok(results[index].clone())
                }
                MockPostBehavior::Fail(error) => Err(error.clone()),
                MockPostBehavior::ProbePorts { reference } => {
                    // continuation, driven by the handler through the ports
                    let resolved = ports
                        .locator
                        .locate(reference)
                        .await
                        .map_err(|err| PostError::Failed(err.to_string()))?;
                    let args = entity_map! {};
                    let execution = ports
                        .kernel
                        .execute(&resolved, &args)
                        .await
                        .map_err(|err| PostError::Failed(err.to_string()))?;
                    let slug = execution
                        .descriptor
                        .get_str("slug")
                        .unwrap_or("")
                        .to_string();
                    let mut stream = execution.stream;
                    let mut continuation_items = 0i64;
                    while stream.next().await.is_some() {
                        continuation_items += 1;
                    }
                    Ok(entity_map! {
                        "item" => item.clone(),
                        "continuation_kernel" => slug,
                        "continuation_items" => continuation_items,
                        "kernel_descriptor" => kernel_descriptor.clone(),
                    })
                }
            }
        })
    }
}
