//! Shared case-table types for the path suites — old-3 style: each case
//! is a plain struct built by a constructor macro with an optional
//! `test_title`, and each suite is one `#[test]` looping a `yield_*_data()`
//! table (ADR 0004/0009). Included per test crate via `mod common;` (or
//! `#[path]` from the adapters crate root).
#![allow(dead_code, unused_macros, unused_imports)]

use dyn_rt_jsonpath::domain::{PathSegment, RecursiveDescentSegments};

/// Case for the three split steps: source path -> expected parts.
pub struct SplitCase {
    pub test_title: Option<String>,
    pub source: &'static str,
    pub expected: Vec<&'static str>,
}

macro_rules! split_case {
    ($source:literal, $($expected:literal),+ $(, test_title = $title:expr)?) => {
        SplitCase {
test_title: None $(.or(Some($title.to_string())))?,
            source: $source,
            expected: vec![
                $(
                    $expected,
                )+
            ],
        }
    };
}
pub(crate) use split_case;

/// Case for extract_segment: source token -> expected PathSegment.
pub struct ExtractCase {
    pub test_title: Option<String>,
    pub source: &'static str,
    pub expected: PathSegment,
}

macro_rules! extract_case {
    ($source:literal, $segment:expr $(, test_title = $title:expr)?) => {
        ExtractCase {
test_title: None $(.or(Some($title.to_string())))?,
            source: $source,
            expected: $segment,
        }
    };
}
pub(crate) use extract_case;

/// Case for parse_path: source path -> expected AST.
pub struct ParseCase {
    pub test_title: Option<String>,
    pub source: &'static str,
    pub expected: RecursiveDescentSegments,
}

macro_rules! parse_case {
    ($source:literal, $segments:expr $(, test_title = $title:expr)?) => {
        ParseCase {
test_title: None $(.or(Some($title.to_string())))?,
            source: $source,
            expected: $segments,
        }
    };
}
pub(crate) use parse_case;

/// Case for Display rendering: AST -> expected path string (round-trip).
pub struct RenderCase {
    pub test_title: Option<String>,
    pub segments: RecursiveDescentSegments,
    pub roundtrip: &'static str,
}

macro_rules! render_case {
    ($segments:expr, roundtrip = $roundtrip:literal $(, test_title = $title:expr)?) => {
        RenderCase {
test_title: None $(.or(Some($title.to_string())))?,
            segments: $segments,
            roundtrip: $roundtrip,
        }
    };
}
pub(crate) use render_case;

// ---------------------------------------------------------------------------
// Shared path-pattern fixtures for the registry/lineage suites (ADR 0009)
// ---------------------------------------------------------------------------

use dyn_rt_jsonpath::domain::PathPattern;
use dyn_rt_jsonpath::{
    json_path_index_selector_segment, json_path_key_selector_segment, json_path_root_segment,
    json_path_wildcard_segment, new_recursive_descent_segment, new_recursive_descent_segments,
};

pub fn pattern(segments: RecursiveDescentSegments) -> PathPattern {
    PathPattern::new(segments).expect("valid pattern")
}

pub fn p_root() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!())
    ))
}

pub fn p_root_wild() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!(), json_path_wildcard_segment!())
    ))
}

pub fn p_a() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a")
        )
    ))
}

pub fn p_a_b() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b")
        )
    ))
}

pub fn p_a_b_c() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

pub fn p_a_x() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("x")
        )
    ))
}

pub fn p_a_wild() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_wildcard_segment!()
        )
    ))
}

pub fn p_a_index0() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_index_selector_segment!(0)
        )
    ))
}

pub fn p_b_c() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

pub fn p_b_wild() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("b"),
            json_path_wildcard_segment!()
        )
    ))
}

/// `$..b` — recursive descent pattern.
pub fn p_desc_b() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!()),
        new_recursive_descent_segment!(json_path_key_selector_segment!("b"))
    ))
}

pub fn p_store_book() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("store"),
            json_path_key_selector_segment!("book")
        )
    ))
}

/// `$..book`
pub fn p_desc_book() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!()),
        new_recursive_descent_segment!(json_path_key_selector_segment!("book"))
    ))
}

/// `$..book..price`
pub fn p_desc_book_price() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!()),
        new_recursive_descent_segment!(json_path_key_selector_segment!("book")),
        new_recursive_descent_segment!(json_path_key_selector_segment!("price"))
    ))
}

pub fn c_a_b() -> RecursiveDescentSegments {
    new_recursive_descent_segments!(new_recursive_descent_segment!(
        json_path_root_segment!(),
        json_path_key_selector_segment!("a"),
        json_path_key_selector_segment!("b")
    ))
}

pub fn c_a_b_c() -> RecursiveDescentSegments {
    new_recursive_descent_segments!(new_recursive_descent_segment!(
        json_path_root_segment!(),
        json_path_key_selector_segment!("a"),
        json_path_key_selector_segment!("b"),
        json_path_key_selector_segment!("c")
    ))
}

pub fn c_a_0() -> RecursiveDescentSegments {
    new_recursive_descent_segments!(new_recursive_descent_segment!(
        json_path_root_segment!(),
        json_path_key_selector_segment!("a"),
        json_path_index_selector_segment!(0)
    ))
}

pub fn c_b_c() -> RecursiveDescentSegments {
    new_recursive_descent_segments!(new_recursive_descent_segment!(
        json_path_root_segment!(),
        json_path_key_selector_segment!("b"),
        json_path_key_selector_segment!("c")
    ))
}

/// `$.store.book[0].price`
pub fn c_store_book_0_price() -> RecursiveDescentSegments {
    new_recursive_descent_segments!(new_recursive_descent_segment!(
        json_path_root_segment!(),
        json_path_key_selector_segment!("store"),
        json_path_key_selector_segment!("book"),
        json_path_index_selector_segment!(0),
        json_path_key_selector_segment!("price")
    ))
}

pub fn p_a_z() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("z")
        )
    ))
}
