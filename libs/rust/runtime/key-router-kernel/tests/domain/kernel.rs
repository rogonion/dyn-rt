//! Data-driven suite for src/domain/kernel.rs (ADR 0004/0009): the op URI
//! consts, the hashable LookupKey (Hash/Eq via reflect_stable_string), and the
//! ResolvedDirective model.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use dyn_rt_key_router_kernel::domain::kernel::{
    HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, KERNEL_AUTHORITY, LOOKUP_URI, LookupKey,
    ResolvedDirective,
};
use dyn_rt_reflect::box_reflect;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

struct Case {
    test_title: Option<String>,
    run: Box<dyn Fn() -> Pin<Box<dyn Future<Output = String>>>>,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: Box::new(|| Box::pin($run)),
            expected: $expected,
        }
    };
}

fn hash_of(key: &LookupKey) -> u64 {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}

#[tokio::test]
async fn domain_kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                format!("{KERNEL_AUTHORITY}|{LOOKUP_URI}|{HASHMAP_PROCESSOR}|{JSONPATH_PROCESSOR}")
            },
            "key-router-kernel|dynrt://key-router-kernel/lookup|hashmap|jsonpath",
            test_title = "op URI + processor type consts"
        ),
        case!(
            async {
                {
                    let d = ResolvedDirective::new(
                        "toml",
                        "dynrt://fn-kernel/invoke",
                        "fn_name = \"add\"\n",
                    );
                    format!("{}|{}|{}|{}", d.format, d.uri, d.info(), d.body)
                }
            },
            "toml|dynrt://fn-kernel/invoke|toml dynrt://fn-kernel/invoke|fn_name = \"add\"\n",
            test_title = "ResolvedDirective::new keeps parts; info() is the fence info string"
        ),
        case!(
            async {
                {
                    // LookupKey: value equality + hash via stable string, any value kind
                    let a = LookupKey::new(42i64);
                    let b = LookupKey::new(42i64);
                    let c = LookupKey::new(43i64);
                    let t = LookupKey::new(true);
                    let s = LookupKey::new("42".to_string());
                    format!(
                        "{}|{}|{}|{}|{}",
                        a == b,
                        a == c,
                        hash_of(&a) == hash_of(&b),
                        a == t,
                        a == s // number 42 != string "42" (different stable strings)
                    )
                }
            },
            "true|false|true|false|false",
            test_title = "LookupKey: Hash/Eq by canonical stable string — 42 == 42, 42 != 43, 42 != true, 42 != \"42\""
        ),
        case!(
            async {
                {
                    // sequences are NOT hashable keys: from_reflect rejects them
                    let seq = box_reflect(vec![box_reflect(1i64), box_reflect("x".to_string())]);
                    let err = LookupKey::from_reflect(seq).unwrap_err();
                    format!(
                        "{}",
                        err.to_string()
                            .starts_with("registry error: lookup key type")
                    )
                }
            },
            "true",
            test_title = "LookupKey::from_reflect rejects a sequence key (not Hash+Eq)"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_domain_kernel_cases",
        "key-router-kernel domain: op URIs + LookupKey + ResolvedDirective (src/domain/kernel.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)().await;
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
