//! Data-driven suite for src/domain/ip.rs (ADR 0004/0009): Ipv4Address and
//! Ipv6Address parse + canonical render (RFC 4291 section 2.2, RFC 6874 zone).

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::domain::{Ipv4Address, Ipv6Address, is_valid_ipv4};

#[test]
fn ipv4_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        ("192.168.0.1", "ok:192.168.0.1"),
        ("255.255.255.255", "ok:255.255.255.255"),
        ("0.0.0.0", "ok:0.0.0.0"),
        ("256.1.1.1", "err"), // dec-octet out of range
        ("01.2.3.4", "err"),  // leading zero not allowed
        ("1.2.3", "err"),
        ("1.2.3.4.5", "err"),
        ("1.2.3.a", "err"),
    ];
    let mut report = TestReport::new(
        "ipv4_cases",
        "uri domain ip: is_valid_ipv4 + Ipv4Address parse/render (dec-octet rules) (src/domain/ip.rs)",
    );
    for (input, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("ipv4 {input:?}"))));
        let got = match Ipv4Address::parse(input) {
            Some(ip) => format!("ok:{}", ip.to_uri_string()),
            None => "err".to_string(),
        };
        if got != *expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
        // the validator agrees with the parser
        if is_valid_ipv4(input) != Ipv4Address::parse(input).is_some() {
            report.fail_case("is_valid_ipv4 and Ipv4Address::parse disagree".to_string());
        }
    }
    report.finish();
}

#[test]
fn ipv6_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        ("::", "ok:::"),
        ("::1", "ok:::1"),
        ("1::", "ok:1::"),
        ("1::2", "ok:1::2"),
        ("1:2:3:4:5:6:7:8", "ok:1:2:3:4:5:6:7:8"),
        ("1:2:3:4:5:6:7:8:9", "err"), // too many groups
        (":::", "err"),
        (":1:2", "err"),                                   // leading ':' without "::"
        ("1:2:", "err"),                                   // trailing ':' without "::"
        ("12345::", "err"),                                // hextet too long
        ("1:2:3:4:5:6:1.2.3.4", "ok:1:2:3:4:5:6:102:304"), // IPv4 tail counts as 2
        ("::ffff:192.168.0.1", "ok:::ffff:c0a8:1"),
        ("1:2:3:4:5:6:7:1.2.3.4", "err"), // 7 hextets + ipv4 = 9
        ("fe80::1%25eth0", "ok:fe80::1%25eth0"), // RFC 6874 zone id
        ("fe80::1%25", "err"),            // empty zone id
        ("1::2::3", "err"),               // two "::"
        ("0:0:0:0:0:0:0:0", "ok:::"),     // canonicalizes to "::"
        ("0:1:0:1:0:1:0:1", "ok:0:1:0:1:0:1:0:1"), // single zero fields not compressed
        ("1:0:0:2:0:0:3:4", "ok:1::2:0:0:3:4"), // tie between equal runs: the FIRST compresses
        ("1:0:0:2:0:0:0:4", "ok:1:0:0:2::4"), // longest run wins
    ];
    let mut report = TestReport::new(
        "ipv6_cases",
        "uri domain ip: Ipv6Address::parse + canonical compressed render (RFC 4291 + RFC 6874 zone) (src/domain/ip.rs)",
    );
    for (input, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("ipv6 {input:?}"))));
        let got = match Ipv6Address::parse(input) {
            Some(ip) => format!("ok:{}", ip.to_uri_string()),
            None => "err".to_string(),
        };
        if got != *expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}
