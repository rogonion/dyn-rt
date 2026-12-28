// jupyter-server domain, server side: the REST/WS model shapes (ADR 0019),
// port of libs/rust/runtime/jupyter-server/src/domain/server/models.rs.
// These mirror the `/api/*` resources of a jupyter server; they are plain
// data, serializable through the protocol crate's wire adapters later.
//
// TS adaptation: Rust structs become interfaces with camelCase fields (the
// protocol crate's wire convention), and the `Content` enum becomes a tagged
// union with the Rust variant names as tags.

import type { EntityMap, Notebook } from "@dyn-rt/jupyter-protocol";

/** Language metadata reported in `kernel_info_reply`. */
export interface LanguageInfo {
  name: string;
  version: string;
  mimetype: string;
  fileExtension: string;
}

/** Static kernel metadata returned by `kernel_info_request`. */
export interface KernelInfo {
  protocolVersion: string;
  implementation: string;
  languageInfo: LanguageInfo;
  banner: string;
}

/** A kernel spec entry (`GET /api/kernelspecs`): one available kernel kind. */
export interface KernelSpec {
  name: string;
  displayName: string;
  language: string;
  /** Extension metadata (capabilities the kernel declares, e.g. directive ids). */
  metadata: EntityMap;
}

/** A running kernel (`/api/kernels` entries). */
export interface KernelModel {
  id: string;
  name: string;
  lastActivity: string;
  executionState: string;
  connections: number;
}

/** A client session bound to a notebook path + kernel (`/api/sessions`). */
export interface SessionModel {
  id: string;
  path: string;
  name: string;
  kernel: KernelModel;
}

/** `POST /api/sessions` body. */
export interface CreateSessionRequest {
  path: string;
  kernelName?: string;
  /** Notebook-level metadata override (from the `.ipynb` when absent). */
  notebookMetadata?: EntityMap;
}

/** `PATCH /api/sessions/{id}` body. */
export interface PatchSessionRequest {
  path?: string;
  name?: string;
  kernelName?: string;
}

/**
 * The stored content of a path: a notebook document, raw text, or a directory
 * listing. Notebooks are opaque `Notebook` trees (pure-JSON EntityMap).
 * Rust enum -> tagged union with the variant names as tags.
 */
export type Content = { Notebook: Notebook } | { Text: string } | { Directory: string[] };

/** A contents model (`/api/contents/{path}`). */
export interface ContentModel {
  path: string;
  content: Content;
  created: string;
  lastModified: string;
}

/** A checkpoint of a contents path. */
export interface Checkpoint {
  id: string;
  lastModified: string;
}
