// Publishable facade for the dyn-rt TypeScript modules (ADR 0003): one
// package, subpath exports per module (`@dyn-rt/dyn-rt/<module>`) so consumers
// only bundle what they use; the root re-exports every module as a namespace.
// The facade is thin (re-exports only — ADR 0002 layering lives in the libs).

export * as reflect from "@dyn-rt/reflect";
export * as jsonpath from "@dyn-rt/jsonpath";
export * as manipulation from "@dyn-rt/manipulation";
export * as metadatamodel from "@dyn-rt/metadatamodel";
export * as markdown from "@dyn-rt/markdown";
export * as uri from "@dyn-rt/uri";
export * as uri_matcher from "@dyn-rt/uri-matcher";
export * as md_directive from "@dyn-rt/md-directive";
export * as jupyter_protocol from "@dyn-rt/jupyter-protocol";
export * as jupyter_server from "@dyn-rt/jupyter-server";
export * as jupyter_client from "@dyn-rt/jupyter-client";
export * as md_uri_router_kernel from "@dyn-rt/md-uri-router-kernel";
export * as fn_kernel from "@dyn-rt/fn-kernel";
export * as key_router_kernel from "@dyn-rt/key-router-kernel";
export * as manipulation_kernel from "@dyn-rt/manipulation-kernel";
export * as stack from "@dyn-rt/stack";
export * as js_eval_kernel from "@dyn-rt/js-eval-kernel";
