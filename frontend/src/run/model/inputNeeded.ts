// The line above the Mode Chat's Réponse box that says the agent waits for the
// person (CORE-488, `chat-input-needed`): what it waits for, in what PDO knows
// of it — a question, or something only its terminal shows (a permission, a
// dialog of the harness, a wait with no question).

import type { NodeState } from "../../shared/generated/NodeState";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";

/** What the agent waits for. */
export type InputNeeded =
  /** An answer: to `question` when PDO knows it (a declared wait's, a native question's). */
  | { kind: "question"; question: string | null }
  /** Its permission, in the terminal, to run `action` (`Bash: npm publish`). */
  | { kind: "permission"; action: string }
  /** A dialog of its harness (CORE-400), only its terminal shows. */
  | { kind: "dialog"; harness: string; summary: string }
  /** A wait with no question: the terminal shows where it stopped. */
  | { kind: "wait" }
  /** A secret it requested, given in the card of its thread. */
  | { kind: "secret"; secret: string }
  /** Another node's wait, whose Transcript is not read here: its own thread tells what for. */
  | { kind: "elsewhere" };

/** The names a person knows the built-in harnesses by. */
const HARNESS_NAMES: Record<string, string> = {
  claude: "Claude Code",
  copilot: "Copilot CLI",
  opencode: "opencode",
  pi: "pi",
};

/** The name of `harness` as a person knows it (the `claude` floor when it named none). */
export function harnessName(harness: string | null | undefined): string {
  const name = harness || "claude";
  return HARNESS_NAMES[name] ?? name;
}

/**
 * What `node` waits for, read from its declared wait and the last entry of its
 * Transcript (`last`, when it is the Transcript's last; `null` when that
 * Transcript is not read here, another node's): `null` when it waits
 * for no person — it runs, or waits on its children, on Approve, on a child
 * Run (each said elsewhere).
 */
export function inputNeeded(
  node: Pick<NodeState, "status" | "awaiting" | "harness">,
  last: TranscriptEntry | undefined | null,
): InputNeeded | null {
  const awaiting = node.awaiting;
  if (node.status !== "awaiting_user" || !awaiting) return null;
  switch (awaiting.cause) {
    case "harness_dialog":
      return {
        kind: "dialog",
        harness: harnessName(node.harness),
        summary: awaiting.dialog?.summary || awaiting.message || "",
      };
    case "secret_requested":
      return { kind: "secret", secret: awaiting.secret ?? "" };
    case "turn_ended":
      return { kind: "question", question: null };
    case "declared":
      break;
    default:
      return null;
  }
  // Blocked inside a call: a native question the thread shows, else a dialog of the TUI.
  if (last?.kind === "tool" && last.status === "pending") {
    if (last.question) return { kind: "question", question: last.question.questions[0]?.question || null };
    return { kind: "permission", action: last.summary ? `${last.name}: ${last.summary}` : last.name };
  }
  if (awaiting.message) return { kind: "question", question: awaiting.message };
  if (last === null) return { kind: "elsewhere" };
  // The agent asked in its last message.
  if (last?.kind === "message" && last.speaker === "agent") return { kind: "question", question: null };
  return { kind: "wait" };
}

/** Whether the person answers it in the terminal only (the line offers « Open the terminal »). */
export function inTerminalOnly(needed: InputNeeded): boolean {
  return needed.kind === "permission" || needed.kind === "dialog" || needed.kind === "wait";
}

/** The line's two parts: who waits and how (bold), then what PDO knows of it. */
export function inputNeededText(needed: InputNeeded, name: string): { lead: string; detail: string | null } {
  switch (needed.kind) {
    case "question":
      return { lead: `${name} is waiting for your answer`, detail: needed.question };
    case "permission":
      return { lead: `${name} asks your permission in its terminal`, detail: `to run ${needed.action}` };
    case "dialog":
      return { lead: `${needed.harness} is asking you in ${name}'s terminal`, detail: needed.summary || null };
    case "wait":
      return { lead: `${name} is waiting for you`, detail: "without a question: its terminal shows where it stopped" };
    case "secret":
      return { lead: `${name} asks for a secret`, detail: `${needed.secret}, given in the card of its thread` };
    case "elsewhere":
      return { lead: `${name} is waiting for you`, detail: "its thread shows what for" };
  }
}
