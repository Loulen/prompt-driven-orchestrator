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
import type { SecretRequest } from "../../shared/generated/SecretRequest";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";
import { FORM_REPLY_PREFIX } from "./formReply";
import { liveFileLabel } from "./chatWork";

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

/**
 * One row of the thread. `key` is stable while the transcript only grows; `at`
 * is when it was written (an activity: its first call), when the harness says.
 */
export type ThreadItem = { at?: string } & (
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
  | { kind: "question"; key: string; index: number; tool: QuestionEntry }
  /** A secret the agent requested: its card, never its value. */
  | { kind: "secret"; key: string; index: number; request: SecretRequest }
);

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
  const stamped = (item: ThreadItem, at: string | undefined): ThreadItem => (at ? { ...item, at } : item);
  for (const entry of entries) {
    if (entry.kind === "tool" && entry.question) {
      items.push(stamped({ kind: "question", key: `q${entry.index}`, index: entry.index, tool: entry as QuestionEntry }, entry.at));
      continue;
    }
    if (entry.kind === "tool") {
      const last = items[items.length - 1];
      if (last?.kind === "activity") last.tools.push(entry);
      else items.push(stamped({ kind: "activity", key: `a${entry.index}`, index: entry.index, tools: [entry] }, entry.at));
      continue;
    }
    const first = !sawMessage;
    sawMessage = true;
    items.push(...messageItems(entry, first && fromStart).map((item) => stamped(item, entry.at)));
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
  const command = bashCommand(trimmed);
  if (command !== null) return [{ kind: "message", key, index: entry.index, from: "human", text: command }];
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
 * local slash command, `<bash-stdout>` with the output of a command run in
 * its bash mode (`!`): none was typed by anyone.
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
  const output = bashOutput(text);
  if (output !== null) return output || "The command printed nothing";
  return null;
}

/** A command a person ran in Claude Code's bash mode (`<bash-input>cmd</bash-input>`)
 *  as they typed it, `! cmd`; `null` for any other text. */
export function bashCommand(text: string): string | null {
  if (!text.startsWith("<bash-input>")) return null;
  const command = tagText(text, "bash-input");
  return command === null ? null : `! ${command}`;
}

/** What a bash-mode command printed (`<bash-stdout>…</bash-stdout><bash-stderr>…</bash-stderr>`),
 *  its output then its errors, `""` when it printed nothing; `null` for any other text. */
export function bashOutput(text: string): string | null {
  if (!text.startsWith("<bash-stdout>")) return null;
  return [tagText(text, "bash-stdout"), tagText(text, "bash-stderr")].filter((part) => part !== null).join("\n");
}

/** A Prompt of the Transcript tab as Markdown, Claude Code's bash mode without
 *  its tags: the command as typed (`! cmd`) and its output, each in a code
 *  block so that Markdown leaves them as they are. */
export function promptMarkdown(text: string): string {
  const trimmed = text.trim();
  const command = bashCommand(trimmed);
  if (command !== null) return codeBlock(command, "sh");
  const output = bashOutput(trimmed);
  if (output === null) return text;
  return output === "" ? "*The command printed nothing*" : codeBlock(output, "text");
}

/** `code` in a fenced block longer than any run of backticks it holds. */
function codeBlock(code: string, lang: string): string {
  const longest = Math.max(0, ...Array.from(code.matchAll(/`+/g), (m) => m[0].length));
  const fence = "`".repeat(Math.max(3, longest + 1));
  return `${fence}${lang}\n${code}\n${fence}`;
}

/** Where an activity row stands: its step still running, one failed, one the
 *  iteration ended without answering, or all done. */
export type ActivityState = "running" | "error" | "unanswered" | "done";

export function activityState(tools: readonly ToolEntry[], live: boolean): ActivityState {
  if (live && tools.some((tool) => tool.status === "pending")) return "running";
  if (tools.some((tool) => tool.status === "error")) return "error";
  return hasUnanswered(tools, live) ? "unanswered" : "done";
}

/** Whether the iteration ended before one of these calls returned (beside a failed one too). */
export function hasUnanswered(tools: readonly ToolEntry[], live: boolean): boolean {
  return !live && tools.some((tool) => tool.status === "pending");
}

/** « 1 action », « 3 actions ». */
export function activityCount(n: number): string {
  return `${n} ${n === 1 ? "action" : "actions"}`;
}

/**
 * Every call of an activity row, named with its detail: « Bash ls, Read README.md »
 * (Mode Chat). A detail that is an absolute path (Read, Write, Edit get one) is
 * shortened to what a reader recognises (`live/architecture.md`, else the file
 * name); `full` keeps it whole, for the line's tooltip.
 */
export function activityDigest(tools: readonly ToolEntry[], full = false): string {
  return tools
    .map((t) => {
      const detail = full || !FILE_TOOLS.has(t.name) ? t.summary : shortDetail(t.summary);
      return detail ? `${t.name} ${detail}` : t.name;
    })
    .join(", ");
}

/** The tools whose detail is the file they touch. */
const FILE_TOOLS = new Set(["Read", "Write", "Edit", "MultiEdit", "NotebookEdit"]);

/** An absolute path (no space in it) from `live/` on, else its file name; any other detail as is. */
function shortDetail(summary: string): string {
  if (!/^\/\S+$/.test(summary)) return summary;
  return liveFileLabel(summary.replace(/\/+$/, "")) || summary;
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

/**
 * The Réponse of a live artifact's form (CORE-482): the latest « Form reply »
 * a person sent after the artifact's latest write, or `null`. A new write poses
 * a new form. `null` or an unreadable time: not answered. Limits: a Réponse
 * does not name its form, so with several forms posed at once, the first one
 * answered marks the others too; only the rows loaded so far are read.
 */
export function liveFormAnswer(items: readonly ThreadItem[], writtenAt: string | null): string | null {
  const since = writtenAt ? Date.parse(writtenAt) : Number.NaN;
  if (Number.isNaN(since)) return null;
  for (let i = items.length - 1; i >= 0; i--) {
    const item = items[i];
    if (
      item.kind === "message" &&
      item.from !== "agent" &&
      !!item.at &&
      Date.parse(item.at) >= since &&
      isFormReply(item.text)
    )
      return item.text;
  }
  return null;
}

/**
 * The Réponse of the form the agent message at `at` carries: a person's « Form
 * reply: » message following it, before the agent's next message, or `null`
 * (CORE-468). A form so answered is not sent a second time, whatever the reload,
 * and shows the values it sent (CORE-482).
 */
export function formAnswer(items: readonly ThreadItem[], at: number): string | null {
  for (let i = at + 1; i < items.length; i++) {
    const item = items[i];
    if (item.kind !== "message") continue;
    if (item.from === "agent") return null;
    if (isFormReply(item.text)) return item.text;
  }
  return null;
}

function isFormReply(text: string): boolean {
  return text.trimStart().startsWith(FORM_REPLY_PREFIX);
}
