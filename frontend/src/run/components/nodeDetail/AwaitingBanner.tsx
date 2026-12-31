import { ChevronDown, Network } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import NodeBanner from "./NodeBanner";
import type { AwaitingInfo } from "../../../shared/generated/AwaitingInfo";
import { useWaitingLabel } from "../../store/useWaitingLabel";
import { othersWaitingLabel } from "../../model/nodeItem";

/**
 * What to do to answer a wait in the terminal: the frozen-pane hint, the
 * spectator's, else `live` (the `declared` and `harness_dialog` causes).
 */
function replyHint(terminalLive: boolean, terminalSpectating: boolean, live: string): string {
  if (!terminalLive) return "This pane is a snapshot: reopen the session to reply.";
  if (terminalSpectating) return "Another browser has control of the terminal: take control to reply, then press Enter.";
  return live;
}

/** The waits a page of the node does not answer: a harness's dialog, a child run's wait. */
const PAGELESS_CAUSES = new Set(["harness_dialog", "child_awaiting", "children_pending"]);

/**
 * #588 / ADR-0069 — the awaiting-user banner of a NodeRun: one tinted line,
 * five contents keyed on `awaiting.cause`, what to do in the tooltip:
 * - `declared` (A1/A2): « Question » and the agent's message verbatim; the
 *   Enter hint (the frozen-pane hint when no live socket, A4; « take control
 *   to reply » for a spectator, #870);
 * - `turn_ended` (CORE-364): the harness signalled the turn end of an
 *   interactive node — « The agent finished its turn and waits for you », no
 *   detail text;
 * - `completion_not_released` (A3): « Done, awaiting approval » and Show
 *   Approve, which brings Approve ▾ to the screen and rings it;
 * - `child_awaiting` (C): « A child run is waiting for you » and Open, NO
 *   Enter hint — Enter in the parent's pane lifts nothing;
 * - `children_pending`: a parent node gave its turn back and waits on its
 *   child runs (ADR-0064), with Open Orchestration; once a child failed, the
 *   failed variant: « N child runs failed » and Open, toward that child.
 * - `harness_dialog` (CORE-400): the harness asks a question, at start or while it works (« Claude
 *   Code is asking you »), what to answer in the text, what follows each answer
 *   in the tooltip; no action, the answer goes in the terminal.
 * - `secret_requested`: « Secret requested », its name; the card of the thread
 *   takes the value.
 * `data-cause` is the assertion surface, the copy may move.
 *
 * CORE-628: a node that mounted a page offers its newest one (`pageAction`), except
 * when the wait is a harness's dialog or a child run's: the answer is not in the page.
 *
 * CORE-676: an item of a collection is named by its rank (« Item 2 asks »), with
 * how many others wait. `elsewhere`, it is not the one on screen: the banner
 * leads to it, where it is answered.
 */
export default function AwaitingBanner({
  awaiting,
  terminalLive,
  terminalSpectating = false,
  onShowApprove,
  onOpenChildRun,
  onOpenOrchestration,
  failedChildren = 0,
  failedChildId = null,
  pageAction = null,
  onShowItem,
  elsewhere = false,
}: {
  awaiting: AwaitingInfo | null | undefined;
  /** A live PTY socket is open below: Enter can reach the agent. */
  terminalLive: boolean;
  /** #870: this browser only watches the terminal; its Enter reaches nothing
   *  until it takes control. */
  terminalSpectating?: boolean;
  /** Approve ▾ is on the panel: bring it to the screen and ring it. */
  onShowApprove?: () => void;
  onOpenChildRun?: (childRunId: string) => void;
  /** Switches the panel to its Orchestration tab (`children_pending`). */
  onOpenOrchestration?: () => void;
  /** The node's child runs that failed, read live (`children_pending`). */
  failedChildren?: number;
  /** The first of them, which Open leads to. */
  failedChildId?: string | null;
  /** « Open <page> », toward the newest page the node mounted. */
  pageAction?: React.ReactNode;
  /** Puts the item that asks on screen (`elsewhere`). */
  onShowItem?: () => void;
  /** The item that asks is not the one on screen. */
  elsewhere?: boolean;
}) {
  const cause = awaiting?.cause ?? "declared";
  const waitingLabel = useWaitingLabel(awaiting?.since);
  let tone: "awaiting" | "running" | "failed" = "awaiting";
  let title: string;
  const item = awaiting?.item ?? null;
  // The title once it names the item, when the cause says it in its own words.
  let named: string | null = null;
  let text: string | undefined;
  let quote = false;
  let wrapText = false;
  let actions: React.ReactNode = null;
  // What to do, in the tooltip: the banner itself says the fact only.
  let hint: string | null = null;
  if (cause === "completion_not_released") {
    title = "Done, awaiting approval";
    text = "Approve below, or reply in the terminal";
    actions = onShowApprove && (
      <Button size="sm" icon={ChevronDown} onClick={onShowApprove} data-testid="awaiting-banner-show-approve">
        Show Approve
      </Button>
    );
    hint = !terminalLive
      ? "This pane is a snapshot: reopen the session to keep talking, or approve below."
      : terminalSpectating
        ? "Another browser has control: take control to reply in the terminal."
        : "Not done yet? Reply in the terminal and press Enter: the agent keeps working.";
  } else if (cause === "turn_ended") {
    title = "The agent finished its turn and waits for you";
    hint = "Read its message above the reply box and answer there.";
  } else if (cause === "child_awaiting") {
    title = "A child run is waiting for you";
    text = awaiting?.message ?? "answer it there";
    const childId = awaiting?.child_run_id ?? null;
    actions = childId && onOpenChildRun && (
      <Button size="sm" data-testid="awaiting-open-child" title={`Open ${childId}`} onClick={() => onOpenChildRun(childId)}>
        Open {childId.slice(-7)}
      </Button>
    );
    hint = "This node resumes on its own once the child run is answered.";
  } else if (cause === "children_pending" && failedChildren > 0) {
    tone = "failed";
    title = `${failedChildren} child run${failedChildren > 1 ? "s" : ""} failed`;
    text = "the node waits for you · open the child to retry it, or Approve";
    actions = failedChildId && onOpenChildRun && (
      <Button size="sm" data-testid="awaiting-open-failed-child" title={`Open ${failedChildId}`} onClick={() => onOpenChildRun(failedChildId)}>
        Open
      </Button>
    );
  } else if (cause === "children_pending") {
    tone = "running";
    title = "Waiting on child runs";
    text = "completes once every child run ends";
    actions = onOpenOrchestration && (
      <Button size="sm" icon={Network} data-testid="awaiting-open-orchestration" onClick={onOpenOrchestration}>
        Open Orchestration
      </Button>
    );
  } else if (cause === "secret_requested") {
    title = "Secret requested";
    text = `${awaiting?.secret ?? "a secret"} · enter it in the card below`;
  } else if (cause === "harness_dialog") {
    // CORE-400: the harness blocks on a dialog; the words are its
    // table's, recorded with the wait. No action: the answer goes in the
    // terminal below.
    title = awaiting?.dialog?.title ?? "Awaiting you";
    text = awaiting?.message ?? undefined;
    // What to answer is read whole, never cut by a narrow panel.
    wrapText = true;
    hint = replyHint(terminalLive, terminalSpectating, awaiting?.dialog?.hint ?? "Answer in the terminal to resume.");
  } else {
    // `declared` — with or without a message.
    title = awaiting?.message ? "Question" : "Awaiting you";
    if (item != null) named = awaiting?.message ? `Item ${item} asks` : `Item ${item} awaits you`;
    text = awaiting?.message ?? undefined;
    quote = true;
    hint = replyHint(terminalLive, terminalSpectating, "Reply in the terminal and press Enter to resume.");
  }
  if (pageAction && !PAGELESS_CAUSES.has(cause)) actions = <>{actions}{pageAction}</>;
  if (item != null) title = named ?? `Item ${item} · ${title}`;
  if (elsewhere) {
    hint = `Show item ${item} to answer it.`;
    actions = onShowItem && (
      <Button size="sm" onClick={onShowItem} data-testid="awaiting-banner-show-item">
        Show item {item}
      </Button>
    );
  }
  const others = othersWaitingLabel(awaiting?.others_waiting);
  return (
    <NodeBanner
      tone={tone}
      title={title}
      text={text}
      quote={quote}
      wrapText={wrapText}
      aside={
        (others || waitingLabel) && (
          <>
            {others && <span data-testid="awaiting-banner-others">{others}</span>}
            {others && waitingLabel && " · "}
            {waitingLabel && <span data-testid="awaiting-banner-since">{waitingLabel}</span>}
          </>
        )
      }
      actions={actions}
      testId="awaiting-banner"
      tip={[title, text, others, hint].filter(Boolean).join(" · ")}
      data={{
        "data-cause": cause,
        "data-item": item ?? undefined,
        "data-failed-children": cause === "children_pending" && failedChildren > 0 ? failedChildren : undefined,
        "data-terminal-live": terminalLive,
        "data-terminal-spectating": terminalSpectating,
      }}
    >
      {hint && (
        <span className="sr-only" data-testid="awaiting-banner-hint">
          {hint}
        </span>
      )}
    </NodeBanner>
  );
}
