//! Data-driven suite for src/adapters/kernel/default.rs
//! (ADR 0004/0009): the DefaultKeyRouterKernel as a MIDDLEWARE over a stub
//! KernelRouter — a lookup cell is resolved via its processor, the resolved
//! directive injected, and the whole cell routed back to the `dynrt` spec;
//! error paths produce an in-band error broadcast + error execute_reply.

// StubRouter is not Send/Sync (Reflect values are not Send) — fine for the
// single-threaded test.
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_key_router_kernel::adapters::kernel::DefaultKeyRouterKernel;
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_uri_router_kernel::KERNEL_SPEC_NAME;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    StubRouter, error_text, execute_request_flags, lookup_cell, lookup_cell_typed,
    registry_with_hashmap_key, registry_with_jsonpath_ref, reply_status,
};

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

#[tokio::test]
async fn kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    // happy path (jsonpath): lookup cell resolved + routed back to dynrt
                    let router = Arc::new(StubRouter::new());
                    let mut kernel = DefaultKeyRouterKernel::new(
                        registry_with_jsonpath_ref(),
                        Some(router.clone()),
                    );
                    let request = execute_request_flags(
                        &lookup_cell_typed("jsonpath", "\"$.refs.add\""),
                        "c1",
                        false,
                    );
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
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
                }
            },
            "dynrt|ok|dynrt://key-router-kernel/lookup dynrt://fn-kernel/invoke|1",
            test_title = "execute: jsonpath lookup resolved, resolved directive injected, cell routed back to 'dynrt'"
        ),
        case!(
            async {
                {
                    // happy path (hashmap default): numeric key, no type field
                    let router = Arc::new(StubRouter::new());
                    let mut kernel = DefaultKeyRouterKernel::new(
                        registry_with_hashmap_key(),
                        Some(router.clone()),
                    );
                    let request = execute_request_flags(&lookup_cell("42"), "c1", false);
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
                        .unwrap();
                    let routed = router.routed.lock().unwrap();
                    let (_, code) = routed.first().unwrap();
                    format!(
                        "{}|{}",
                        reply_status(&reply.reply.clone().unwrap()).unwrap(),
                        code.contains("dynrt://fn-kernel/invoke")
                    )
                }
            },
            "ok|true",
            test_title =
                "execute: default hashmap lookup with key 42 injects the resolved directive"
        ),
        case!(
            async {
                {
                    // unknown key -> in-band error, nothing routed
                    let router = Arc::new(StubRouter::new());
                    let mut kernel = DefaultKeyRouterKernel::new(
                        registry_with_hashmap_key(),
                        Some(router.clone()),
                    );
                    let request = execute_request_flags(&lookup_cell("43"), "c1", false);
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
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
                }
            },
            "error|no reference matches key '43'|0",
            test_title =
                "unknown lookup key: nothing routed; error broadcast + error execute_reply"
        ),
        case!(
            async {
                {
                    // silent=true suppresses the error broadcast
                    let router = Arc::new(StubRouter::new());
                    let mut kernel = DefaultKeyRouterKernel::new(
                        registry_with_hashmap_key(),
                        Some(router.clone()),
                    );
                    let request = execute_request_flags(&lookup_cell("43"), "c1", true);
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
                        .unwrap();
                    let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                    format!("{}|{}", status, reply.broadcasts.len())
                }
            },
            "error|0",
            test_title = "silent execution suppresses the iopub error broadcast"
        ),
        case!(
            async {
                {
                    // no lookup directive at all -> LookupParse
                    let router = Arc::new(StubRouter::new());
                    let mut kernel = DefaultKeyRouterKernel::new(
                        registry_with_jsonpath_ref(),
                        Some(router.clone()),
                    );
                    let request = execute_request_flags(
                        "```toml dynrt://fn-kernel/invoke\nfn_name = \"add\"\n```\n",
                        "c1",
                        false,
                    );
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
                        .unwrap();
                    let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                    let errs: Vec<String> = reply
                        .broadcasts
                        .iter()
                        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                        .filter_map(error_text)
                        .collect();
                    format!("{}|{}", status, errs.join(","))
                }
            },
            "error|lookup parse error: no dynrt://key-router-kernel/lookup directive in cell",
            test_title = "cell without a lookup directive -> LookupParse error outcome"
        ),
        case!(
            async {
                {
                    // no router wired -> NoRouter
                    let mut kernel = DefaultKeyRouterKernel::new(registry_with_hashmap_key(), None);
                    let request = execute_request_flags(&lookup_cell("42"), "c1", false);
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
                        .unwrap();
                    let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                    let errs: Vec<String> = reply
                        .broadcasts
                        .iter()
                        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                        .filter_map(error_text)
                        .collect();
                    format!("{}|{}", status, errs.join(","))
                }
            },
            "error|key-router-kernel has no router wired (call wire_router)",
            test_title = "execute without a wired router -> NoRouter error outcome"
        ),
        case!(
            async {
                {
                    // set_router after construction (the wire_router flow)
                    let router = Arc::new(StubRouter::new());
                    let mut kernel = DefaultKeyRouterKernel::new(registry_with_hashmap_key(), None);
                    kernel.set_router(router.clone());
                    let request = execute_request_flags(&lookup_cell("42"), "c1", false);
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
                        .unwrap();
                    format!(
                        "{}|{}",
                        reply_status(&reply.reply.clone().unwrap()).unwrap(),
                        router.routed.lock().unwrap().len()
                    )
                }
            },
            "ok|1",
            test_title = "set_router after construction makes routing work"
        ),
        case!(
            async {
                {
                    // unknown op path under the authority
                    let router = Arc::new(StubRouter::new());
                    let mut kernel = DefaultKeyRouterKernel::new(
                        registry_with_hashmap_key(),
                        Some(router.clone()),
                    );
                    let request = execute_request_flags(
                        "```toml dynrt://key-router-kernel/other\nkey = 42\n```\n",
                        "c1",
                        false,
                    );
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
                        .unwrap();
                    let errs: Vec<String> = reply
                        .broadcasts
                        .iter()
                        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                        .filter_map(error_text)
                        .collect();
                    errs.join(",")
                }
            },
            "lookup parse error: unknown op path /other under dynrt://key-router-kernel/",
            test_title = "directive under the authority but not /lookup -> unknown-op LookupParse"
        ),
        case!(
            async {
                {
                    // downstream router failure -> Adapter error outcome
                    let mut kernel = DefaultKeyRouterKernel::new(registry_with_hashmap_key(), None);
                    let fail_router: Arc<
                        dyn dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter,
                    > = Arc::new(FailRouter);
                    kernel.set_router(fail_router);
                    let request = execute_request_flags(&lookup_cell("42"), "c1", false);
                    let reply = kernel
                        .handle(&request, &ExecutionContext::default())
                        .await
                        .unwrap();
                    let status = reply_status(&reply.reply.clone().unwrap()).unwrap();
                    let errs: Vec<String> = reply
                        .broadcasts
                        .iter()
                        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                        .filter_map(error_text)
                        .collect();
                    format!("{}|{}", status, errs.join(","))
                }
            },
            "error|key-router-kernel adapter failed: kernel error: downstream kernel exploded",
            test_title = "downstream route() failure -> Adapter error outcome"
        ),
        case!(
            async {
                {
                    // lifecycle bookkeeping
                    let mut kernel = DefaultKeyRouterKernel::new(registry_with_hashmap_key(), None);
                    kernel.interrupt().await.unwrap();
                    let before = kernel.interrupted();
                    let request = execute_request_flags("# plain markdown\n", "c1", false);
                    let _ = kernel.handle(&request, &ExecutionContext::default()).await;
                    let after = kernel.interrupted();
                    kernel.shutdown(true).await.unwrap();
                    kernel.shutdown(false).await.unwrap();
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
                }
            },
            "true|false|1|true,false",
            test_title = "interrupt/shutdown bookkeeping; execution clears the interrupt flag"
        ),
        case!(
            async { { KERNEL_SPEC_NAME.to_string() } },
            "dynrt",
            test_title = "routes back to the 'dynrt' md-uri-router-kernel spec"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_kernel_cases",
        "key-router-kernel adapters: DefaultKeyRouterKernel middleware (src/adapters/kernel/default.rs)",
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

/// A router that always fails (for the downstream-failure case).
struct FailRouter;

#[async_trait::async_trait(?Send)]
impl dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter for FailRouter {
    async fn route(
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
