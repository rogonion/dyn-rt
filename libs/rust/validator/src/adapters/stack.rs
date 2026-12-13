//! The default [`Validator`] adapter: drives a [`Stack`]'s jupyter client. All
//! validation steps go through the client/server pathway — doc/set, then per
//! path a `ctx/set current_path` + key-router lookup cell — never direct calls.
//!
//! serde_json is imported ONLY in this file (ADR 0002/0003).

use std::collections::BTreeMap;

use dyn_rt_fn_kernel::adapters::directives::{ArgumentPayload, CtxOp, CtxPayload, FnCell};
use dyn_rt_jupyter_client::domain::client::Client;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_key_router_kernel::adapters::directives::LookupPayload;
use dyn_rt_key_router_kernel::domain::kernel::{
    JSONPATH_PROCESSOR, LookupKey, TYPE_PROCESSOR, type_key_of,
};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_manipulation::adapters::get_str;
use dyn_rt_manipulation_kernel::adapters::directives::ManipCell;
use dyn_rt_reflect::{Reflect, ReflectRef};
use dyn_rt_stack::{Stack, compose_default_stack};

use crate::application::{FN_CTX_SOURCE, OutcomeSummary, Verdict, verdict_of, walk_paths};
use crate::domain::{
    CURRENT_PATH_CTX_KEY, Source, ValidationReport, Validator, Violation, WalkConfig,
};
use crate::error::ValidatorError;

/// Maps a cell-build error into [`ValidatorError::CellBuild`].
fn cell_build(e: dyn_rt_fn_kernel::error::FnKernelError) -> ValidatorError {
    ValidatorError::CellBuild {
        message: e.to_string(),
    }
}

/// The default [`Validator`] implementation: a dyn-rt [`Stack`] driven through
/// its client. Build with [`Self::new`] (your own stack — every piece
/// overridable via `StackBuilder`) or [`Self::with_default_stack`].
pub struct DefaultValidator {
    stack: Stack,
}

impl DefaultValidator {
    pub fn new(stack: Stack) -> Self {
        DefaultValidator { stack }
    }

    pub fn with_default_stack() -> Self {
        Self::new(compose_default_stack())
    }

    pub fn stack(&self) -> &Stack {
        &self.stack
    }
}

/// Converts a reflect value to a JSON payload value (for the doc.set cell).
/// Scalars by kind, maps/sequences recursively, anything else as its stable
/// string.
pub fn reflect_to_json(value: &dyn Reflect) -> serde_json::Value {
    match value.reflect_ref() {
        ReflectRef::Scalar(_) => {
            if let Some(b) = value.reflect_scalar_bool() {
                serde_json::Value::Bool(b)
            } else if let Some(i) = value.reflect_scalar_i64() {
                serde_json::Value::from(i)
            } else if let Some(f) = value.reflect_scalar_f64() {
                serde_json::Value::from(f)
            } else if let Some(s) = value.reflect_scalar_string() {
                serde_json::Value::String(s)
            } else {
                serde_json::Value::String(value.reflect_stable_string())
            }
        }
        ReflectRef::Sequence(seq) => {
            serde_json::Value::Array(seq.reflect_iter().map(reflect_to_json).collect())
        }
        ReflectRef::Map(map) => {
            let mut obj = serde_json::Map::new();
            for (k, v) in map.reflect_iter() {
                let key = k
                    .reflect_scalar_string()
                    .unwrap_or_else(|| k.reflect_stable_string());
                obj.insert(key, reflect_to_json(v));
            }
            serde_json::Value::Object(obj)
        }
        _ => serde_json::Value::String(value.reflect_stable_string()),
    }
}

/// Summarizes one execute outcome into the pure [`OutcomeSummary`].
pub fn summarize(
    outcome: &dyn_rt_jupyter_client::domain::client::ExecuteOutcome,
) -> OutcomeSummary {
    use dyn_rt_reflect::{EntityMap, as_map, box_reflect};

    let status = outcome
        .reply
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .and_then(|c| c.get_str("status"))
        .unwrap_or_default()
        .to_string();
    let mut results = Vec::new();
    let mut error = None;
    for m in &outcome.outputs {
        let Some(content) = m
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
        else {
            continue;
        };
        match m.envelope.header.msg_type.as_str() {
            msg::EXECUTE_RESULT => {
                if let Some(data) = content.get("data").and_then(as_map) {
                    if let Some(text) = data
                        .reflect_get(&box_reflect("text/plain".to_string()))
                        .and_then(|t| t.reflect_scalar_string())
                    {
                        results.push(text);
                    }
                }
            }
            msg::ERROR => {
                error = content.get_str("evalue").map(str::to_string);
            }
            _ => {}
        }
    }
    OutcomeSummary {
        status,
        results,
        error,
    }
}

impl Validator for DefaultValidator {
    fn validate(
        &self,
        doc: &dyn Reflect,
        config: &WalkConfig,
    ) -> Result<ValidationReport, ValidatorError> {
        let paths = walk_paths(doc, config);
        let client = self.stack.client();
        let registry = self
            .stack
            .key_registry()
            .ok_or_else(|| ValidatorError::Adapter("stack has no key registry".into()))?;

        // one notebook + session for the whole walk (kernel defaults to `dynrt`)
        client.save_contents(
            "validator.ipynb",
            ContentModel {
                path: String::new(),
                content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
                created: String::new(),
                last_modified: String::new(),
            },
        )?;
        let session = client.open_session("validator.ipynb", None)?;
        let kernel_id = session.kernel.id.clone();
        let session_id = session.id.clone();

        // 1. doc.set: the source document enters the fn-kernel session ctx —
        //    as a wire literal (Source::Wire) or as a native value produced by
        //    an invocation (Source::Fn / Source::CtxKey)
        let setup = match &config.source {
            Source::Wire => ManipCell::new()
                .doc_set(&reflect_to_json(doc), "toml")
                .map_err(cell_build)?
                .to_markdown(),
            Source::Fn(name) => ManipCell::new()
                .doc_set_invocation(name, BTreeMap::new(), "toml")
                .map_err(cell_build)?
                .to_markdown(),
            Source::CtxKey(key) => {
                let mut args = BTreeMap::new();
                args.insert(
                    "key".to_string(),
                    ArgumentPayload::Value {
                        value: serde_json::Value::String(key.clone()),
                    },
                );
                ManipCell::new()
                    .doc_set_invocation(FN_CTX_SOURCE, args, "toml")
                    .map_err(cell_build)?
                    .to_markdown()
            }
        };
        client.execute(&kernel_id, &setup, "cell-setup", &session_id)?;

        // 2-4. per path: resolve a rule, execute the walk cell, collect verdicts
        let mut report = ValidationReport {
            valid: true,
            checked: 0,
            violations: Vec::new(),
        };
        for path in paths {
            let Some((processor, lookup_key)) = self.resolve_rule(&registry, doc, &path, config)?
            else {
                continue; // no rule for this path — not a violation
            };
            // two executes per path (ordering matters: the router sends the
            // whole cell to the first directive's kernel, so the ctx/set and
            // the lookup must not share a cell): first set the current path
            // in the session ctx, then run the lookup cell, which routes
            // dynrt -> key-router -> injected invoke -> fn-kernel
            let ctx_cell = FnCell::new()
                .ctx(
                    CtxOp::Set,
                    Some(&CtxPayload::set(CURRENT_PATH_CTX_KEY, &path).map_err(|e| {
                        ValidatorError::CellBuild {
                            message: e.to_string(),
                        }
                    })?),
                    "toml",
                )
                .map_err(|e| ValidatorError::CellBuild {
                    message: e.to_string(),
                })?
                .to_markdown();
            client.execute(&kernel_id, &ctx_cell, "cell-ctx", &session_id)?;
            let lookup_cell = LookupPayload::new(Some(processor), &lookup_key)
                .and_then(|p| p.to_fence("toml"))
                .map_err(|e| ValidatorError::CellBuild {
                    message: e.to_string(),
                })?;
            let outcome = client.execute(&kernel_id, &lookup_cell, "cell-walk", &session_id)?;
            report.checked += 1;
            match verdict_of(&path, &summarize(&outcome))? {
                Verdict::Pass => {}
                Verdict::Fail(message) => {
                    report.valid = false;
                    report.violations.push(Violation { path, message });
                }
            }
        }
        Ok(report)
    }
}

impl DefaultValidator {
    /// Resolves the rule for `path` as `(processor, lookup key)` for the walk
    /// cell: jsonpath processor with the path key first, then the `type`
    /// processor keyed by the type of the value at the path (when
    /// `use_type_rules`).
    fn resolve_rule(
        &self,
        registry: &dyn LookupRegistry,
        doc: &dyn Reflect,
        path: &str,
        config: &WalkConfig,
    ) -> Result<Option<(&'static str, String)>, ValidatorError> {
        let path_key = LookupKey::new(path.to_string());
        if registry.lookup(JSONPATH_PROCESSOR, &path_key)?.is_some() {
            return Ok(Some((JSONPATH_PROCESSOR, path.to_string())));
        }
        if config.use_type_rules {
            if let Ok(matches) = get_str(doc, path) {
                if let Some(value) = matches.first() {
                    let type_key = type_key_of(*value);
                    if registry
                        .lookup(TYPE_PROCESSOR, &LookupKey::new(type_key.clone()))?
                        .is_some()
                    {
                        return Ok(Some((TYPE_PROCESSOR, type_key)));
                    }
                }
            }
        }
        Ok(None)
    }
}
