# dyn-rt-rust-fn-kernel

Fresh rewrite of the rust-fn kernel on the URI-directive model (ADR 0018/0019):
a jupyter-server **leaf kernel** that executes registered Rust functions named
by a URI-tagged invoke directive in a routed code cell. Routed by
`dyn-rt-md-uri-router-kernel`; never routes itself.

> Status: empty crate — the feature set is under discussion. The quarantined
> predecessor (dot-tag `dynrt.rust-fn-kernel.invoke` generation, built on
> `dyn-rt-md-directive-old` / `dyn-rt-md-router-kernel-old`) lives in
> [`../rust-fn-kernel-old`](../rust-fn-kernel-old).
