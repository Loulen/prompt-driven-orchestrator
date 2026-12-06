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

/** Approve is a gesture of the interactive nodes in the Mode Chat; a non interactive one completes by itself. */
export function chatApproveShown(iteration: Pick<IterationInfo, "interactive"> | undefined): boolean {
  return iteration?.interactive === true;
}

/** The files of a live artifact that this execution wrote (not the ones it found on disk). */
export function producedFiles(artifact: Pick<LiveArtifactIO, "files">): FileInfo[] {
  return artifact.files.filter((f) => f.exists && !f.inherited);
}
