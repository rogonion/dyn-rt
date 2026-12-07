//! Shared helpers for the manipulation suites (ADR 0009): the shared
//! fixtures from dyn-rt-test-support plus result renderers.
#![allow(dead_code, unused_imports)]

use std::any::TypeId;

use dyn_rt_reflect::Reflect;
pub use dyn_rt_test_support::fixtures::*;
use serde_json::Value;

/// Renders a reflected result for comparison: a JSON `Value` via Debug,
/// anything else via its scalar display form (strings quoted).
pub fn render(r: &dyn Reflect) -> String {
    if let Some(v) = r.reflect_as_any().downcast_ref::<Value>() {
        return format!("{v:?}");
    }
    render_scalar(r)
}

/// Renders a scalar-ish reflected value: bools/numbers bare, strings quoted.
pub fn render_scalar(r: &dyn Reflect) -> String {
    if let Some(b) = r.reflect_scalar_bool() {
        return format!("{b}");
    }
    if let Some(i) = r.reflect_scalar_i64() {
        return format!("{i}");
    }
    if let Some(f) = r.reflect_scalar_f64() {
        return format!("{f}");
    }
    if let Some(s) = r.reflect_scalar_string() {
        if r.reflect_as_any().type_id() == TypeId::of::<String>() {
            return format!("{s:?}");
        }
        return s;
    }
    r.reflect_type_name().to_string()
}

/// Renders via the concrete type's `Debug` when it downcasts, else falls back
/// to [`render`]. Use as `render_debug::<UserProfile>`.
pub fn render_debug<T: std::fmt::Debug + 'static>(r: &dyn Reflect) -> String {
    match r.reflect_as_any().downcast_ref::<T>() {
        Some(v) => format!("{v:?}"),
        None => render(r),
    }
}

/// Drive a future to completion with a no-op waker (std-only, same shape as
/// notebook-runtime's test `block_on`; the set futures never pend on IO).
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::pin::Pin;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn clone_raw(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    fn no_op(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone_raw, no_op, no_op, no_op);

    // SAFETY: the vtable functions never dereference the null data pointer.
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
