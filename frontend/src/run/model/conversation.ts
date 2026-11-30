/**
 * The Mode Conversation of a node's panel (CONTEXT.md « Mode Conversation »,
 * CORE-363): which mode the panel shows, why the Conversation is refused, when
 * the thread sends the reader to the terminal, and how the Transcript's entries
 * read as a thread. Pure: no store, no request.
 */

import type { NodePanelMode } from "../../lib/appearance";
import { brandName } from "../../shared/ui/brand/brand";
import type { NodeState } from "../../shared/generated/NodeState";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";

/** What the runtime prefixes its own messages to the agent with (`steering.rs`). */
export const RUNTIME_PREFIX = "[pdo-runtime]";

type MessageEntry = Extract<TranscriptEntry, { kind: "message" }>;
export type ToolEntry = Extract<TranscriptEntry, { kind: "tool" }>;

/** One row of the thread. `key` is stable while the transcript only grows. */
export type ThreadItem =
  /** The prompt PDO gave the agent, folded (« Instructions PDO gave the agent »). */
  | { kind: "brief"; key: string; index: number; text: string }
  /** A message of the agent (left) or of a person (right). */
  | { kind: "message"; key: string; index: number; from: "agent" | "human"; text: string }
  /** A `[pdo-runtime]` line, without its prefix: « PDO: … ». */
  | { kind: "runtime"; key: string; index: number; text: string }
  /** Consecutive tool calls, folded on one line. */
  | { kind: "activity"; key: string; index: number; tools: ToolEntry[] };

/**
 * The Transcript's entries (in transcript order) as the thread's rows. The
 * first message, when it is the prompt and the transcript's start is loaded
 * (`fromStart`), is the brief; a prompt message prefixed by the runtime is
 * PDO's line; consecutive tool calls fold into one activity.
 */
export function threadItems(entries: readonly TranscriptEntry[], fromStart: boolean): ThreadItem[] {
  const items: ThreadItem[] = [];
  let sawMessage = false;
  for (const entry of entries) {
    if (entry.kind === "tool") {
      const last = items[items.length - 1];
      if (last?.kind === "activity") last.tools.push(entry);
      else items.push({ kind: "activity", key: `a${entry.index}`, index: entry.index, tools: [entry] });
      continue;
    }
    const first = !sawMessage;
    sawMessage = true;
    items.push(messageItem(entry, first && fromStart));
  }
  return items;
}

function messageItem(entry: MessageEntry, brief: boolean): ThreadItem {
  const key = `m${entry.index}`;
  if (entry.speaker === "agent") return { kind: "message", key, index: entry.index, from: "agent", text: entry.text };
  if (brief) return { kind: "brief", key, index: entry.index, text: entry.text };
  const trimmed = entry.text.trimStart();
  if (trimmed.startsWith(RUNTIME_PREFIX)) {
    return { kind: "runtime", key, index: entry.index, text: trimmed.slice(RUNTIME_PREFIX.length).trim() };
  }
  return { kind: "message", key, index: entry.index, from: "human", text: entry.text };
}

/** Where an activity row stands: its step still running, one failed, or all done. */
export type ActivityState = "running" | "error" | "done";

export function activityState(tools: readonly ToolEntry[], live: boolean): ActivityState {
  if (live && tools.some((tool) => tool.status === "pending")) return "running";
  if (tools.some((tool) => tool.status === "error")) return "error";
  return "done";
}

/** The call an activity row names: the step in progress, else the latest. */
export function activityLead(tools: readonly ToolEntry[]): ToolEntry {
  return tools.find((tool) => tool.status === "pending") ?? tools[tools.length - 1];
}

/**
 * Why this node's panel cannot show a Conversation (ADR-0099: the greyed tab
 * says it), or `null` when it can. A `script` node has no agent; a harness
 * whose transcript PDO does not read would show an empty thread.
 * `unreadable` is what the Transcript answered for the node: `undefined`
 * while unknown or readable, else the harness it named (`null`: no agent).
 */
export function conversationRefusal(isScript: boolean, unreadable: string | null | undefined): string | null {
  if (isScript) return "A script node has no conversation: its terminal shows what it prints";
  if (unreadable === undefined) return null;
  if (unreadable === null) return "No agent on this node: its terminal is the only view";
  return `${brandName()} does not read the transcript of ${unreadable}: its terminal is the only view`;
}

/**
 * The mode the panel shows: Terminal when the Conversation is refused, else
 * the panel's own switch (the « Open the terminal » card), else the Actor's.
 */
export function shownMode(preferred: NodePanelMode, local: NodePanelMode | null, refusal: string | null): NodePanelMode {
  if (refusal) return "terminal";
  return local ?? preferred;
}

/**
 * Whether the node waits on something only its terminal shows — a dialog of
 * the TUI (a permission, a menu), a wait that names no question — so the
 * thread offers « Open the terminal ». Only on the latest iteration, only for
 * a wait the agent declared: an approval, a child run, a finished turn are
 * answered elsewhere, or read in the thread.
 */
export function needsTerminal(
  node: Pick<NodeState, "status" | "iter" | "awaiting">,
  selectedIter: number,
  last: TranscriptEntry | undefined,
): boolean {
  if (selectedIter !== node.iter || node.status !== "awaiting_user") return false;
  if ((node.awaiting?.cause ?? "declared") !== "declared") return false;
  // Blocked inside a call: the TUI holds a dialog the thread cannot show.
  if (last?.kind === "tool" && last.status === "pending") return true;
  if (node.awaiting?.message) return false;
  return !(last?.kind === "message" && last.speaker === "agent");
}
