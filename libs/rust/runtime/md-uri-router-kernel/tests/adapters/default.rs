//! Data-driven suite for src/adapters/kernel/default.rs
//! (ADR 0004/0009): the DefaultMdUriRouterKernel as a PURE PROXY over a stub
//! KernelRouter — the first UN-stamped directive of an `.ipynb` fixture cell
//! selects the kernel via the UriKernelRegistry, the cell is stamped in-band
//! and re-rendered, and the original message is forwarded downstream.
//! Fixtures live in `libs/testdata/md-uri-router-kernel/` (ADR 0004 tier 2).

// StubRouter is not Send/Sync (Reflect values are not Send) — fine for the
// single-threaded test.
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    DefaultMdUriRouterKernel, PatternUriKernelRegistry,
};
use dyn_rt_md_uri_router_kernel::domain::kernel::{
    DIRECTIVES_CACHE_KEY, KERNEL_SPEC_NAME, STAMP_URI, UriKernelRegistry, UriRouterKernel,
};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{StubRouter, code_cell_of, content_str, execute_request_flags, kind_of};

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

/// A proxy kernel over a fresh StubRouter, with a registry mapping
/// `dynrt://echo/**` -> echo, `dynrt://ast/**` -> ast, format `yaml` -> echo,
/// `dynrt://self/**` -> dynrt (self-route), `dynrt://fail/**` -> fail.
fn proxy_kernel() -> (
    DefaultMdUriRouterKernel,
    Arc<StubRouter>,
    Arc<dyn UriKernelRegistry>,
) {
    let router = Arc::new(StubRouter::new());
    let registry = Arc::new(PatternUriKernelRegistry::new());
    registry.register_uri("dynrt://echo/**", "echo").unwrap();
    registry.register_uri("dynrt://ast/**", "ast").unwrap();
    registry.register_format("yaml", "echo").unwrap();
    registry
        .register_uri("dynrt://self/**", KERNEL_SPEC_NAME)
        .unwrap();
    registry.register_uri("dynrt://fail/**", "fail").unwrap();
    let kernel = DefaultMdUriRouterKernel::new(router.clone(), registry.clone());
    (kernel, router, registry)
}

/// Executes the first code cell of an `.ipynb` fixture against `kernel`.
async fn run_fixture_cell(
    kernel: &mut DefaultMdUriRouterKernel,
    fixture: &str,
    silent: bool,
) -> Result<KernelReply, String> {
    let (cell_id, code) = code_cell_of(fixture);
    let request = execute_request_flags(&code, &cell_id, silent);
    kernel
        .handle(&request, &ExecutionContext::default())
        .await
        .map_err(|e| e.to_string())
}

/// Summarizes: `routed_to|reply_status|broadcasts|exec_count`.
fn summarize(
    reply: &KernelReply,
    kernel: &DefaultMdUriRouterKernel,
    router: &StubRouter,
) -> String {
    let head = reply.reply.as_ref().expect("reply");
    let kinds: Vec<String> = reply.broadcasts.iter().map(kind_of).collect();
    let routed = router
        .routed
        .lock()
        .expect("routed lock")
        .last()
        .map(|(name, _, _)| name.clone())
        .unwrap_or_default();
    format!(
        "{}|{}|{}|{}",
        routed,
        content_str(head, "status"),
        kinds.join(","),
        kernel.execution_count()
    )
}

#[tokio::test]
async fn proxy_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                let reply = run_fixture_cell(&mut kernel, "echo-by-uri.ipynb", false)
                    .await
                    .unwrap();
                summarize(&reply, &kernel, &router)
            },
            "echo|ok|iopub:stream|1",
            test_title = "echo-by-uri: first directive's uri pattern routes to echo"
        ),
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                let reply = run_fixture_cell(&mut kernel, "ast-forward.ipynb", false)
                    .await
                    .unwrap();
                summarize(&reply, &kernel, &router)
            },
            "ast|ok|iopub:stream|1",
            test_title = "ast-forward: dynrt://ast/inspect routes to ast"
        ),
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                let reply = run_fixture_cell(&mut kernel, "by-format.ipynb", false)
                    .await
                    .unwrap();
                summarize(&reply, &kernel, &router)
            },
            "echo|ok|iopub:stream|1",
            test_title =
                "by-format: a yaml directive routes via format membership (no uri pattern)"
        ),
        case!(
            async {
                let (mut kernel, _router, _registry) = proxy_kernel();
                run_fixture_cell(&mut kernel, "plain.ipynb", false)
                    .await
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: no kernel matches the cell: cell has no directives to route on",
            test_title = "plain cell (no directives) -> NoMatchingKernel"
        ),
        case!(
            async {
                let (mut kernel, _router, _registry) = proxy_kernel();
                run_fixture_cell(&mut kernel, "no-match.ipynb", false)
                    .await
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: no kernel matches the cell: no registry entry matches uri dynrt://unknown/thing format toml",
            test_title = "no registry entry for the directive -> NoMatchingKernel"
        ),
        case!(
            async {
                let (mut kernel, _router, _registry) = proxy_kernel();
                let code = "```toml dynrt://self/x\n1\n```\n";
                let request = execute_request_flags(code, "c1", false);
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .await
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: md-uri-router-kernel cannot route to its own spec: dynrt",
            test_title = "registry entry pointing at the router's own spec -> SelfRoute"
        ),
        case!(
            async {
                let (mut kernel, _router, _registry) = proxy_kernel();
                let code = "```toml dynrt://fail/x\n1\n```\n";
                let request = execute_request_flags(code, "c1", false);
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .await
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: downstream kernel exploded",
            test_title = "downstream kernel error passes straight back"
        ),
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                let reply = run_fixture_cell(&mut kernel, "echo-by-uri.ipynb", true)
                    .await
                    .unwrap();
                summarize(&reply, &kernel, &router)
            },
            "echo|ok||1",
            test_title = "silent=true clears the broadcasts"
        ),
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                let _ = run_fixture_cell(&mut kernel, "echo-by-uri.ipynb", false)
                    .await
                    .unwrap();
                let routed = router.routed.lock().unwrap();
                let (_name, code, cache) = routed.last().unwrap();
                let has_stamp = code.contains(STAMP_URI);
                let has_start = code.contains("<!--dynrt-stamp-start-->");
                let has_target = code.contains("target=dynrt://echo/run");
                let keeps_cell = code.contains("Run the echo kernel:")
                    && code.contains("payload = \"hello echo\"");
                let cache_ok = cache
                    .as_deref()
                    .map(|c| c.contains("dynrt://echo/run") && c.contains("\"toml\""))
                    .unwrap_or(false);
                format!(
                    "stamp={has_stamp} start={has_start} target={has_target} cell={keeps_cell} cache={cache_ok}"
                )
            },
            "stamp=true start=true target=true cell=true cache=true",
            test_title = "forwarded code carries the in-band stamp next to the first directive, the whole cell, and the envelope cache"
        ),
        case!(
            async {
                // multi-hop: feed the stamped forwarded code back into the same kernel
                let (mut kernel, router, _registry) = proxy_kernel();
                let _ = run_fixture_cell(&mut kernel, "multi-directive.ipynb", false)
                    .await
                    .unwrap();
                let stamped_code = router.routed.lock().unwrap().last().unwrap().1.clone();
                let request = execute_request_flags(&stamped_code, "cell-multi", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .await
                    .unwrap();
                let routed: Vec<String> = router
                    .routed
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(n, _, _)| n.clone())
                    .collect();
                format!(
                    "routed={:?} status={}",
                    routed,
                    content_str(reply.reply.as_ref().unwrap(), "status")
                )
            },
            "routed=[\"echo\", \"ast\"] status=ok",
            test_title =
                "hop: the stamped cell fed back routes the NEXT un-stamped directive (ast)"
        ),
        case!(
            async {
                // feed the twice-stamped cell back: nothing left to route
                let (mut kernel, router, _registry) = proxy_kernel();
                let _ = run_fixture_cell(&mut kernel, "multi-directive.ipynb", false)
                    .await
                    .unwrap();
                let code1 = router.routed.lock().unwrap().last().unwrap().1.clone();
                let request = execute_request_flags(&code1, "cell-multi", false);
                let _ = kernel
                    .handle(&request, &ExecutionContext::default())
                    .await
                    .unwrap();
                let code2 = router.routed.lock().unwrap().last().unwrap().1.clone();
                let request = execute_request_flags(&code2, "cell-multi", false);
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .await
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: no kernel matches the cell: all directives are already stamped; nothing left to route",
            test_title = "all directives stamped -> nothing left to route"
        ),
        case!(
            async {
                // loop guard: feeding the stamped single-directive cell back in
                // leaves nothing un-stamped to route -> error, no loop
                let (mut kernel, router, _registry) = proxy_kernel();
                let _ = run_fixture_cell(&mut kernel, "echo-by-uri.ipynb", false)
                    .await
                    .unwrap();
                let stamped_code = router.routed.lock().unwrap().last().unwrap().1.clone();
                let request = execute_request_flags(&stamped_code, "cell-echo", false);
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .await
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: no kernel matches the cell: all directives are already stamped; nothing left to route",
            test_title = "loop guard: a fully-stamped cell errors instead of re-routing"
        ),
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                let reply = run_fixture_cell(&mut kernel, "stamped-echo.ipynb", false)
                    .await
                    .unwrap();
                let routed = router.routed.lock().unwrap().last().unwrap().0.clone();
                format!(
                    "{}|{}",
                    routed,
                    content_str(reply.reply.as_ref().unwrap(), "status")
                )
            },
            "ast|ok",
            test_title = "fixture stamped-echo.ipynb: pre-stamped directive skipped, cell hops to the ast directive"
        ),
        case!(
            async {
                let (mut kernel, _router, _registry) = proxy_kernel();
                run_fixture_cell(&mut kernel, "all-stamped.ipynb", false)
                    .await
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: no kernel matches the cell: all directives are already stamped; nothing left to route",
            test_title = "fixture all-stamped.ipynb: fully stamped cell errors (loop guard)"
        ),
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                let _ = run_fixture_cell(&mut kernel, "stamp-chain.ipynb", false)
                    .await
                    .unwrap();
                let routed = router.routed.lock().unwrap();
                let (name, code, _cache) = routed.last().unwrap();
                let chain_extended = code.contains("chain=inst-a,inst-b,inst-c,");
                format!("{}|chain_extended={}", name, chain_extended)
            },
            "echo|chain_extended=true",
            test_title = "fixture stamp-chain.ipynb: routed to echo, new stamp extends the existing chain with this instance id"
        ),
        case!(
            async {
                let (kernel, _router, registry) = proxy_kernel();
                let info = kernel.info();
                format!(
                    "{}|{}|{}|registry_len={}",
                    info.implementation,
                    info.language_info.name,
                    kernel.instance_id().is_empty(),
                    registry.len()
                )
            },
            "dyn-rt-md-uri-router-kernel|markdown|false|registry_len=5",
            test_title = "info + registry() accessor exposes the shared registry"
        ),
        case!(
            async {
                let (mut kernel, router, _registry) = proxy_kernel();
                // override the registry with a fresh one that routes everything to ast
                let custom = Arc::new(PatternUriKernelRegistry::new());
                custom.register_uri("*://**", "ast").unwrap();
                kernel.set_registry(custom);
                let reply = run_fixture_cell(&mut kernel, "echo-by-uri.ipynb", false)
                    .await
                    .unwrap();
                format!(
                    "{}|{}",
                    router.routed.lock().unwrap().last().unwrap().0,
                    content_str(reply.reply.as_ref().unwrap(), "status")
                )
            },
            "ast|ok",
            test_title =
                "set_registry overrides the registry wholesale (dynrt://echo/run now -> ast)"
        ),
    ];
    let mut report = TestReport::new(
        "proxy_cases",
        "md-uri-router-kernel adapters: DefaultMdUriRouterKernel proxy flow over stub router + ipynb fixtures (src/adapters/kernel/default.rs)",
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

#[tokio::test]
async fn cache_metadata_key_is_written() {
    let (mut kernel, router, _registry) = proxy_kernel();
    let _ = run_fixture_cell(&mut kernel, "echo-by-uri.ipynb", false)
        .await
        .unwrap();
    let routed = router.routed.lock().unwrap();
    let (_name, _code, cache) = routed.last().unwrap();
    assert!(
        cache.is_some(),
        "forwarded envelope metadata must carry {DIRECTIVES_CACHE_KEY}"
    );
}
