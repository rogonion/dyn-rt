// Adapters for the md-uri-router-kernel module, split by subdomain
// (ADR 0018/0019/0024): the DEFAULT kernel adapters live in `kernel/`; this
// crate keeps the envelope cache (the only place JSON (de)serialization of
// the cache is named — ADR 0002/0003; in TS JSON is native).

export * from "./kernel/index.ts";
export * from "./envelope_cache.ts";
