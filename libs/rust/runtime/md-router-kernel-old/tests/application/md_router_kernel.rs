//! Data-driven suite for src/application/kernel/md_router_kernel.rs (ADR 0004/0009):
//! the MdRouterKernel as a PURE PROXY over a stub KernelRouter — the first
//! dynrt.md-router-kernel.config snippet of an `.ipynb` fixture cell selects the
//! target kernelspec (name / tags / capabilities), the original message is
//! forwarded untouched, and the downstream KernelReply passes straight back.
//! Fixtures live in `libs/testdata/md-router-kernel-old/` (ADR 0004 tier 2).

// StubRouter is not Send/Sync (Reflect values are not Send) — fine for the
// single-threaded test.
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::kernel_info_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_md_router_kernel_old::application::kernel::MdRouterKernel;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    StubRouter, code_cell_of, content_bool, content_i64, content_str, execute_request_flags,
    kind_of, request_of,
};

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

/// An MdRouterKernel proxying into a fresh StubRouter (returned for inspection).
fn proxy_kernel(default: Option<&str>) -> (MdRouterKernel, Arc<StubRouter>) {
    let router = Arc::new(StubRouter::new());
    let kernel = MdRouterKernel::new(router.clone(), default.map(str::to_string));
    (kernel, router)
}

/// Executes the first code cell of an `.ipynb` fixture against `kernel`.
fn run_fixture_cell(
    kernel: &mut MdRouterKernel,
    fixture: &str,
    silent: bool,
) -> Result<KernelReply, String> {
    let (cell_id, code) = code_cell_of(fixture);
    let request = execute_request_flags(&code, &cell_id, silent);
    kernel
        .handle(&request, &ExecutionContext::default())
        .map_err(|e| e.to_string())
}

/// Summarizes a routed reply: `reply_kind|status|count|broadcast_kinds|routed_to`.
fn summarize(reply: &KernelReply, router: &StubRouter) -> String {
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
        "{}|{}|{}|{}|{}",
        kind_of(head),
        content_str(head, "status"),
        content_i64(head, "execution_count"),
        kinds.join(","),
        routed
    )
}

#[test]
fn md_router_kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let (kernel, _router) = proxy_kernel(None);
                let info = kernel.info();
                format!(
                    "{}|{}|{}|{}|{}",
                    info.implementation,
                    info.language_info.name,
                    info.language_info.mimetype,
                    info.language_info.file_extension,
                    info.protocol_version
                )
            },
            "dyn-rt-md-router-kernel-old|markdown|text/markdown|.md|5.4",
            test_title = "info reports the markdown proxy kernel"
        ),
        case!(
            || {
                let (mut kernel, router) = proxy_kernel(None);
                let reply = run_fixture_cell(&mut kernel, "echo-by-name.ipynb", false).unwrap();
                let summary = summarize(&reply, &router);
                let stream_text = content_str(&reply.broadcasts[0], "text");
                // the downstream kernel received the ENTIRE fixture code as-is
                let (_, code) = code_cell_of("echo-by-name.ipynb");
                let routed = router.routed.lock().unwrap().last().unwrap().clone();
                format!(
                    "{summary}|{}|{}|{}",
                    stream_text.trim_end(),
                    routed.1 == code,
                    routed.2.is_some()
                )
            },
            "shell:execute_reply|ok|1|iopub:stream|echo|proxied to echo|true|true",
            test_title = "ipynb echo-by-name: first config snippet routes to spec 'echo'; original message forwarded verbatim"
        ),
        case!(
            || {
                let (mut kernel, router) = proxy_kernel(None);
                let reply = run_fixture_cell(&mut kernel, "echo-by-tags.ipynb", false).unwrap();
                format!(
                    "{}|{}",
                    content_str(reply.reply.as_ref().unwrap(), "status"),
                    summarize(&reply, &router).rsplit('|').next().unwrap()
                )
            },
            "ok|echo",
            test_title = "ipynb echo-by-tags: routing by tags matched against kernelspec metadata"
        ),
        case!(
            || {
                let (mut kernel, router) = proxy_kernel(None);
                let reply =
                    run_fixture_cell(&mut kernel, "echo-by-capabilities.ipynb", false).unwrap();
                let routed = router.routed.lock().unwrap().last().unwrap().0.clone();
                format!(
                    "{}|{}",
                    content_str(reply.reply.as_ref().unwrap(), "status"),
                    routed
                )
            },
            "ok|echo",
            test_title = "ipynb echo-by-capabilities: routing by capabilities"
        ),
        case!(
            || {
                let (mut kernel, router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "ast-forward.ipynb", false).unwrap();
                // exact name wins over the tag 'demo' that echo also has
                router.routed.lock().unwrap().last().unwrap().0.clone()
            },
            "ast",
            test_title = "ipynb ast-forward: exact name wins over tags"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "unknown-kernel.ipynb", false)
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: no kernelspec matches the kernel request: name=Some(\"nope\") tags=[] capabilities=[]",
            test_title = "ipynb unknown-kernel: no matching spec and no default -> error"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "self-route.ipynb", false)
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: md-router-kernel cannot route to its own spec: dynrt",
            test_title = "ipynb self-route: naming the md-router-kernel's own spec is refused (recursion guard)"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "invalid-config.ipynb", false)
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string()
            },
            "kernel error: kernel config parse error (toml): deserialization failed: toml: TOML parse error at line 1, column 1",
            test_title = "ipynb invalid-config: unparseable config snippet -> ConfigParse error"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "fail-handler.ipynb", false)
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: downstream kernel exploded",
            test_title =
                "ipynb fail-handler: downstream kernel error passes through as the cell's error"
        ),
        case!(
            || {
                let (mut kernel, router) = proxy_kernel(Some("echo"));
                let reply = run_fixture_cell(&mut kernel, "plain.ipynb", false).unwrap();
                let routed = router.routed.lock().unwrap().last().unwrap().0.clone();
                format!(
                    "{}|{}",
                    content_str(reply.reply.as_ref().unwrap(), "status"),
                    routed
                )
            },
            "ok|echo",
            test_title =
                "ipynb plain: no config snippet falls back to the configured default kernel"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "plain.ipynb", false)
                    .err()
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel error: no kernelspec matches the kernel request: cell has no dynrt.md-router-kernel.config snippet and no default kernel is configured",
            test_title = "ipynb plain without default kernel: error"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "echo-by-name.ipynb", false).unwrap();
                run_fixture_cell(&mut kernel, "echo-by-name.ipynb", false).unwrap();
                format!("{}", kernel.execution_count())
            },
            "2",
            test_title = "execution_count increments per proxied execute_request"
        ),
        case!(
            || {
                let (mut kernel, router) = proxy_kernel(None);
                let reply = run_fixture_cell(&mut kernel, "echo-by-name.ipynb", true).unwrap();
                format!(
                    "{}|{}|{}",
                    content_str(reply.reply.as_ref().unwrap(), "status"),
                    reply.broadcasts.len(),
                    router.routed.lock().unwrap().len()
                )
            },
            "ok|0|1",
            test_title = "silent=true still routes but suppresses the broadcasts"
        ),
        case!(
            || {
                // loop guard: a message whose proxy chain already contains THIS
                // instance is refused; a chain with only OTHER router ids routes
                // fine (multi-hop router->router->kernel chains allowed)
                let (mut kernel, router) = proxy_kernel(None);
                let (cell_id, code) = code_cell_of("echo-by-name.ipynb");
                let mut request = execute_request_flags(&code, &cell_id, false);
                request.envelope.metadata.insert(
                    "dynrt.proxy_chain",
                    dyn_rt_reflect::box_reflect(vec![
                        "some-other-router".to_string(),
                        kernel.instance_id().to_string(),
                    ]),
                );
                let err = kernel
                    .handle(&request, &ExecutionContext::default())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string());
                let mut request2 = execute_request_flags(&code, &cell_id, false);
                request2.envelope.metadata.insert(
                    "dynrt.proxy_chain",
                    dyn_rt_reflect::box_reflect(vec!["some-other-router".to_string()]),
                );
                let routed_ok = kernel
                    .handle(&request2, &ExecutionContext::default())
                    .is_ok();
                let last = router
                    .routed
                    .lock()
                    .unwrap()
                    .last()
                    .map(|r| r.0.clone())
                    .unwrap_or_default();
                let err_prefix = err.split("instance ").next().unwrap_or("");
                format!("{}...|{}|{}", err_prefix, routed_ok, last)
            },
            "kernel error: message was already proxied by md-router-kernel ...|true|echo",
            test_title = "proxy chain: own instance id in dynrt.proxy_chain refused; other ids route (multi-hop allowed)"
        ),
        case!(
            || {
                let (mut kernel, router) = proxy_kernel(None);
                run_fixture_cell(&mut kernel, "echo-by-name.ipynb", false).unwrap();
                let routed = router.routed.lock().unwrap().last().unwrap().clone();
                // the forwarded message carries this instance's stamp
                format!("{}", routed.2.as_deref() == Some(kernel.instance_id()))
            },
            "true",
            test_title =
                "proxy stamp: the forwarded message carries dynrt.proxied_by = this instance id"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                let request = request_of(
                    msg::SHUTDOWN_REQUEST,
                    dyn_rt_reflect::entity_map! { "restart" => true },
                );
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let reply = reply.reply.as_ref().unwrap();
                format!(
                    "{}|{}|{:?}",
                    kind_of(reply),
                    content_bool(reply, "restart"),
                    kernel.shutdowns()
                )
            },
            "shell:shutdown_reply|true|[true]",
            test_title = "shutdown_request replies shutdown_reply with the restart flag"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                let request = request_of(msg::INTERRUPT_REQUEST, dyn_rt_reflect::EntityMap::new());
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let interrupted = kernel.interrupted();
                run_fixture_cell(&mut kernel, "echo-by-name.ipynb", false).unwrap();
                format!(
                    "{}|{}|{}",
                    kind_of(reply.reply.as_ref().unwrap()),
                    interrupted,
                    kernel.interrupted()
                )
            },
            "shell:interrupt_reply|true|false",
            test_title = "interrupt_request sets the flag; the next execution clears it"
        ),
        case!(
            || {
                let (mut kernel, _router) = proxy_kernel(None);
                let request = kernel_info_request("s", "u");
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "invalid request: md-router-kernel does not handle msg_type: kernel_info_request",
            test_title =
                "kernel_info_request is rejected by handle (the server answers it from info())"
        ),
    ];
    let mut report = TestReport::new(
        "md_router_kernel_cases",
        "md-router-kernel application md_router_kernel: MdRouterKernel proxy over a KernelRouter on libs/testdata/md-router-kernel ipynb fixtures (src/application/kernel/md_router_kernel.rs)",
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
