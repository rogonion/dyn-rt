// Message dispatch helpers (ADR 0019), port of
// libs/rust/runtime/jupyter-server/src/adapters/server/dispatch.rs: builds
// the protocol-conformant status/reply envelopes around a kernel's reply. The
// flow for an `execute_request` is: `status:busy` (iopub) → kernel outputs
// (iopub) → `status:idle` (iopub) → `execute_reply` (shell), all with the
// request as parent header (handled in `DefaultKernelManager.dispatch`).
//
// TS adaptation: Rust's `box_reflect(entity_map!{...})` envelope content
// collapses to a plain object (a plain object IS the EntityMap), and
// `parse_execute_request(content)?` wraps its `JupyterProtocolError` into a
// `ServerError` via the Rust `From` impl (`toServerError` here).

import { Channel, MSG, parseExecuteRequest, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { EntityMap, ExecuteRequest, Message } from "@dyn-rt/jupyter-protocol";
import { asMap } from "@dyn-rt/reflect";
import { ServerError, toServerError } from "../../error.ts";
import type { KernelInfo } from "../../domain/server/models.ts";

/** Builds an iopub `status` message parented to `request`. */
export function statusMessage(request: Message, executionState: string): Message {
  const content: EntityMap = {
    execution_state: executionState,
  };
  return {
    envelope: replyEnvelope(request.envelope, MSG.STATUS, content),
    channel: Channel.Iopub,
  };
}

/** Builds a shell `kernel_info_reply` for `request` from the kernel's info. */
export function kernelInfoReply(request: Message, info: KernelInfo): Message {
  const language: EntityMap = {
    name: info.languageInfo.name,
    version: info.languageInfo.version,
    mimetype: info.languageInfo.mimetype,
    file_extension: info.languageInfo.fileExtension,
  };
  const content: EntityMap = {
    status: "ok",
    protocol_version: info.protocolVersion,
    implementation: info.implementation,
    language_info: language,
    banner: info.banner,
  };
  return {
    envelope: replyEnvelope(request.envelope, MSG.KERNEL_INFO_REPLY, content),
    channel: Channel.Shell,
  };
}

/** Builds the shell reply envelope for a request with arbitrary content (used for `execute_reply`, `shutdown_reply`, …). */
export function shellReply(request: Message, msgType: string, content: EntityMap): Message {
  return {
    envelope: replyEnvelope(request.envelope, msgType, content),
    channel: Channel.Shell,
  };
}

/** Parses the request content as an `execute_request` (code + cell_id + flags). */
export function executeRequestOf(request: Message): ExecuteRequest {
  const content = asMap(request.envelope.content);
  if (content === undefined) {
    throw ServerError.invalidRequest("execute_request content is not a map");
  }
  try {
    return parseExecuteRequest(content);
  } catch (err) {
    throw toServerError(err);
  }
}
