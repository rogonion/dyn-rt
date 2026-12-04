//! Domain suite for `src/domain/lineage.rs`: the pure scoring helper
//! `score_pattern` (kind-aware, tiered) and `ScoreFields` ordering — the
//! registry itself no longer scores; a LineageIndex port does (ADR 0004/0009).

use crate::common::{
    c_a_0, c_a_b, c_b_c, c_store_book_0_price, p_a_index0, p_a_wild, p_b_c, p_b_wild, p_desc_b,
    p_desc_book, p_desc_book_price, p_root, p_root_wild,
};
use dyn_rt_jsonpath::domain::{ScoreFields, score_pattern};
use dyn_rt_test_support::{TestReport, new_test_title};

struct ScoreProbe {
    no_match: bool,
    score: Option<(u8, usize, usize, usize)>,
    order: Vec<String>,
}

struct ScoreCase {
    test_title: Option<String>,
    run: fn() -> ScoreProbe,
    expected: ScoreProbe,
}

fn fields(score: ScoreFields) -> (u8, usize, usize, usize) {
    (
        score.tier,
        score.literals,
        score.wildcards,
        score.pattern_len,
    )
}

#[test]
fn score_pattern_cases() {
    let test_data: Vec<ScoreCase> = vec![
        ScoreCase {
            test_title: Some(
                "kind-aware: index pattern never matches a key, wildcard matches both".to_string(),
            ),
            run: || ScoreProbe {
                no_match: score_pattern(&p_a_index0(), &c_a_b()).is_none(),
                score: score_pattern(&p_a_wild(), &c_a_b()).map(fields),
                order: Vec::new(),
            },
            expected: ScoreProbe {
                no_match: true,
                score: Some((1, 2, 1, 3)),
                order: Vec::new(),
            },
        },
        ScoreCase {
            test_title: Some(
                "wildcard matches an index segment; index matches same index (exact tier)"
                    .to_string(),
            ),
            run: || {
                let wild_vs_index = score_pattern(&p_a_wild(), &c_a_0()).map(fields);
                let idx_vs_idx = score_pattern(&p_a_index0(), &c_a_0()).map(fields);
                ScoreProbe {
                    no_match: false,
                    score: wild_vs_index,
                    order: vec![format!("{idx_vs_idx:?}")],
                }
            },
            expected: ScoreProbe {
                no_match: false,
                score: Some((1, 2, 1, 3)),
                order: vec![format!("{:?}", Some((0, 3, 0, 3)))],
            },
        },
        ScoreCase {
            test_title: Some(
                "tiers: exact 0 < wildcard 1 < descent 2 < root-level 3 (least specific, not a \"default\")"
                    .to_string(),
            ),
            run: || ScoreProbe {
                no_match: false,
                score: score_pattern(&p_b_c(), &c_b_c()).map(fields),
                order: vec![
                    format!("{:?}", score_pattern(&p_b_c(), &c_b_c()).map(|s| s.tier)),
                    format!("{:?}", score_pattern(&p_b_wild(), &c_b_c()).map(|s| s.tier)),
                    format!("{:?}", score_pattern(&p_desc_b(), &c_b_c()).map(|s| s.tier)),
                    format!(
                        "{:?}",
                        score_pattern(&p_root_wild(), &c_b_c()).map(|s| s.tier)
                    ),
                    format!("{:?}", score_pattern(&p_root(), &c_b_c()).map(|s| s.tier)),
                ],
            },
            expected: ScoreProbe {
                no_match: false,
                score: Some((0, 3, 0, 3)),
                order: vec![
                    format!("{:?}", Some(0)),
                    format!("{:?}", Some(1)),
                    format!("{:?}", Some(2)),
                    format!("{:?}", Some(3)),
                    format!("{:?}", Some(3)),
                ],
            },
        },
        ScoreCase {
            test_title: Some(
                "descent patterns match by subsequence: $..book..price matches $.store.book[0].price (tier 2, more literals win within the tier)"
                    .to_string(),
            ),
            run: || ScoreProbe {
                no_match: score_pattern(&p_desc_book(), &c_a_b()).is_none(),
                score: score_pattern(&p_desc_book_price(), &c_store_book_0_price()).map(fields),
                order: vec![
                    format!(
                        "{:?}",
                        score_pattern(&p_desc_book(), &c_store_book_0_price()).map(fields)
                    ),
                    format!(
                        "{:?}",
                        score_pattern(&p_desc_book_price(), &c_store_book_0_price()).map(fields)
                    ),
                ],
            },
            expected: ScoreProbe {
                no_match: true,
                score: Some((2, 3, 0, 3)),
                order: vec![
                    format!("{:?}", Some((2, 2, 0, 2))),
                    format!("{:?}", Some((2, 3, 0, 3))),
                ],
            },
        },
        ScoreCase {
            test_title: Some(
                "ScoreFields ordering: tier first, then more literals, fewer wildcards, longer"
                    .to_string(),
            ),
            run: || {
                let mut scores = [
                    score_pattern(&p_root_wild(), &c_b_c()).unwrap(), // tier 3
                    score_pattern(&p_b_wild(), &c_b_c()).unwrap(),    // tier 1
                    score_pattern(&p_b_c(), &c_b_c()).unwrap(),       // tier 0
                    score_pattern(&p_desc_b(), &c_b_c()).unwrap(),    // tier 2
                ];
                scores.sort_by_key(|s| std::cmp::Reverse(*s));
                ScoreProbe {
                    no_match: false,
                    score: None,
                    order: scores.iter().map(|s| s.tier.to_string()).collect(),
                }
            },
            expected: ScoreProbe {
                no_match: false,
                score: None,
                order: vec!["0".into(), "1".into(), "2".into(), "3".into()],
            },
        },
    ];

    let mut report = TestReport::new(
        "score_pattern_cases",
        "Domain suite for src/domain/lineage.rs: score_pattern kind-awareness + tiers, ScoreFields ordering",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        let want = &case.expected;
        if probe.no_match != want.no_match {
            report.fail_case(format!(
                "no_match: expected {}, got {}",
                want.no_match, probe.no_match
            ));
        }
        if probe.score != want.score {
            report.fail_case(format!(
                "score: expected {:?}, got {:?}",
                want.score, probe.score
            ));
        }
        if probe.order != want.order {
            report.fail_case(format!(
                "order: expected {:?}, got {:?}",
                want.order, probe.order
            ));
        }
    }
    report.finish();
}
