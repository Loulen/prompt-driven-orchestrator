/**
 * The Mode Conversation of a node's panel (CONTEXT.md « Mode Conversation »,
 * CORE-363): which mode the panel shows, why the Conversation is refused, when
 * the thread sends the reader to the terminal, and how the Transcript's entries
 * read as a thread. Pure: no store, no request.
 */

import type { NodePanelMode } from "../../lib/appearance";
import { brandName } from "../../shared/ui/brand/brand";
import type { NativeQuestion } from "../../shared/generated/NativeQuestion";
import type { NodeState } from "../../shared/generated/NodeState";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";

/** What the runtime prefixes its own messages to the agent with (`steering.rs`). */
export const RUNTIME_PREFIX = "[pdo-runtime]";

/**
 * The line between PDO's words and the person's answer in the first message
 * of a session resumed after its Run was set aside (ADR-0133).
 */
export const ANSWER_MARK = "[pdo-answer]";

/** The key suffix of the person's answer split from PDO's words. */
export const ANSWER_KEY = "+answer";

type MessageEntry = Extract<TranscriptEntry, { kind: "message" }>;
export type ToolEntry = Extract<TranscriptEntry, { kind: "tool" }>;
/** A tool call that is a native question: it carries its questions. */
export type QuestionEntry = ToolEntry & { question: NativeQuestion };

/** One row of the thread. `key` is stable while the transcript only grows. */
export type ThreadItem =
  /** The prompt PDO gave the agent, folded (« Instructions PDO gave the agent »). */
  | { kind: "brief"; key: string; index: number; text: string }
  /** A message of the agent (left) or of a person (right). */
  | { kind: "message"; key: string; index: number; from: "agent" | "human"; text: string }
  /** A `[pdo-runtime]` line, without its prefix: « PDO: … ». */
  | { kind: "runtime"; key: string; index: number; text: string }
  /** A turn the harness wrote on nobody's behalf (a background task finished, an interruption): a centred line. */
  | { kind: "notice"; key: string; index: number; text: string }
  /** Consecutive tool calls, folded on one line. */
  | { kind: "activity"; key: string; index: number; tools: ToolEntry[] }
  /** A native question (CORE-366): a card of its own, never folded. */
  | { kind: "question"; key: string; index: number; tool: QuestionEntry };

/**
 * The Transcript's entries (in transcript order) as the thread's rows. The
 * first message, when it is the prompt and the transcript's start is loaded
 * (`fromStart`), is the brief; a prompt message prefixed by the runtime is
 * PDO's line; a turn the harness wrote itself is a notice, never a person's;
 * consecutive tool calls fold into one activity, a native question stands
 * alone as its card.
 */
export function threadItems(entries: readonly TranscriptEntry[], fromStart: boolean): ThreadItem[] {
  const items: ThreadItem[] = [];
  let sawMessage = false;
  for (const entry of entries) {
    if (entry.kind === "tool" && entry.question) {
      items.push({ kind: "question", key: `q${entry.index}`, index: entry.index, tool: entry as QuestionEntry });
      continue;
    }
    if (entry.kind === "tool") {
      const last = items[items.length - 1];
      if (last?.kind === "activity") last.tools.push(entry);
      else items.push({ kind: "activity", key: `a${entry.index}`, index: entry.index, tools: [entry] });
      continue;
    }
    const first = !sawMessage;
    sawMessage = true;
    items.push(...messageItems(entry, first && fromStart));
  }
  return items;
}

function messageItems(entry: MessageEntry, brief: boolean): ThreadItem[] {
  const key = `m${entry.index}`;
  if (entry.speaker === "agent") return [{ kind: "message", key, index: entry.index, from: "agent", text: entry.text }];
  if (brief) return [{ kind: "brief", key, index: entry.index, text: entry.text }];
  const trimmed = entry.text.trimStart();
  if (trimmed.startsWith(RUNTIME_PREFIX)) {
    // A resumed session's first message: PDO's words, then the person's answer.
    const [said, answer] = splitAnswer(trimmed.slice(RUNTIME_PREFIX.length));
    const runtime: ThreadItem = { kind: "runtime", key, index: entry.index, text: said };
    if (answer === null) return [runtime];
    return [runtime, { kind: "message", key: `${key}${ANSWER_KEY}`, index: entry.index, from: "human", text: answer }];
  }
  const notice = harnessNotice(trimmed);
  if (notice !== null) return [{ kind: "notice", key, index: entry.index, text: notice }];
  return [{ kind: "message", key, index: entry.index, from: "human", text: entry.text }];
}

/** PDO's words and the answer after {@link ANSWER_MARK}, each trimmed; `null` without one. */
export function splitAnswer(text: string): [string, string | null] {
  const mark = text.indexOf(`\n${ANSWER_MARK}\n`);
  if (mark < 0) return [text.trim(), null];
  const answer = text.slice(mark + ANSWER_MARK.length + 2).trim();
  return [text.slice(0, mark).trim(), answer === "" ? null : answer];
}

/** The inner text of `<tag>…</tag>` in `text`, trimmed, or `null`. */
function tagText(text: string, tag: string): string | null {
  const match = new RegExp(`<${tag}>([\\s\\S]*?)</${tag}>`).exec(text);
  const inner = match?.[1].trim();
  return inner ? inner : null;
}

/**
 * What a user turn the harness wrote itself says, or `null` for a person's.
 * Claude Code writes a `<task-notification>` when a background command ends,
 * `[Request interrupted by user…]` on Esc, `<local-command-stdout>` after a
 * local slash command: none was typed by anyone.
 */
export function harnessNotice(text: string): string | null {
  if (text.startsWith("<task-notification>")) {
    const summary = tagText(text, "summary");
    if (summary) return summary;
    const status = tagText(text, "status");
    return status ? `A background task ${status}` : "A background task finished";
  }
  if (text.startsWith("[Request interrupted by user")) return "Interrupted by the user";
  if (text.startsWith("<local-command-stdout>")) return tagText(text, "local-command-stdout") ?? "A local command ran";
  return null;
}

/** Where an activity row stands: its step still running, one failed, or all done. */
export type ActivityState = "running" | "error" | "done";

export function activityState(tools: readonly ToolEntry[], live: boolean): ActivityState {
  if (live && tools.some((tool) => tool.status === "pending")) return "running";
  if (tools.some((tool) => tool.status === "error")) return "error";
  return "done";
}

/** The call an activity row names: the step in progress, else the first. */
export function activityLead(tools: readonly ToolEntry[]): ToolEntry {
  return tools.find((tool) => tool.status === "pending") ?? tools[0];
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
  // Blocked inside a call: the TUI holds a dialog the thread cannot show —
  // unless it is a native question, which its card shows (CORE-366).
  if (last?.kind === "tool" && last.status === "pending") return !last.question;
  if (node.awaiting?.message) return false;
  return !(last?.kind === "message" && last.speaker === "agent");
}
