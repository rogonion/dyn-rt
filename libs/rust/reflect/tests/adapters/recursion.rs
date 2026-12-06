//! Data-driven suite for `reflect_clone` RECURSION across the adapter impls
//! (ADR 0004/0009): src/adapters/built_in/{sequence,map,indirection,r#enum,...}.rs
//! and the derive clone bodies. Every container/indirection clones its
//! children through the child's OWN `reflect_clone` (via `cloned_t`), exactly
//! mirroring how `stable_string` recurses through `reflect_stable_string`.
//!
//! The `Tagged` leaf below overrides `reflect_clone` to stamp `#cloned` into
//! its label, so a clone's rendering differs from the original's ONLY where
//! the child method was actually dispatched — proving the recursion path.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Mutex;

use dyn_rt_reflect::{
    Reflect, ReflectError, ReflectKind, ReflectRef, ReflectRefMut, ReflectStruct, box_reflect,
    entity_map,
};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A leaf type whose `reflect_clone`/`reflect_stable_string` overrides stamp
/// the clone/render, so tests can see exactly where method dispatch happened.
#[derive(Clone)]
struct Tagged {
    label: String,
}

impl Reflect for Tagged {
    fn reflect_type_name(&self) -> &'static str {
        "Tagged"
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Unknown
    }

    fn reflect_stable_string(&self) -> String {
        format!("TAG({})", self.label)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Unknown(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Unknown(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(Tagged {
            label: format!("{}#cloned", self.label),
        })
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<Tagged>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: "Tagged".to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        self.label = source.label.clone();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

/// A derived struct holding an overridden leaf — the derive's clone body
/// clones fields via `field.reflect_clone()`.
#[derive(ReflectStruct, Clone)]
struct Holder {
    inner: Tagged,
}

fn tagged(label: &str) -> Tagged {
    Tagged {
        label: label.to_string(),
    }
}

struct CloneRecursionCase {
    test_title: Option<String>,
    value: Box<dyn Reflect>,
    /// Render of the original BEFORE cloning — must be unchanged after.
    original_render: String,
    /// Render of the clone — `#cloned` stamps appear only where the child's
    /// own `reflect_clone` was dispatched.
    clone_render: String,
}

macro_rules! clone_recursion_case {
    ($value:expr, $original:expr, $cloned:expr $(, test_title = $title:expr)?) => {
        CloneRecursionCase {
            test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            original_render: $original.to_string(),
            clone_render: $cloned.to_string(),
        }
    };
}

#[test]
fn reflect_clone_recursion_cases() {
    let test_data: Vec<_> = vec![
        clone_recursion_case!(
            box_reflect(vec![tagged("a"), tagged("b")]),
            "[TAG(a)|TAG(b)]",
            "[TAG(a#cloned)|TAG(b#cloned)]",
            test_title = "Vec clones each element via the element's own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(Box::new(tagged("b"))),
            "TAG(b)",
            "TAG(b#cloned)",
            test_title = "Box indirection clones via the inner value's own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(Some(tagged("o"))),
            "TAG(o)",
            "TAG(o#cloned)",
            test_title = "Option::Some clones the payload via its own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect({
                let mut map = BTreeMap::new();
                map.insert("k".to_string(), tagged("m"));
                map
            }),
            "{k:TAG(m)}",
            "{k:TAG(m#cloned)}",
            test_title = "BTreeMap clones values via their own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(entity_map! { "k" => tagged("e") }),
            "{k:TAG(e)}",
            "{k:TAG(e#cloned)}",
            test_title = "EntityMap clones each entry value via reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(Mutex::new(tagged("x"))),
            "TAG(x)",
            "TAG(x#cloned)",
            test_title = "Mutex clones the guarded inner value via its own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(RefCell::new(tagged("r"))),
            "TAG(r)",
            "TAG(r#cloned)",
            test_title = "RefCell clones the borrowed inner value via its own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(Holder { inner: tagged("h") }),
            format!("{}#{{inner:TAG(h)}}", std::any::type_name::<Holder>()),
            format!(
                "{}#{{inner:TAG(h#cloned)}}",
                std::any::type_name::<Holder>()
            ),
            test_title = "derived struct clones fields via field.reflect_clone()"
        ),
        clone_recursion_case!(
            box_reflect(vec![vec![tagged("d")]]),
            "[[TAG(d)]]",
            "[[TAG(d#cloned)]]",
            test_title = "nesting dispatches at every level"
        ),
        clone_recursion_case!(
            box_reflect(Rc::new(tagged("rc"))),
            "TAG(rc)",
            "TAG(rc)",
            test_title = "Rc shares the pointer by design (no deep clone of the inner)"
        ),
        clone_recursion_case!(
            box_reflect(vec![box_reflect(tagged("v1")), box_reflect(1i64)]),
            "[TAG(v1)|1]",
            "[TAG(v1#cloned)|1]",
            test_title =
                "Vec<Box<dyn Reflect>> clones each boxed element via its own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(Box::new(box_reflect(tagged("bb")))),
            "TAG(bb)",
            "TAG(bb#cloned)",
            test_title = "Box<Box<dyn Reflect>> re-wraps the cloned inner box"
        ),
        clone_recursion_case!(
            box_reflect(Some(box_reflect(tagged("ob")))),
            "TAG(ob)",
            "TAG(ob#cloned)",
            test_title =
                "Option<Box<dyn Reflect>> clones the boxed payload via its own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect({
                let mut map = HashMap::new();
                map.insert("k".to_string(), box_reflect(tagged("hm")));
                map
            }),
            "{k:TAG(hm)}",
            "{k:TAG(hm#cloned)}",
            test_title =
                "HashMap<String, Box<dyn Reflect>> clones boxed values via their own reflect_clone"
        ),
        clone_recursion_case!(
            box_reflect(RefCell::new(box_reflect(tagged("cb")))),
            "TAG(cb)",
            "TAG(cb#cloned)",
            test_title = "RefCell<Box<dyn Reflect>> clones the boxed inner value"
        ),
    ];

    let mut report = TestReport::new(
        "reflect_clone_recursion_cases",
        "reflect_clone recursion through child methods across src/adapters/built_in/*",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let before = case.value.reflect_stable_string();
        // catch_unwind: a panicking clone is reported as this case's failure
        // instead of aborting the whole suite (ADR 0004 failure collection)
        let cloned = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            case.value.reflect_clone()
        })) {
            Ok(cloned) => cloned,
            Err(_) => {
                report.fail_case("reflect_clone panicked".to_string());
                continue;
            }
        };
        let got_clone = cloned.reflect_stable_string();
        let after = case.value.reflect_stable_string();
        if before != case.original_render {
            report.fail_case(format!(
                "original render before clone: expected {:?}, got {before:?}",
                case.original_render
            ));
        } else if got_clone != case.clone_render {
            report.fail_case(format!(
                "clone render: expected {:?}, got {got_clone:?}",
                case.clone_render
            ));
        } else if after != case.original_render {
            report.fail_case(format!(
                "cloning mutated the original: before {before:?}, after {after:?}"
            ));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}

// Inline test (ADR 0004 tier 3 — not a datum: proves pointer identity, which
// the render-based table cannot): cloning an Rc shares the allocation.
#[test]
fn rc_clone_shares_the_pointer() {
    let rc = Rc::new(tagged("shared"));
    let reflected: Box<dyn Reflect> = box_reflect(rc.clone());
    let cloned = reflected.reflect_clone();
    let cloned_rc = cloned
        .reflect_as_any()
        .downcast_ref::<Rc<Tagged>>()
        .expect("clone of Rc<Tagged> is an Rc<Tagged>");
    assert!(Rc::ptr_eq(&rc, cloned_rc));
}
