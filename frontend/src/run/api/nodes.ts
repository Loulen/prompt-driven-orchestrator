/**
 * A node of a Run, as the node panel reads and drives it: its prompt, its
 * inputs and outputs, the canvas buttons (start, stop, retry and what a retry
 * would invalidate), and the files a user imports into it.
 */

import type { LiveArtifactIO } from "../../shared/generated/LiveArtifactIO";
import type { ImportFilesResponse } from "../../shared/generated/ImportFilesResponse";
import type { PortType } from "../../shared/generated/PortType";
import { request } from "../../shared/http/client";

export function fetchPrompt(
  runId: string,
  nodeId: string,
  iter: number,
): Promise<string> {
  return request<string>(
    "GET",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/prompt`,
    { query: { iter }, responseMode: "text", label: "GET prompt" },
  );
}

export interface FileInfo {
  path: string;
  exists: boolean;
  size: number | null;
  frontmatter: Record<string, unknown> | null;
  /** #796: on disk before this execution started (survived a same-iter
   *  re-spawn, or inherited through git from a previous run) — not a result of
   *  the session shown. Absent when false. */
  inherited?: boolean;
  /** When the file was written (RFC 3339), never later than its iteration's
   *  completion for an output. Absent when unknown. */
  modified_at?: string;
}

export interface PortIO {
  port: string;
  repeated: boolean;
  port_type?: PortType;
  files: FileInfo[];
  /** An output with nothing on the blackboard yet, by the completion guard's
   *  rule (`missing` of the daemon's `PortIO`): Approve waits on it. */
  missing?: boolean;
}

export interface NodeIO {
  inputs: PortIO[];
  outputs: PortIO[];
  /** ADR-0089: the iteration's live artifacts, declared then free. */
  live?: LiveArtifactIO[];
}

export function fetchNodeIO(
  runId: string,
  nodeId: string,
  iter: number,
): Promise<NodeIO> {
  return request<NodeIO>(
    "GET",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/io`,
    { query: { iter }, label: "GET io" },
  );
}

export interface StartNodeResult {
  ok: boolean;
  iter?: number;
  already_running?: boolean;
}

export function startNode(
  runId: string,
  nodeId: string,
): Promise<StartNodeResult> {
  return request<StartNodeResult>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/start`,
    { label: "Starting node" },
  );
}

export function stopNode(
  runId: string,
  nodeId: string,
): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/stop`,
    { responseMode: "void", label: "Stopping node" },
  );
}

export interface RetryNodeResult {
  ok: boolean;
  iter: number;
  invalidated: string[];
  /** The Relaunch of a node whose Runner was lost is its recover: how it ran (CORE-528). */
  mechanism?: "reattach" | "restart_with_artifacts";
  /** Why it restarted rather than resumed its conversation, when it did. */
  reason?: string | null;
}

/** `iter`: the item to replay, on a node that runs once per item of a list. */
export function retryNode(
  runId: string,
  nodeId: string,
  iter?: number,
): Promise<RetryNodeResult> {
  return request<RetryNodeResult>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/retry`,
    { body: iter === undefined ? undefined : { iter }, label: "Retrying node" },
  );
}

export interface RetryPreviewResult {
  downstream: string[];
  affected_count: number;
  with_artifacts: string[];
  /** Every session the retry ends, the retried node's own included: one per lap. */
  sessions_ended: { node_id: string; iter: number }[];
}

export function retryNodePreview(
  runId: string,
  nodeId: string,
  iter?: number,
): Promise<RetryPreviewResult> {
  return request<RetryPreviewResult>(
    "GET",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/retry/preview`,
    { query: { iter }, label: "retry_preview" },
  );
}

/** Import files from this browser's machine into a node holding a live
 *  session. Refused by name (no live session, over `max_attachments_mb`), in
 *  which case nothing was written. */
export function importNodeFiles(
  runId: string,
  nodeId: string,
  iter: number,
  files: File[],
): Promise<ImportFilesResponse> {
  const form = new FormData();
  for (const file of files) form.append("files", file, file.name);
  return request<ImportFilesResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/attachments`,
    { body: form, query: { iter }, label: "Importing files", done: "Files imported" },
  );
}
