// The gestures of the Mode Chat's thread (CONTEXT.md « Mode Chat », CORE-462):
// when the agent is working, what it does now and since when, and which nodes
// offer Approve there. Pure: no store, no request.

import type { IterationInfo } from "../../shared/generated/IterationInfo";
import type { LiveArtifactIO } from "../../shared/generated/LiveArtifactIO";
import type { FileInfo } from "../api/nodes";
import type { NodeState } from "../../shared/generated/NodeState";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";

/** Whether the agent works now: its node runs, on the iteration that lives. */
export function agentWorking(
  node: Pick<NodeState, "status" | "iter">,
  iter: number,
  live: boolean,
): boolean {
  return live && node.status === "running" && iter === node.iter;
}

/** The tool call in progress, as the bar says it. */
export interface CurrentAction {
  name: string;
  summary: string;
}

/** The latest tool call of the loaded entries that has no result yet, or `null`. */
export function currentAction(entries: readonly TranscriptEntry[]): CurrentAction | null {
  for (let i = entries.length - 1; i >= 0; i--) {
    const entry = entries[i];
    if (entry.kind === "tool" && entry.status === "pending") {
      return { name: entry.name, summary: entry.summary };
    }
  }
  return null;
}

/**
 * When the agent's turn began: the time of the latest message a person (or the
 * prompt) gave it, else `fallback` (the iteration's start).
 */
export function workingSince(
  entries: readonly TranscriptEntry[],
  fallback: string | null,
): string | null {
  for (let i = entries.length - 1; i >= 0; i--) {
    const entry = entries[i];
    if (entry.kind === "message" && entry.speaker !== "agent" && entry.at) return entry.at;
  }
  return fallback;
}

/** How long the agent stays quiet after a message of its own before the thread says it seems to wait. */
export const QUIET_TURN_MS = 30_000;

/**
 * When the agent's turn seems over: its last entry is a message of its own (no
 * call in progress), dated, and `QUIET_TURN_MS` went by since without another
 * entry — what the daemon's probe reads as a turn end (`TurnEnded`), with a
 * margin for a message between two calls. `null` while it seems to work.
 */
export function quietSince(last: TranscriptEntry | undefined, now: number): string | null {
  if (last?.kind !== "message" || last.speaker !== "agent" || !last.at) return null;
  const at = Date.parse(last.at);
  return !Number.isNaN(at) && now - at >= QUIET_TURN_MS ? last.at : null;
}

/** Approve is a gesture of the interactive nodes in the Mode Chat; a non interactive one completes by itself. */
export function chatApproveShown(iteration: Pick<IterationInfo, "interactive"> | undefined): boolean {
  return iteration?.interactive === true;
}

/** The files of a live artifact that this execution wrote (not the ones it found on disk). */
export function producedFiles(artifact: Pick<LiveArtifactIO, "files">): FileInfo[] {
  return artifact.files.filter((f) => f.exists && !f.inherited);
}

/** The file a live artifact names in the thread: from its `live/` folder on (`live/costs.md`), else its file name. */
export function liveFileLabel(path: string): string {
  const at = path.lastIndexOf("live/");
  if (at === 0 || (at > 0 && path[at - 1] === "/")) return path.slice(at);
  return path.slice(path.lastIndexOf("/") + 1);
}

/** When a live artifact was written, as the thread says it (« 12:47 », local time); `null` when unknown. */
export function writtenAt(updatedAt: string | null): string | null {
  if (!updatedAt) return null;
  const d = new Date(updatedAt);
  if (Number.isNaN(d.getTime())) return null;
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}
