//! Data-driven suite for src/domain/authority.rs (ADR 0004/0009): Host /
//! Authority tree renderers.

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::domain::{Authority, Host, IpLiteral, Ipv6Address};

struct Case {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn authority_render_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || Authority {
                userinfo: Some("user".to_string()),
                host: Host::RegName("example.com".to_string()),
                port: Some("8080".to_string()),
            }
            .to_uri_string(),
            "user@example.com:8080",
            test_title = "Authority renders userinfo@host:port"
        ),
        case!(
            || Authority {
                userinfo: None,
                host: Host::RegName("example.com".to_string()),
                port: None,
            }
            .to_uri_string(),
            "example.com",
            test_title = "Authority renders host only"
        ),
        case!(
            || Authority {
                userinfo: None,
                host: Host::Ipv4(dyn_rt_uri::domain::Ipv4Address::parse("192.168.0.1").unwrap()),
                port: Some("".to_string()),
            }
            .to_uri_string(),
            "192.168.0.1:",
            test_title = "Authority renders IPv4 host and an empty port (host:)"
        ),
        case!(
            || Authority {
                userinfo: None,
                host: Host::IpLiteral(IpLiteral::Ipv6(Ipv6Address::parse("::1").unwrap())),
                port: None,
            }
            .to_uri_string(),
            "[::1]",
            test_title = "Authority renders an IPv6 IP-literal with brackets"
        ),
        case!(
            || Host::IpLiteral(IpLiteral::IpvFuture("v1.a:b".to_string())).to_uri_string(),
            "[v1.a:b]",
            test_title = "Host renders an IPvFuture literal with brackets"
        ),
    ];
    let mut report = TestReport::new(
        "authority_render_cases",
        "uri domain authority: Host / Authority to_uri_string renderers (src/domain/authority.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
