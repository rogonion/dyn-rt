//! Domain-layer suite for schema (ADR 0009): the port helpers in
//! `src/domain/ports.rs` — `entry_args`, `result_value`, the options builders
//! and `ValidationOutcome`.

#[path = "common/mod.rs"]
mod common;

use dyn_rt_path::RegexPathTokenizer;
use dyn_rt_path::application::parse_path;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_schema::domain::{
    ConvertOptions, ValidateOptions, ValidationOutcome, entry_args, result_value,
};
use dyn_rt_test_support::{TestReport, new_test_title};

struct DomainCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
}

macro_rules! domain_case {
    ($run:expr $(, test_title = $title:expr)?) => {
        DomainCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
        }
    };
}

fn path(source: &str) -> dyn_rt_path::domain::RecursiveDescentSegments {
    parse_path(&RegexPathTokenizer, source)
}

#[test]
fn domain_port_helper_cases() {
    let test_data: Vec<_> = vec![
        domain_case!(
            || {
                let args = entry_args(&path("$.a.b"), &box_reflect(42_i64));
                if args.get_str("path") != Some("$.a.b") {
                    return Err(format!("path arg wrong: {:?}", args.get_str("path")));
                }
                let value = args.get("value").ok_or("missing value arg")?;
                if value.reflect_scalar_i64() != Some(42) {
                    return Err(format!("value arg wrong: {:?}", value.reflect_scalar_i64()));
                }
                Ok("entry_args carries value + canonical path".to_string())
            },
            test_title = "entry_args embeds value and canonical path"
        ),
        domain_case!(
            || {
                let with_value = result_value(
                    entity_map! { "value" => box_reflect("x".to_string()), "extra" => box_reflect(1_i64) },
                );
                if with_value.reflect_scalar_string().as_deref() != Some("x") {
                    return Err("result_value should prefer the value prop".to_string());
                }
                let whole = result_value(entity_map! { "other" => box_reflect(7_i64) });
                let whole = whole
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()
                    .ok_or("result_value without value prop should return the whole entity")?;
                if whole.get_i64("other") != Some(7) {
                    return Err("whole-entity fallback wrong".to_string());
                }
                Ok("result_value prefers value prop, falls back to whole entity".to_string())
            },
            test_title = "result_value prefers the value prop, else the whole entity"
        ),
        domain_case!(
            || {
                let options = ConvertOptions::new().try_all(true).include_default(true);
                if !options.try_all || !options.include_default {
                    return Err("ConvertOptions builder did not set flags".to_string());
                }
                let options = ValidateOptions::new()
                    .all_matches(true)
                    .include_default(true);
                if !options.all_matches || !options.include_default {
                    return Err("ValidateOptions builder did not set flags".to_string());
                }
                let mut outcome = ValidationOutcome::default();
                if !outcome.valid() {
                    return Err("empty outcome should be valid".to_string());
                }
                outcome
                    .errors
                    .push(entity_map! { "error" => box_reflect("boom".to_string()) });
                if outcome.valid() {
                    return Err("outcome with an error should not be valid".to_string());
                }
                Ok("options builders + ValidationOutcome::valid behave".to_string())
            },
            test_title = "options builders set flags; ValidationOutcome::valid reflects errors"
        ),
    ];

    let mut report = TestReport::new(
        "domain_port_helper_cases",
        "Domain-layer suite for schema (ADR 0009): src/domain/ports.rs helpers.",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        match (case.run)() {
            Ok(_) => report.pass(title.clone()),
            Err(message) => report.fail_case(message),
        }
    }
    report.finish();
}
