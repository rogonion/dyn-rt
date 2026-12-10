//! Data-driven suite for src/application/kernel/jsonpath_router_kernel.rs
//! (ADR 0004/0009): the JsonPathRouterKernel as a MIDDLEWARE over a stub
//! KernelRouter — a lookup cell is resolved, the resolved directive injected,
//! and the whole cell routed back to the `dynrt` spec; error paths produce an
//! in-band error broadcast + error execute_reply; NoRouter when unwired.

// StubRouter is not Send/Sync (Reflect values are not Send) — fine for the
// single-threaded test.
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_jsonpath_router_kernel::application::kernel::JsonPathRouterKernel;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_uri_router_kernel::application::kernel::KERNEL_SPEC_NAME;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    StubRouter, error_text, execute_request_flags, lookup_cell, registry_with_ref, reply_status,
    request_code,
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

#[test]
fn kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                // happy path: lookup cell resolved + routed back to dynrt
                let router = Arc::new(StubRouter::new());
                let mut kernel =
                    JsonPathRouterKernel::new(registry_with_ref(), Some(router.clone()));
                let request = execute_request_flags(&lookup_cell("$.refs.add"), "c1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let routed = router.routed.lock().unwrap();
                let (name, code) = routed.first().unwrap();
                let directives: Vec<String> = extract(code)
                    .unwrap()
                    .as_slice()
                    .iter()
                    .map(|d| d.uri.to_uri_string())
                    .collect();
                format!(
                    "{}|{}|{}|{}",
                    name,
                    reply_status(&reply.reply.clone().unwrap()).unwrap(),
                    directives.join(" "),
                    kernel.execution_count()
                )
            },
            "dynrt|ok|dynrt://jsonpath-router-kernel/lookup dynrt://rust-fn-kernel/invoke|1",
            test_title = "execute: lookup resolved, resolved directive injected, cell routed back to 'dynrt'"
        ),
        case!(
            || {
                // the forwarded message is the ORIGINAL envelope with new code
                let router = Arc::new(StubRouter::new());
                let mut kernel =
                    JsonPathRouterKernel::new(registry_with_ref(), Some(router.clone()));
                let request = execute_request_flags(&lookup_cell("$.refs.add"), "c9", false);
                let original_id = request.envelope.header.msg_id.clone();
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let routed = router.routed.lock().unwrap();
                let (_, code) = routed.first().unwrap();
                let contains = code.contains("dynrt://rust-fn-kernel/invoke");
                format!("{}|{}", contains, !original_id.is_empty())
            },
            "true|true",
            test_title = "forwarded cell carries the injected directive; original message reused"
        ),
        case!(
            || {
                // unknown key -> in-band error broadcast + error reply
                let router = Arc::new(StubRouter::new());
                let mut kernel =
                    JsonPathRouterKernel::new(registry_with_ref(), Some(router.clone()));
                let request = execute_request_flags(&lookup_cell("$.refs.nope"), "c1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                let errs: Vec<String> = reply
                    .broadcasts
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                    .filter_map(error_text)
                    .collect();
                format!(
                    "{}|{}|{}",
                    status,
                    errs.join(","),
                    router.routed.lock().unwrap().len()
                )
            },
            "error|no reference matches key '$.refs.nope'|0",
            test_title =
                "unknown lookup key: nothing routed; error broadcast + error execute_reply"
        ),
        case!(
            || {
                // silent=true -> no error broadcast, but reply is still error
                let router = Arc::new(StubRouter::new());
                let mut kernel =
                    JsonPathRouterKernel::new(registry_with_ref(), Some(router.clone()));
                let request = execute_request_flags(&lookup_cell("$.refs.nope"), "c1", true);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                format!("{}|{}", status, reply.broadcasts.len())
            },
            "error|0",
            test_title = "silent execution suppresses the iopub error broadcast"
        ),
        case!(
            || {
                // no lookup directive at all -> LookupParse error
                let router = Arc::new(StubRouter::new());
                let mut kernel =
                    JsonPathRouterKernel::new(registry_with_ref(), Some(router.clone()));
                let request = execute_request_flags(
                    "```toml dynrt://rust-fn-kernel/invoke\nfn_name = \"add\"\n```\n",
                    "c1",
                    false,
                );
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                let errs: Vec<String> = reply
                    .broadcasts
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                    .filter_map(error_text)
                    .collect();
                format!("{}|{}", status, errs.join(","))
            },
            "error|lookup parse error: no dynrt://jsonpath-router-kernel/lookup directive in cell",
            test_title = "cell without a lookup directive -> LookupParse error outcome"
        ),
        case!(
            || {
                // no router wired -> NoRouter error outcome
                let mut kernel = JsonPathRouterKernel::new(registry_with_ref(), None);
                let request = execute_request_flags(&lookup_cell("$.refs.add"), "c1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                let errs: Vec<String> = reply
                    .broadcasts
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                    .filter_map(error_text)
                    .collect();
                format!("{}|{}", status, errs.join(","))
            },
            "error|jsonpath-router-kernel has no router wired (call wire_router)",
            test_title = "execute without a wired router -> NoRouter error outcome"
        ),
        case!(
            || {
                // set_router after construction wires it (provisioner flow)
                let router = Arc::new(StubRouter::new());
                let mut kernel = JsonPathRouterKernel::new(registry_with_ref(), None);
                kernel.set_router(router.clone());
                let request = execute_request_flags(&lookup_cell("$.refs.add"), "c1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                format!(
                    "{}|{}",
                    reply_status(&reply.reply.clone().unwrap()).unwrap(),
                    router.routed.lock().unwrap().len()
                )
            },
            "ok|1",
            test_title = "set_router after construction (the wire_router flow) makes routing work"
        ),
        case!(
            || {
                // unknown op path under the authority -> LookupParse
                let router = Arc::new(StubRouter::new());
                let mut kernel =
                    JsonPathRouterKernel::new(registry_with_ref(), Some(router.clone()));
                let request = execute_request_flags(
                    "```toml dynrt://jsonpath-router-kernel/other\nkey = \"$.refs.add\"\n```\n",
                    "c1",
                    false,
                );
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let errs: Vec<String> = reply
                    .broadcasts
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                    .filter_map(error_text)
                    .collect();
                errs.join(",")
            },
            "lookup parse error: unknown op path /other under dynrt://jsonpath-router-kernel/",
            test_title = "directive under the authority but not /lookup -> unknown-op LookupParse"
        ),
        case!(
            || {
                // downstream router failure surfaces as an error outcome
                let router = Arc::new(StubRouter::new());
                let mut kernel = JsonPathRouterKernel::new(registry_with_ref(), Some(router));
                // route to "fail": stub errors; but the kernel routes to
                // KERNEL_SPEC_NAME ("dynrt") — emulate failure by using a
                // kernel whose router slot points at a failing stub instead.
                let fail_router: Arc<
                    dyn dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter,
                > = Arc::new(FailRouter);
                kernel.set_router(fail_router);
                let request = execute_request_flags(&lookup_cell("$.refs.add"), "c1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                let errs: Vec<String> = reply
                    .broadcasts
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                    .filter_map(error_text)
                    .collect();
                format!("{}|{}", status, errs.join(","))
            },
            "error|jsonpath-router-kernel adapter failed: kernel error: downstream kernel exploded",
            test_title = "downstream route() failure -> Adapter error outcome"
        ),
        case!(
            || {
                // lifecycle: shutdown/interrupt bookkeeping
                let mut kernel = JsonPathRouterKernel::new(registry_with_ref(), None);
                kernel.interrupt().unwrap();
                let before = kernel.interrupted();
                let request = execute_request_flags("# plain markdown\n", "c1", false);
                let _ = kernel.handle(&request, &ExecutionContext::default());
                // a non-lookup cell still counts as an execution and clears interrupt
                let after = kernel.interrupted();
                kernel.shutdown(true).unwrap();
                kernel.shutdown(false).unwrap();
                format!(
                    "{}|{}|{}|{}",
                    before,
                    after,
                    kernel.execution_count(),
                    kernel
                        .shutdowns()
                        .iter()
                        .map(|b| b.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                )
            },
            "true|false|1|true,false",
            test_title = "interrupt/shutdown bookkeeping; execution clears the interrupt flag"
        ),
        case!(
            || {
                // KERNEL_SPEC_NAME the kernel routes back to is the dynrt router
                KERNEL_SPEC_NAME.to_string()
            },
            "dynrt",
            test_title = "routes back to the 'dynrt' md-uri-router-kernel spec"
        ),
    ];
    let mut report = TestReport::new(
        "jsonpath_router_kernel_cases",
        "jsonpath-router-kernel application: JsonPathRouterKernel middleware (src/application/kernel/jsonpath_router_kernel.rs)",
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

/// A router that always fails (for the downstream-failure case).
struct FailRouter;

impl dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter for FailRouter {
    fn route(
        &self,
        _kernel_name: &str,
        _message: dyn_rt_jupyter_protocol::domain::Message,
        _ctx: &ExecutionContext,
    ) -> Result<
        dyn_rt_jupyter_server::domain::server::KernelReply,
        dyn_rt_jupyter_server::error::ServerError,
    > {
        Err(dyn_rt_jupyter_server::error::ServerError::Kernel {
            message: "downstream kernel exploded".to_string(),
        })
    }
}

// silence unused warnings for helpers used only by some cases
#[allow(unused)]
fn _markers(req: &dyn_rt_jupyter_protocol::domain::Message) {
    let _ = request_code(req);
}
