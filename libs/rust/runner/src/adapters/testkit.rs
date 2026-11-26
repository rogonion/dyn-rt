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
    OutputStream, PostError, PostHandler,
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
// MockPost: records every item it sees. This is where "intelligent execution"
// lives in the fakes — e.g. `Continuation` wires its own locator+kernel into
// itself at construction and drives a whole follow-up execution (locate →
// execute → drain) per item, exactly like a real DAG-aware handler would.
// ---------------------------------------------------------------------------

pub enum MockPostBehavior {
    /// Just record the item.
    Record,
    /// Fail every item with this error.
    Fail(PostError),
    /// On every item, use the handler's OWN wired-in locator/kernel to run
    /// `reference` and record how many items that continuation streamed.
    Continuation {
        reference: EntityMap,
        locator: Box<MockLocator>,
        kernel: Box<MockKernel>,
    },
}

pub struct MockPost {
    seen: Mutex<Vec<EntityMap>>,
    notes: Mutex<Vec<String>>,
    behavior: MockPostBehavior,
}

impl MockPost {
    pub fn record() -> Self {
        MockPost {
            seen: Mutex::new(Vec::new()),
            notes: Mutex::new(Vec::new()),
            behavior: MockPostBehavior::Record,
        }
    }

    pub fn fail(error: PostError) -> Self {
        MockPost {
            seen: Mutex::new(Vec::new()),
            notes: Mutex::new(Vec::new()),
            behavior: MockPostBehavior::Fail(error),
        }
    }

    pub fn continuation(reference: EntityMap, locator: MockLocator, kernel: MockKernel) -> Self {
        MockPost {
            seen: Mutex::new(Vec::new()),
            notes: Mutex::new(Vec::new()),
            behavior: MockPostBehavior::Continuation {
                reference,
                locator: Box::new(locator),
                kernel: Box::new(kernel),
            },
        }
    }

    /// Every output item this handler has seen, in order.
    pub fn seen(&self) -> Vec<EntityMap> {
        self.seen.lock().unwrap().clone()
    }

    /// Free-form notes the handler recorded about its own bookkeeping.
    pub fn notes(&self) -> Vec<String> {
        self.notes.lock().unwrap().clone()
    }
}

impl PostHandler for MockPost {
    fn handle<'a>(&'a self, item: &'a EntityMap) -> BoxFuture<'a, Result<(), PostError>> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(item.clone());
            match &self.behavior {
                MockPostBehavior::Record => Ok(()),
                MockPostBehavior::Fail(error) => Err(error.clone()),
                MockPostBehavior::Continuation {
                    reference,
                    locator,
                    kernel,
                } => {
                    // continuation, driven by the handler through its own ports
                    let resolved = locator
                        .locate(reference)
                        .await
                        .map_err(|err| PostError::Failed(err.to_string()))?;
                    let args = entity_map! {};
                    let execution = kernel
                        .execute(&resolved, &args)
                        .await
                        .map_err(|err| PostError::Failed(err.to_string()))?;
                    let slug = execution
                        .descriptor
                        .get_str("slug")
                        .unwrap_or("")
                        .to_string();
                    let mut stream = execution.stream;
                    let mut items = 0i64;
                    while stream.next().await.is_some() {
                        items += 1;
                    }
                    self.notes
                        .lock()
                        .unwrap()
                        .push(format!("continuation kernel={slug} items={items}"));
                    Ok(())
                }
            }
        })
    }
}
