# dyn-rt-validator

Validate a document **through the dyn-rt runtime** (ADR 0024): a `Validator` is
a program, not a kernel — it drives a [`dyn-rt-stack`] Stack's jupyter client.
Every step goes through the client/server pathway: `manipulation.doc.set`
loads the source into the fn-kernel session ctx, then per walked path a
`ctx/set current_path` cell plus a key-router lookup cell run the resolved
validator fn (dynrt → key-router → injected invoke → fn-kernel), and the
wire verdict (a bool `execute_result`, or an error broadcast) becomes a
violation.

Features:

- one **`Validator` port** (`domain.rs`): `validate(doc, config) -> ValidationReport`; the default adapter is **`DefaultValidator`** over a `Stack` (`src/adapters/stack.rs`)
- **walk** (`application.rs`): enumerate jsonpaths of the document — `root`, explicit `paths`, `leaves_only` (default), all configurable via `WalkConfig`
- **source modes** (`WalkConfig.source`): the document under validation does not have to cross the wire — `Source::Wire` (default, JSON literal in `doc.set`), `Source::Fn(name)` (`doc.set` value = `type = "invocation"` of a registered fn — its native return value becomes the doc), `Source::CtxKey(key)` (value the program stored in the shared ctx via `Stack::fn_context()`, pulled in by the default `validator.ctx_source` fn). Note the split: the `doc` argument is what the walk enumerates paths over; `source` only controls how that document enters the kernel's ctx (the e2e tests pass a different walked doc vs sourced doc and the verdicts follow the sourced one)
- **rule resolution per path**: jsonpath processor first (`$..price` style patterns), then the key-router's **`type` processor** (typeid key via `type_key_of`: scalar type name, `map`/`sequence` for containers) when `use_type_rules` (default) — paths with no rule are skipped, not violations
- **verdict contract**: validator fns return a **bool** over the wire (`true` = pass); an error broadcast is a violation carrying the error text; a non-bool result is a `BadVerdict`
- **default validator fns** (`application::register_default_validators`): `validator.type` (args: `expect` — the value at the current path must have that type key) and `validator.present` (path exists); fns read the current path from `ctx["validator.current_path"]` and the document from `ctx["manipulation.doc"]`
- every piece overridable at initialization via `StackBuilder` (`with_client`, `with_provisioner`, `with_fn_registry`, `with_key_registry`, …)

Use cases:

- schema-less validation of notebook-produced data: register validator fns + lookup rules, call `validate(doc)` once
- CI-style checks over JSON documents where each path's rule is a registered fn (local or, with a remote client, remote)
- the validation half of the schema layer: converter walks share the same driver shape

## What it means to be a validator

The port is one method; the behavior is a driver over the stack's ports:

```
Validator (port, domain.rs): validate(doc, config) -> ValidationReport
└── DefaultValidator (adapters/stack.rs) — holds a Stack
    ├── Arc<dyn Client>   execute cells: doc.set, ctx/set current_path, lookup
    └── Arc<dyn LookupRegistry>  resolve rules in-process (jsonpath, then type)
        └── the executed cells route: dynrt -> key-router-kernel -> injected
            dynrt://fn-kernel/invoke -> fn-kernel runs the validator fn
```

1. **Walk** — `application::walk_paths` enumerates paths (pure reflect, in-process; this is reading, not execution).
2. **Resolve** — per path, `LookupRegistry::lookup` (jsonpath, then `type`) decides whether a rule exists and which lookup cell to run.
3. **Execute** — `ctx/set` cell then lookup cell via `client.execute`; the verdict is parsed by `application::verdict_of`.
4. **Report** — `ValidationReport { valid, checked, violations }`.

## Contents

- [What it means to be a validator](#what-it-means-to-be-a-validator)
- [dyn-rt-validator](#dyn-rt-validator)
  - [Contents](#contents)
  - [`src/domain.rs`](#srcdomainrs)
  - [`src/application.rs`](#srcapplicationrs)
  - [`src/adapters/stack.rs`](#srcadaptersstackrs)
  - [Rule registration reference](#rule-registration-reference)
  - [Setting up a validator, step by step](#setting-up-a-validator-step-by-step)

## `src/domain.rs`

- `Source` — `Wire` (default) / `Fn(name)` / `CtxKey(key)`: where the document comes from
- `WalkConfig` — `root`, `paths`, `leaves_only` (default true), `use_type_rules` (default true), `source` (default `Wire`); `WalkConfig::default()` = whole document
- `Violation { path, message }`, `ValidationReport { valid, checked, violations }`
- `CURRENT_PATH_CTX_KEY` — the ctx key carrying the path under validation
- `Validator` (port) — `validate(&self, doc: &dyn Reflect, config: &WalkConfig)`

## `src/application.rs`

Pure, protocol-free logic:

- `walk_paths(doc, config) -> Vec<String>` — the path enumeration (maps by key, sequences by index; bracket form `$["k"]` for non-simple keys)
- `verdict_of(path, &OutcomeSummary) -> Result<Verdict, ValidatorError>` — bool result → Pass/Fail, error broadcast → Fail, otherwise `BadVerdict`
- `register_default_validators(&dyn FnRegistry)` — `validator.type` / `validator.present` / `validator.ctx_source` (the `Source::CtxKey` fn)
- `validator_args(path, extra)` — test/driver helper for fn args

## `src/adapters/stack.rs`

The default adapter (serde_json imported ONLY here, behind the format
features):

- `DefaultValidator::new(stack)` / `with_default_stack()` / `stack()`
- `reflect_to_json(&dyn Reflect) -> serde_json::Value` — doc → payload
- `summarize(&ExecuteOutcome) -> OutcomeSummary`
- `impl Validator for DefaultValidator` — the full walk described above

### example(s)

```rust
use std::sync::Arc;
use dyn_rt_fn_kernel::adapters::directives::InvokePayload;
use dyn_rt_fn_kernel::domain::kernel::{INVOKE_URI, FnRegistry, register_fn};
use dyn_rt_key_router_kernel::domain::kernel::{JSONPATH_PROCESSOR, LookupKey, ResolvedDirective};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_manipulation::adapters::get_str;
use dyn_rt_manipulation_kernel::domain::current_doc;
use dyn_rt_stack::compose_default_stack;
use dyn_rt_validator::adapters::stack::DefaultValidator;
use dyn_rt_validator::domain::{CURRENT_PATH_CTX_KEY, Validator, WalkConfig};

let stack = compose_default_stack();

// 1. register a validator fn: value at the current path must be positive
let registry: Arc<dyn FnRegistry> = stack.fn_registry().unwrap();
register_fn(registry.as_ref(), "is_positive", |_args: &EntityMap, ctx: &dyn_rt_fn_kernel::domain::ctx::FnContext| {
    let path = ctx.get(CURRENT_PATH_CTX_KEY).and_then(|v| v.reflect_scalar_string()).unwrap();
    let doc = current_doc(ctx);
    let value = get_str(&*doc, &path).unwrap()[0].reflect_scalar_i64().unwrap_or(0);
    Ok(box_reflect(value > 0))
});

// 2. register a jsonpath rule: $..price -> invoke is_positive
let directive = InvokePayload::new("is_positive").to_directive("toml").unwrap();
stack.key_registry().unwrap().register_new(
    JSONPATH_PROCESSOR,
    "price-rule",
    LookupKey::new("$..price".to_string()),
    ResolvedDirective::new("toml", INVOKE_URI, &directive.body.clone().unwrap_or_default()),
).unwrap();

// 3. validate a document
let validator = DefaultValidator::new(stack);
let doc = entity_map! { "items" => vec![
    box_reflect(entity_map! { "price" => 5i64 }),
    box_reflect(entity_map! { "price" => -1i64 }),
]};
let report = validator.validate(&doc, &WalkConfig::default()).unwrap();
assert!(!report.valid);
assert_eq!(report.checked, 2);
assert_eq!(report.violations[0].path, "$.items[1].price");
```

## Rule registration reference

A rule is a key-router registry entry: `register_new(processor, name, key, ResolvedDirective)`.
The driver resolves per walked path `P`:

1. `lookup("jsonpath", LookupKey::new(P))` — a pattern (e.g. `$..price`) whose score-match hits; the walk cell is a jsonpath lookup with key `P`.
2. else, when `use_type_rules`: `lookup("type", LookupKey::new(type_key_of(value_at_P)))` — the walk cell is a `type` lookup with the type key.
3. else: path skipped (not a violation).

The resolved directive is typically `dynrt://fn-kernel/invoke` for the validator fn (which reads `ctx["validator.current_path"]`); defaults: `validator.type` (`expect` arg) and `validator.present`.

## Setting up a validator, step by step

1. **Build/choose the stack** — `compose_default_stack()` or `StackBuilder::new()...build()` with your overrides (client, server, provisioner, registries).
2. **Register validator fns** on `stack.fn_registry()` (or call `register_default_validators` for the built-ins).
3. **Register rules** on `stack.key_registry()` (jsonpath patterns and/or `type` keys → resolved invoke directives).
4. **Construct** `DefaultValidator::new(stack)` (or `with_default_stack()`).
5. **Validate** — `validator.validate(&doc, &WalkConfig::default())`; inspect `report.violations`.
