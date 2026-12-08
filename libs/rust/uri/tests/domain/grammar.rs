//! Data-driven suite for src/domain/grammar.rs (ADR 0004/0009): the RFC 3986
//! grammar validators (scheme, userinfo, reg-name, port, segment,
//! segment-nz-nc, query/fragment, hextet, IPvFuture, zone-id) and the
//! pct-encoded check.

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::domain::{
    has_only_valid_pct, is_valid_hextet, is_valid_ipv_future, is_valid_port,
    is_valid_query_or_fragment, is_valid_reg_name, is_valid_scheme, is_valid_segment,
    is_valid_segment_nz_nc, is_valid_userinfo, is_valid_zone_id,
};

#[test]
fn scheme_cases() {
    let test_data: Vec<(&'static str, bool)> = vec![
        ("a", true),
        ("dynrt", true),
        ("a+b-c.9", true),
        ("http", true),
        ("1a", false),
        ("a b", false),
        ("", false),
        ("a:", false), // the colon is not part of the scheme itself
    ];
    let mut report = TestReport::new(
        "scheme_cases",
        "uri domain grammar: is_valid_scheme — ALPHA *( ALPHA / DIGIT / + / - / . ) (src/domain/grammar.rs)",
    );
    for (input, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("scheme {input:?}"))));
        let got = is_valid_scheme(input).to_string();
        if got != expected.to_string() {
            report.fail_case(format!("expected {expected}, got {got}"));
        }
    }
    report.finish();
}

#[test]
fn component_validator_cases() {
    let test_data: Vec<(&'static str, &'static str, bool)> = vec![
        // userinfo = *( unreserved / pct-encoded / sub-delims / ":" )
        ("user", "userinfo", true),
        ("a:b@c", "userinfo", false), // raw '@' is not allowed in userinfo
        ("a%41b", "userinfo", true),
        ("a%4", "userinfo", false),
        // reg-name = *( unreserved / pct-encoded / sub-delims ) — empty allowed
        ("", "reg-name", true),
        ("md-router-kernel", "reg-name", true),
        ("example.com", "reg-name", true),
        ("a b", "reg-name", false),
        ("a%20b", "reg-name", true),
        ("%zz", "reg-name", false),
        // port = *DIGIT
        ("", "port", true),
        ("8080", "port", true),
        ("8a", "port", false),
        // segment = *pchar (':' and '@' allowed)
        ("", "segment", true),
        ("a:b@c", "segment", true),
        ("a b", "segment", false),
        // segment-nz-nc: non-empty, no ':'
        ("a", "segment-nz-nc", true),
        ("a:b", "segment-nz-nc", false),
        ("", "segment-nz-nc", false),
        // query / fragment = *( pchar / "/" / "?" )
        ("a/b?c=d", "query-or-fragment", true),
        ("a b", "query-or-fragment", false),
        // hextet = 1*4HEXDIG
        ("ffff", "hextet", true),
        ("12345", "hextet", false),
        ("g1", "hextet", false),
        // IPvFuture = "v" 1*HEXDIG "." 1*( unreserved / sub-delims / ":" )
        ("v1.a:b", "ipvfuture", true),
        ("vF.9", "ipvfuture", true),
        ("v1.", "ipvfuture", false),
        ("v.a", "ipvfuture", false),
        ("1.a", "ipvfuture", false),
        // ZoneID (after %25) = 1*( unreserved / pct-encoded )
        ("eth0", "zone-id", true),
        ("a%20b", "zone-id", true),
        ("a b", "zone-id", false),
    ];
    let mut report = TestReport::new(
        "component_validator_cases",
        "uri domain grammar: userinfo / reg-name / port / segment / segment-nz-nc / query / hextet / ipvfuture / zone-id validators (src/domain/grammar.rs)",
    );
    for (input, component, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("{component} {input:?}"))));
        let got = match *component {
            "userinfo" => is_valid_userinfo(input),
            "reg-name" => is_valid_reg_name(input),
            "port" => is_valid_port(input),
            "segment" => is_valid_segment(input),
            "segment-nz-nc" => is_valid_segment_nz_nc(input),
            "query-or-fragment" => is_valid_query_or_fragment(input),
            "hextet" => is_valid_hextet(input),
            "ipvfuture" => is_valid_ipv_future(input),
            "zone-id" => is_valid_zone_id(input),
            other => panic!("unknown component {other}"),
        };
        if got != *expected {
            report.fail_case(format!("expected {expected}, got {got}"));
        }
    }
    report.finish();
}

#[test]
fn pct_cases() {
    let test_data: Vec<(&'static str, bool)> = vec![
        ("a%20b", true),
        ("%41", true),
        ("%af", true),
        ("a%2", false),
        ("%zz", false),
        ("%%20", false),
        ("%", false),
        ("no-pct", true),
        ("%252", true), // %25 followed by '2'
    ];
    let mut report = TestReport::new(
        "pct_cases",
        "uri domain grammar: has_only_valid_pct — every '%' starts a %HH triple (src/domain/grammar.rs)",
    );
    for (input, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("pct {input:?}"))));
        let got = has_only_valid_pct(input);
        if got != *expected {
            report.fail_case(format!("expected {expected}, got {got}"));
        }
    }
    report.finish();
}
