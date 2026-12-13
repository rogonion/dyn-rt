#![allow(dead_code)] // shared helpers: not every suite uses every helper
//! Shared helpers for the validator test suites (ADR 0009).

use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};
use dyn_rt_manipulation::adapters::get_str;
use dyn_rt_manipulation_kernel::domain::current_doc;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_validator::domain::CURRENT_PATH_CTX_KEY;

/// Registers `is_positive` on the registry: reads the current path from ctx,
/// gets the value from the manipulation doc, returns `value > 0` as a bool.
pub fn register_is_positive(registry: &dyn FnRegistry) {
    register_fn(
        registry,
        "is_positive",
        |_args: &EntityMap, ctx: &FnContext| {
            let path = ctx
                .get(CURRENT_PATH_CTX_KEY)
                .and_then(|v| v.reflect_scalar_string())
                .unwrap_or_default();
            let doc = current_doc(ctx);
            let matches = get_str(&*doc, &path).expect("get_str");
            let value = matches
                .first()
                .and_then(|v| v.reflect_scalar_i64())
                .unwrap_or(0);
            Ok(box_reflect(value > 0))
        },
    );
}

/// A nested doc: {"a": 1, "b": {"c": "x", "d": [10, 20]}}.
pub fn nested_doc() -> EntityMap {
    entity_map! {
        "a" => 1i64,
        "b" => entity_map! {
            "c" => "x".to_string(),
            "d" => vec![box_reflect(10i64), box_reflect(20i64)],
        },
    }
}

/// A prices doc: {"items": [{"price": 5}, {"price": -1}]}.
pub fn prices_doc(prices: &[i64]) -> EntityMap {
    entity_map! {
        "items" => prices
            .iter()
            .map(|p| box_reflect(entity_map! { "price" => *p }) as Box<dyn Reflect>)
            .collect::<Vec<_>>(),
    }
}
