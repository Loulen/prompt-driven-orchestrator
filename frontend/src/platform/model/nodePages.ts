/**
 * The pages a node mounted (CORE-628): the mounts whose author is that node of that Run,
 * the newest first, and the live-stream messages after which they are read again. Pure: no
 * React, no fetch.
 */

import type { PageMount } from "../../shared/generated/PageMount";

/** The mounts of `mounts` that the node `nodeId` of the Run `runId` mounted, newest first. */
export function nodePagesOf<M extends PageMount>(mounts: readonly M[], runId: string, nodeId: string): M[] {
  return mounts
    .filter((mount) => mount.run_id === runId && mount.node_id === nodeId)
    .sort((a, b) => (a.created_at < b.created_at ? 1 : a.created_at > b.created_at ? -1 : 0));
}

/** What of a `/ws` message tells whether the pages of a Run may have changed. */
export interface PageStreamMessage {
  type: string;
  event?: { run_id: string; kind: string; payload: Record<string, unknown> | null } | null;
}

/**
 * Whether `message` may change the pages of the Run `runId`: an agent of the Run mounted,
 * replaced or unmounted a page (the `page_mount.*` command its Run's log records), the Run
 * was archived (its pages fall with it), or the stream asks to read everything again.
 */
export function changesRunPages(message: PageStreamMessage, runId: string): boolean {
  if (message.type === "resync") return true;
  const event = message.event;
  if (message.type !== "event" || !event || event.run_id !== runId) return false;
  if (event.kind === "run_archived") return true;
  const command = event.payload?.command;
  return event.kind === "command_issued" && typeof command === "string" && command.startsWith("page_mount.");
}
