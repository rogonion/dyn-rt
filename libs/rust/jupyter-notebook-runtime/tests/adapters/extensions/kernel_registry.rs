//! Data-driven suite for the kernel-registry extension adapters (ADR
//! 0004/0009): src/adapters/extensions/kernel_registry.rs — the in-memory
//! `KernelRegistryProvider` and the `ServerExtension` bridge answering the
//! vendor `dynrt.*_kernel_*` frames through
//! `application::extensions::dispatch_extension`.

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::extensions::{
    InMemoryKernelRegistry, KernelRegistryExtension,
};
use dyn_rt_jupyter_notebook_runtime::application::extensions::{
    dispatch_extension, is_extension_request, spec_from_entity,
};
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{
    KernelRegistryError, KernelRegistryProvider, ServerExtension,
};
use dyn_rt_jupyter_notebook_runtime::domain::models::{ExecutionContext, KernelSpec};
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

fn spec(name: &str) -> KernelSpec {
    KernelSpec {
        name: name.to_string(),
        display_name: format!("{name} display"),
        language: "rust".to_string(),
        metadata: EntityMap::new(),
    }
}

fn spec_entity(name: &str) -> EntityMap {
    entity_map! {
        "name" => name.to_string(),
        "display_name" => format!("{name} display"),
        "language" => "rust".to_string(),
    }
}

fn ctx() -> ExecutionContext {
    ExecutionContext {
        session_id: "s".to_string(),
        notebook_metadata: EntityMap::new(),
        cell_metadata: None,
    }
}

fn registry() -> InMemoryKernelRegistry {
    InMemoryKernelRegistry::new()
        .with_spec(spec("dynrt-fn"))
        .with_spec(spec("python3"))
}

/// Dispatch one vendor frame through the extension (as a server adapter would
/// before forwarding the frame to a kernel).
fn dispatch(ext: &Rc<dyn ServerExtension>, msg: JupyterMessage) -> Option<JupyterMessage> {
    block_on(dispatch_extension(std::slice::from_ref(ext), &msg, &ctx())).expect("dispatch ok")
}

fn extension(provider: Rc<InMemoryKernelRegistry>) -> Rc<dyn ServerExtension> {
    Rc::new(KernelRegistryExtension::new(provider))
}

struct RegistryCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn kernel_registry_cases() {
    let test_data: Vec<RegistryCase> = vec![
        RegistryCase {
            test_title: Some(
                "is_extension_request recognizes only the vendor dynrt.* msg_types".to_string(),
            ),
            check: || {
                for t in [
                    MSG_DYNRT_LIST_KERNELS_REQUEST,
                    MSG_DYNRT_REGISTER_KERNEL_REQUEST,
                    MSG_DYNRT_REMOVE_KERNEL_REQUEST,
                    MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST,
                    MSG_DYNRT_LIST_FNS_REQUEST,
                ] {
                    if !is_extension_request(t) {
                        return Some(format!("{t} not recognized"));
                    }
                }
                for t in [MSG_EXECUTE_REQUEST, MSG_KERNEL_INFO_REQUEST, "dynrt.bogus"] {
                    if is_extension_request(t) {
                        return Some(format!("{t} wrongly recognized"));
                    }
                }
                None
            },
        },
        RegistryCase {
            test_title: Some(
                "provider: register/list/remove/set_enabled round trip with registration order preserved"
                    .to_string(),
            ),
            check: || {
                let reg = registry();
                block_on(async {
                    let listed = reg.list().await.expect("list");
                    let names: Vec<String> = listed.iter().map(|s| s.name.clone()).collect();
                    if names != ["dynrt-fn", "python3"] {
                        return Some(format!("list = {names:?}"));
                    }
                    match reg.register(spec("python3"), false).await {
                        Err(KernelRegistryError::KernelExists(n)) if n == "python3" => {}
                        other => return Some(format!("duplicate register: {other:?}")),
                    }
                    reg.register(spec("boa"), true).await.expect("register boa");
                    reg.set_enabled("python3", false).await.expect("disable");
                    match reg.is_enabled("python3").await {
                        Ok(false) => {}
                        other => return Some(format!("is_enabled: {other:?}")),
                    }
                    reg.remove("boa").await.expect("remove boa");
                    match reg.remove("boa").await {
                        Err(KernelRegistryError::KernelNotFound(n)) if n == "boa" => {}
                        other => return Some(format!("re-remove: {other:?}")),
                    }
                    let listed = reg.list().await.expect("list");
                    if listed.len() != 2 {
                        return Some(format!("list len = {}", listed.len()));
                    }
                    None
                })
            },
        },
        RegistryCase {
            test_title: Some(
                "list_kernels request → reply with spec entities (enabled flags included), parent-correlated"
                    .to_string(),
            ),
            check: || {
                let ext = extension(Rc::new(registry()));
                let msg = request(
                    "s",
                    MSG_DYNRT_LIST_KERNELS_REQUEST,
                    entity_map! {},
                    JupyterChannel::Shell,
                );
                let req_id = msg.header.msg_id.clone();
                let reply = dispatch(&ext, msg)?;
                if reply.header.msg_type != MSG_DYNRT_LIST_KERNELS_REPLY {
                    return Some(format!("msg_type = {}", reply.header.msg_type));
                }
                if reply.parent_header.as_ref().is_none_or(|p| p.msg_id != req_id) {
                    return Some("reply not parent-correlated".to_string());
                }
                if reply.content.get_str(CONTENT_STATUS) != Some("ok") {
                    return Some("status not ok".to_string());
                }
                let kernels = reply.content.get(DYNRT_KERNELS)?;
                let kernels = match kernels.reflect_ref() {
                    dyn_rt_reflect::ReflectRef::Sequence(seq) => {
                        seq.reflect_iter().collect::<Vec<_>>()
                    }
                    _ => return Some("kernels not a sequence".to_string()),
                };
                if kernels.len() != 2 {
                    return Some(format!("kernels len = {}", kernels.len()));
                }
                let first = kernels[0].reflect_as_any().downcast_ref::<EntityMap>()?;
                if first.get_str("name") != Some("dynrt-fn") {
                    return Some(format!("first = {:?}", first.get_str("name")));
                }
                if first.get(DYNRT_ENABLED).and_then(|v| v.reflect_scalar_bool()) != Some(true) {
                    return Some("enabled flag missing".to_string());
                }
                None
            },
        },
        RegistryCase {
            test_title: Some(
                "register_kernel request → provider updated; duplicate without replace → error reply"
                    .to_string(),
            ),
            check: || {
                let provider = Rc::new(registry());
                let ext = extension(provider.clone());
                let msg = request(
                    "s",
                    MSG_DYNRT_REGISTER_KERNEL_REQUEST,
                    entity_map! { DYNRT_SPEC => spec_entity("boa") },
                    JupyterChannel::Shell,
                );
                let reply = dispatch(&ext, msg)?;
                if reply.header.msg_type != MSG_DYNRT_REGISTER_KERNEL_REPLY
                    || reply.content.get_str(CONTENT_STATUS) != Some("ok")
                    || reply.content.get_str(DYNRT_KERNEL) != Some("boa")
                {
                    return Some("register reply mismatch".to_string());
                }
                if !block_on(provider.is_enabled("boa")).expect("enabled") {
                    return Some("boa not enabled after register".to_string());
                }
                let msg2 = request(
                    "s",
                    MSG_DYNRT_REGISTER_KERNEL_REQUEST,
                    entity_map! { DYNRT_SPEC => spec_entity("boa") },
                    JupyterChannel::Shell,
                );
                let reply2 = dispatch(&ext, msg2)?;
                let evalue = reply2.content.get_str("evalue").unwrap_or("");
                if reply2.content.get_str(CONTENT_STATUS) != Some("error")
                    || !evalue.contains("already registered")
                {
                    return Some(format!("duplicate reply status/evalue = {:?}", evalue));
                }
                None
            },
        },
        RegistryCase {
            test_title: Some(
                "remove + set_enabled requests → provider updated; unknown kernel → error reply".to_string(),
            ),
            check: || {
                let provider = Rc::new(registry());
                let ext = extension(provider.clone());
                let msg = request(
                    "s",
                    MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST,
                    entity_map! { DYNRT_KERNEL => "python3".to_string(), DYNRT_ENABLED => false },
                    JupyterChannel::Shell,
                );
                let reply = dispatch(&ext, msg)?;
                if reply.content.get_str(CONTENT_STATUS) != Some("ok")
                    || reply.content.get(DYNRT_ENABLED).and_then(|v| v.reflect_scalar_bool())
                        != Some(false)
                {
                    return Some("set_enabled reply mismatch".to_string());
                }
                if block_on(provider.is_enabled("python3")).expect("q") {
                    return Some("python3 still enabled".to_string());
                }
                let msg = request(
                    "s",
                    MSG_DYNRT_REMOVE_KERNEL_REQUEST,
                    entity_map! { DYNRT_KERNEL => "python3".to_string() },
                    JupyterChannel::Shell,
                );
                let reply = dispatch(&ext, msg)?;
                if reply.content.get_str(CONTENT_STATUS) != Some("ok") {
                    return Some("remove not ok".to_string());
                }
                match block_on(provider.list()) {
                    Ok(specs) if specs.len() == 1 && specs[0].name == "dynrt-fn" => {}
                    other => return Some(format!("list after remove: {other:?}")),
                }
                let msg = request(
                    "s",
                    MSG_DYNRT_REMOVE_KERNEL_REQUEST,
                    entity_map! { DYNRT_KERNEL => "ghost".to_string() },
                    JupyterChannel::Shell,
                );
                let reply = dispatch(&ext, msg)?;
                if reply.content.get_str(CONTENT_STATUS) != Some("error") {
                    return Some("ghost remove not an error".to_string());
                }
                None
            },
        },
        RegistryCase {
            test_title: Some(
                "non-extension msg_types pass through dispatch_extension untouched (None)".to_string(),
            ),
            check: || {
                let ext = extension(Rc::new(registry()));
                let extensions: Vec<Rc<dyn ServerExtension>> = vec![ext];
                let msg = request(
                    "s",
                    MSG_EXECUTE_REQUEST,
                    entity_map! { CONTENT_CODE => "1+1".to_string() },
                    JupyterChannel::Shell,
                );
                block_on(dispatch_extension(&extensions, &msg, &ctx()))
                    .expect("dispatch")
                    .map(|_| "execute_request was consumed by an extension".to_string())
            },
        },
        RegistryCase {
            test_title: Some("spec_from_entity rejects a spec entity without a name".to_string()),
            check: || match spec_from_entity(&entity_map! { "language" => "rust".to_string() }) {
                Err(e) if e.contains("name") => None,
                other => Some(format!("{other:?}")),
            },
        },
    ];
    let mut report = TestReport::new(
        "kernel_registry_cases",
        "kernel-registry extension: InMemoryKernelRegistry + KernelRegistryExtension (src/adapters/extensions/kernel_registry.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        match (case.check)() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}
