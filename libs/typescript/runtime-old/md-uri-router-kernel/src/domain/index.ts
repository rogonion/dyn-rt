// md-uri-router-kernel domain, split by subdomain (ADR 0018/0019):
// `kernel.ts` (stamp constants + the `UriKernelRegistry` / `KernelRouter` role
// ports + the composite `UriRouterKernel` port and the `routeCell` flow) and
// `directives.ts` (the directive extraction + in-band stamp helpers).

export * from "./directives.ts";
export * from "./kernel.ts";
