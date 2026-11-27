//! Domain-layer suite for path (ADR 0009): Display rendering of the AST,
//! built with the `json_path_*_segment!` / `new_recursive_descent_segment(s)!`
//! constructor macros so the table reads like the paths themselves.

mod common;

use common::{RenderCase, render_case};
use dyn_rt_path::domain::AccessStrategy;
use dyn_rt_path::{
    json_path_index_selector_segment, json_path_key_selector_segment, json_path_root_segment,
    json_path_slice_selector_segment, json_path_union_selector_segment, json_path_wildcard_segment,
    new_recursive_descent_segment, new_recursive_descent_segments,
};
use dyn_rt_test_support::{TestReport, new_test_title};

#[test]
fn ast_render_roundtrip() {
    let test_data = yield_render_data();
    let mut report = TestReport::new(
        "ast_render_roundtrip",
        "Domain-layer suite for path (ADR 0009): Display rendering of the AST,",
    );

    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let rendered = case.segments.to_string();
        if rendered != case.roundtrip {
            report.fail_case(format!("expected {:?}, got {:?}", case.roundtrip, rendered,));
        }
    }

    report.finish();
}

fn yield_render_data() -> Vec<RenderCase> {
    vec![
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("store"),
                json_path_key_selector_segment!("book"),
                json_path_index_selector_segment!(0),
                json_path_key_selector_segment!("title")
            )),
            roundtrip = "$.store.book[0].title",
            test_title = "standard dot and index path"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("store")
                ),
                new_recursive_descent_segment!(
                    json_path_key_selector_segment!("book"),
                    json_path_index_selector_segment!(0),
                    json_path_key_selector_segment!("title")
                )
            ),
            roundtrip = "$.store..book[0].title",
            test_title = "basic path with recursive descent"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(json_path_root_segment!()),
                new_recursive_descent_segment!(json_path_key_selector_segment!("store")),
                new_recursive_descent_segment!(json_path_key_selector_segment!("book")),
                new_recursive_descent_segment!(json_path_wildcard_segment!())
            ),
            roundtrip = "$..store..book..*",
            test_title = "multiple recursive descents ending in wildcard"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("a..b")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("c..d"))
            ),
            roundtrip = "$['a..b']..['c..d']",
            test_title = "string literals containing .. inside brackets"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("report-data")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("total.sum..()&^")),
                new_recursive_descent_segment!(
                    json_path_key_selector_segment!("store"),
                    json_path_key_selector_segment!("bicycle"),
                    json_path_key_selector_segment!("item-code")
                )
            ),
            roundtrip = "$['report-data']..['total.sum..()&^']..store.bicycle['item-code']",
            test_title = "complex symbols with .. inside bracket quotes"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("report-data")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("total.sum")),
                new_recursive_descent_segment!(
                    json_path_key_selector_segment!("store"),
                    json_path_key_selector_segment!("bicycle"),
                    json_path_key_selector_segment!("item-code")
                )
            ),
            roundtrip = "$['report-data']..['total.sum']..store.bicycle['item-code']",
            test_title = "multiple recursive descents with hyphenated keys"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("transactions"),
                json_path_slice_selector_segment!(1:5:2),
                json_path_key_selector_segment!("amount")
            )),
            roundtrip = "$.transactions[1:5:2].amount",
            test_title = "slice selector"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("transactions"),
                json_path_slice_selector_segment!(1:-5),
                json_path_key_selector_segment!("amount")
            )),
            roundtrip = "$.transactions[1:-5].amount",
            test_title = "slice selector with negative end"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("data"),
                json_path_key_selector_segment!("user"),
                json_path_key_selector_segment!("preferences"),
                json_path_union_selector_segment!(
                    AccessStrategy::Mixed,
                    json_path_key_selector_segment!("theme-settings"),
                    json_path_key_selector_segment!("font-size"),
                    json_path_index_selector_segment!(-3)
                )
            )),
            roundtrip = "$.data.user.preferences['theme-settings','font-size',-3]",
            test_title = "union selector with mixed member types"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_union_selector_segment!(
                    AccessStrategy::Positional,
                    json_path_index_selector_segment!(1),
                    json_path_index_selector_segment!(3),
                    json_path_index_selector_segment!(5)
                )
            )),
            roundtrip = "$[1,3,5]",
            test_title = "union of indices"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(json_path_root_segment!()),
                new_recursive_descent_segment!(
                    json_path_key_selector_segment!("1st_category"),
                    json_path_key_selector_segment!("name")
                )
            ),
            roundtrip = "$..['1st_category'].name",
            test_title = "recursive descent into bracketed numeric-leading key"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("products"),
                json_path_key_selector_segment!("item-details.."),
                json_path_key_selector_segment!("dimensions"),
                json_path_index_selector_segment!(0),
                json_path_key_selector_segment!("width"),
                json_path_key_selector_segment!("dimensions"),
                json_path_index_selector_segment!(-2),
                json_path_index_selector_segment!(3),
                json_path_key_selector_segment!("width")
            )),
            roundtrip = "$.products['item-details..'].dimensions[0].width.dimensions[-2][3].width",
            test_title = "dots inside property key plus chained array indices"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("user info"),
                json_path_key_selector_segment!("address.wind"),
                json_path_index_selector_segment!(1),
                json_path_key_selector_segment!("street")
            )),
            roundtrip = "$['user info']['address.wind'][1].street",
            test_title = "spaces and dots in quoted keys"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("data"),
                json_path_wildcard_segment!(),
                json_path_key_selector_segment!("price")
            )),
            roundtrip = "$.data.*.price",
            test_title = "wildcard member"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("store"),
                json_path_key_selector_segment!("bicycle"),
                json_path_key_selector_segment!("item-code")
            )),
            roundtrip = "$.store.bicycle['item-code']",
            test_title = "bracketed property key"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(json_path_root_segment!()),
                new_recursive_descent_segment!(json_path_key_selector_segment!("author"))
            ),
            roundtrip = "$..author",
            test_title = "single recursive descent"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("store\\'s..item")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("id"))
            ),
            roundtrip = "$['store\\'s..item']..id",
            test_title = "escaped single quote inside key containing .."
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("user\\\"name..data")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("title"))
            ),
            roundtrip = "$['user\\\"name..data']..title",
            test_title = "escaped double quote inside key containing .."
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("author"))
            ),
            roundtrip = "$['']..author",
            test_title = "empty bracketed string key"
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("title_\"main\"..part")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("id"))
            ),
            roundtrip = "$['title_\"main\"..part']..id",
            test_title = "double quotes inside single-quoted key with .."
        ),
        render_case!(
            new_recursive_descent_segments!(
                new_recursive_descent_segment!(
                    json_path_root_segment!(),
                    json_path_key_selector_segment!("report-data")
                ),
                new_recursive_descent_segment!(json_path_key_selector_segment!("total.sum"))
            ),
            roundtrip = "$['report-data']..['total.sum']",
            test_title = "two recursive descent groups with hyphenated keys (go/js variant)"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("transactions"),
                json_path_slice_selector_segment!(1:5:2),
                json_path_wildcard_segment!()
            )),
            roundtrip = "$.transactions[1:5:2].*",
            test_title = "slice followed by wildcard (js variant)"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("data"),
                json_path_key_selector_segment!("user"),
                json_path_key_selector_segment!("preferences"),
                json_path_union_selector_segment!(
                    AccessStrategy::Named,
                    json_path_key_selector_segment!("theme-settings"),
                    json_path_key_selector_segment!("font-size")
                )
            )),
            roundtrip = "$.data.user.preferences['theme-settings','font-size']",
            test_title = "union of two named keys (go/js variant)"
        ),
        render_case!(
            new_recursive_descent_segments!(new_recursive_descent_segment!(
                json_path_root_segment!(),
                json_path_key_selector_segment!("products"),
                json_path_key_selector_segment!("item-details"),
                json_path_key_selector_segment!("dimensions"),
                json_path_index_selector_segment!(0),
                json_path_key_selector_segment!("width")
            )),
            roundtrip = "$.products['item-details'].dimensions[0].width",
            test_title = "hyphenated key without inner dots (go/js variant)"
        ),
    ]
}

// ---------------------------------------------------------------------------
// PathRegistry: set/get/modes, canonical paths, kind-aware matching, relations,
// configured find (domain suite, ADR 0004/0009)
// ---------------------------------------------------------------------------

use dyn_rt_path::domain::{Direction, FindConfig, PathPattern, PathRegistry, SetMode, match_score};

fn pattern(segments: dyn_rt_path::domain::RecursiveDescentSegments) -> PathPattern {
    PathPattern::new(segments).expect("valid pattern")
}

fn p_root() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!())
    ))
}

fn p_a() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a")
        )
    ))
}

fn p_a_b() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b")
        )
    ))
}

fn p_a_b_c() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

fn p_a_x() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("x")
        )
    ))
}

fn p_a_wild() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_wildcard_segment!()
        )
    ))
}

fn p_a_index0() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_index_selector_segment!(0)
        )
    ))
}

fn concrete(
    segments: dyn_rt_path::domain::RecursiveDescentSegments,
) -> dyn_rt_path::domain::RecursiveDescentSegments {
    segments
}

fn c_a_b() -> dyn_rt_path::domain::RecursiveDescentSegments {
    concrete(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b")
        )
    ))
}

fn c_a_b_c() -> dyn_rt_path::domain::RecursiveDescentSegments {
    concrete(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

fn c_a_0() -> dyn_rt_path::domain::RecursiveDescentSegments {
    concrete(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_index_selector_segment!(0)
        )
    ))
}

/// The standard fixture registry: $, $.a, $.a.b, $.a.b.c, $.a.x (insertion order).
fn fixture_registry() -> PathRegistry<i32> {
    let mut registry = PathRegistry::new();
    registry
        .set("root", p_root(), 0, SetMode::FailIfExists)
        .unwrap();
    registry.set("a", p_a(), 1, SetMode::FailIfExists).unwrap();
    registry
        .set("ab", p_a_b(), 2, SetMode::FailIfExists)
        .unwrap();
    registry
        .set("abc", p_a_b_c(), 3, SetMode::FailIfExists)
        .unwrap();
    registry
        .set("ax", p_a_x(), 4, SetMode::FailIfExists)
        .unwrap();
    registry
}

type ScoreTuple = (usize, usize, usize);

struct RegistryProbe {
    error: Option<String>,
    names: Vec<String>,
    value: Option<i32>,
    matched: Vec<String>,
    found: Vec<String>,
    down: Vec<String>,
    both: Vec<String>,
    ancestors: Vec<String>,
    descendants: Vec<String>,
    parent: Option<String>,
    children: Vec<String>,
    relatives: Vec<String>,
    score: Option<ScoreTuple>,
    extra: (Option<ScoreTuple>, Option<ScoreTuple>),
    no_match: bool,
}

impl RegistryProbe {
    fn empty() -> Self {
        RegistryProbe {
            error: None,
            names: Vec::new(),
            value: None,
            matched: Vec::new(),
            found: Vec::new(),
            down: Vec::new(),
            both: Vec::new(),
            ancestors: Vec::new(),
            descendants: Vec::new(),
            parent: None,
            children: Vec::new(),
            relatives: Vec::new(),
            score: None,
            extra: (None, None),
            no_match: false,
        }
    }
}

struct RegistryCase {
    test_title: Option<String>,
    run: fn() -> RegistryProbe,
    expected: RegistryProbe,
}

#[test]
fn path_registry_cases() {
    let test_data: Vec<RegistryCase> = vec![
        RegistryCase {
            test_title: Some("set/get roundtrip keeps insertion order".to_string()),
            run: || {
                let registry = fixture_registry();
                RegistryProbe {
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    value: registry.get("ab").map(|e| e.value),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into(), "ax".into()],
                value: Some(2),
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("FailIfExists on a duplicate name errors; Override replaces in place".to_string()),
            run: || {
                let mut registry = fixture_registry();
                let fail = registry.set("ab", p_a_b(), 99, SetMode::FailIfExists);
                let over = registry.set("ab", p_a_b(), 99, SetMode::Override);
                RegistryProbe {
                    error: fail.err().map(|e| e.to_string()),
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    value: over.ok().and(registry.get("ab").map(|e| e.value)),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                error: Some("path registry entry already exists: ab".to_string()),
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into(), "ax".into()],
                value: Some(99),
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("a canonical path owned by another name is always an error".to_string()),
            run: || {
                let mut registry = fixture_registry();
                let outcome = registry.set("alias", p_a_b(), 9, SetMode::Override);
                RegistryProbe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                error: Some(
                    "path registry entry already exists: canonical path $.a.b is already registered as \"ab\""
                        .to_string(),
                ),
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("kind-aware match: index pattern never matches a key, wildcard matches both".to_string()),
            run: || {
                let idx_vs_key = match_score(&p_a_index0(), &c_a_b());
                let wild_vs_key = match_score(&p_a_wild(), &c_a_b());
                let wild_vs_index = match_score(&p_a_wild(), &c_a_0());
                let idx_vs_idx = match_score(&p_a_index0(), &c_a_0());
                RegistryProbe {
                    no_match: idx_vs_key.is_none(),
                    score: wild_vs_key.map(|s| (s.literals, s.wildcards, s.pattern_len)),
                    extra: (
                        wild_vs_index.map(|s| (s.literals, s.wildcards, s.pattern_len)),
                        idx_vs_idx.map(|s| (s.literals, s.wildcards, s.pattern_len)),
                    ),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                no_match: true,
                score: Some((2, 1, 3)),
                extra: (Some((2, 1, 3)), Some((3, 0, 3))),
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("matching() returns entries best-score-first (literal > wildcard > shorter)".to_string()),
            run: || {
                let mut registry = fixture_registry();
                registry.set("awild", p_a_wild(), 5, SetMode::FailIfExists).unwrap();
                let hits = registry.matching(&c_a_b_c());
                RegistryProbe {
                    matched: hits.iter().map(|(e, _)| e.name.clone()).collect(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                matched: vec!["abc".into(), "ab".into(), "a".into(), "awild".into(), "root".into()],
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("relations: ancestors/descendants/parent/children/relatives".to_string()),
            run: || {
                let registry = fixture_registry();
                RegistryProbe {
                    ancestors: registry.ancestors(&p_a_b_c()).iter().map(|e| e.name.clone()).collect(),
                    descendants: registry.descendants(&p_a()).iter().map(|e| e.name.clone()).collect(),
                    parent: registry.parent(&p_a_b_c()).map(|e| e.name.clone()),
                    children: registry.children(&p_a()).iter().map(|e| e.name.clone()).collect(),
                    relatives: registry.relatives(&p_a_b()).iter().map(|e| e.name.clone()).collect(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                ancestors: vec!["root".into(), "a".into(), "ab".into()],
                descendants: vec!["ab".into(), "abc".into(), "ax".into()],
                parent: Some("ab".into()),
                children: vec!["ab".into(), "ax".into()],
                relatives: vec!["ax".into()],
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("find with direction/max_depth/include_self config".to_string()),
            run: || {
                let registry = fixture_registry();
                let up = registry.find(&p_a_b(), &FindConfig::new(Direction::Up));
                let down_no_self = registry
                    .find(&p_a(), &FindConfig::new(Direction::Down).include_self(false));
                let both_near = registry.find(
                    &p_a_b(),
                    &FindConfig::new(Direction::Both).include_self(true).max_depth(1),
                );
                RegistryProbe {
                    found: up.iter().map(|e| e.name.clone()).collect(),
                    down: down_no_self.iter().map(|e| e.name.clone()).collect(),
                    both: both_near.iter().map(|e| e.name.clone()).collect(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                found: vec!["root".into(), "a".into(), "ab".into()],
                down: vec!["ab".into(), "abc".into(), "ax".into()],
                both: vec!["a".into(), "ab".into(), "abc".into()],
                ..RegistryProbe::empty()
            },
        },
    ];

    let mut report = TestReport::new(
        "path_registry_cases",
        "Domain suite for src/domain.rs PathRegistry: set/modes, canonical paths, kind-aware match_score/matching, relations, find config",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        let want = &case.expected;
        if probe.error != want.error {
            report.fail_case(format!(
                "error: expected {:?}, got {:?}",
                want.error, probe.error
            ));
        }
        if probe.names != want.names {
            report.fail_case(format!(
                "names: expected {:?}, got {:?}",
                want.names, probe.names
            ));
        }
        if probe.value != want.value {
            report.fail_case(format!(
                "value: expected {:?}, got {:?}",
                want.value, probe.value
            ));
        }
        if probe.matched != want.matched {
            report.fail_case(format!(
                "matched: expected {:?}, got {:?}",
                want.matched, probe.matched
            ));
        }
        if probe.found != want.found {
            report.fail_case(format!(
                "found: expected {:?}, got {:?}",
                want.found, probe.found
            ));
        }
        if probe.ancestors != want.ancestors {
            report.fail_case(format!(
                "ancestors: expected {:?}, got {:?}",
                want.ancestors, probe.ancestors
            ));
        }
        if probe.descendants != want.descendants {
            report.fail_case(format!(
                "descendants: expected {:?}, got {:?}",
                want.descendants, probe.descendants
            ));
        }
        if probe.parent != want.parent {
            report.fail_case(format!(
                "parent: expected {:?}, got {:?}",
                want.parent, probe.parent
            ));
        }
        if probe.children != want.children {
            report.fail_case(format!(
                "children: expected {:?}, got {:?}",
                want.children, probe.children
            ));
        }
        if probe.relatives != want.relatives {
            report.fail_case(format!(
                "relatives: expected {:?}, got {:?}",
                want.relatives, probe.relatives
            ));
        }
        if probe.score != want.score {
            report.fail_case(format!(
                "score: expected {:?}, got {:?}",
                want.score, probe.score
            ));
        }
        if probe.no_match != want.no_match {
            report.fail_case(format!(
                "no_match: expected {}, got {}",
                want.no_match, probe.no_match
            ));
        }
        if probe.extra != want.extra {
            report.fail_case(format!(
                "extra: expected {:?}, got {:?}",
                want.extra, probe.extra
            ));
        }
        if probe.down != want.down {
            report.fail_case(format!(
                "down: expected {:?}, got {:?}",
                want.down, probe.down
            ));
        }
        if probe.both != want.both {
            report.fail_case(format!(
                "both: expected {:?}, got {:?}",
                want.both, probe.both
            ));
        }
    }
    report.finish();
}
