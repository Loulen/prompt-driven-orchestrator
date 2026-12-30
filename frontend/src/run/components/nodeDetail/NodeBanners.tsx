import { useLayoutEffect, useRef, type ReactNode } from "react";
import { RotateCcw, Square } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import NodeBanner from "./NodeBanner";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { NodeStatus } from "../../../shared/generated/NodeStatus";
import AwaitingBanner from "./AwaitingBanner";
import SetAsideBanner from "./SetAsideBanner";
import type { SetAside } from "../../../shared/generated/SetAside";
import {
  abnormalSessionEnd,
  callFailureTitle,
  exitedCleanly,
  deliveryFailureOf,
  isOutputValidationFailure,
  lostItsRunner,
  retryVerb,
  RUNNER_LOST_PREFIX,
} from "../../model/nodeStatus";
import type { NodeGestureRefusals } from "./types";
import type { ListedPageMount } from "../../../platform/api/pages";
import { OpenNodePageButton } from "../../../platform/components/NodePagesSection";

// The prefix the daemon puts on a merge-back conflict's interruption reason
// (`merge_conflict: <detail>`, #601).
const MERGE_CONFLICT_PREFIX = "merge_conflict: ";
// The prefix of a harness whose binary is absent from the Runner or the sandbox
// image (`harness_binary_missing: <detail>`, #708, CORE-399).
const HARNESS_MISSING_PREFIX = "harness_binary_missing: ";
// The prefix of a harness PDO does not know (`harness_unknown: <detail>`).
const HARNESS_UNKNOWN_PREFIX = "harness_unknown: ";
// The prefix of a node whose harness exited on its dialog at start
// (`harness_dialog_exit: <what it asked>`, CORE-400).
const HARNESS_DIALOG_EXIT_PREFIX = "harness_dialog_exit: ";
// The prefix of a node whose delivery failed (`delivery_failed: <detail>`, #654).
const DELIVERY_FAILED_PREFIX = "delivery_failed: ";
// The prefixes of a node interrupted because its outputs did not validate: a
// `script` node at once, an agent after its frontmatter retry (ADR-0049).
const OUTPUTS_REFUSED_PREFIXES = ["script_validation_failed: ", "frontmatter_retry_exhausted: "];

/**
 * The generic Failed banner's detail. The exit on a harness's dialog says what
 * was asked and what to do, without its machine code, read whole (FP of
 * CORE-400); any other reason verbatim, on one line.
 */
function failedDetail(reason: string | null | undefined): { text?: string; wrapText: boolean } {
  if (reason?.startsWith(HARNESS_DIALOG_EXIT_PREFIX)) {
    return { text: reason.slice(HARNESS_DIALOG_EXIT_PREFIX.length), wrapText: true };
  }
  return { text: reason ?? undefined, wrapText: false };
}

/**
 * A cause under the banner's line: its first line as the list's item, the rest
 * (a dead session's last lines, CORE-399) as the terminal showed them.
 */
function reasonDetail(reason: string): ReactNode {
  const [head, ...lines] = reason.split("\n");
  return (
    <>
      <ul className="ri-banner__list" data-testid="interrupted-banner-reason">
        <li>{head}</li>
      </ul>
      {lines.length > 0 && <LastLines text={lines.join("\n")} />}
    </>
  );
}

/**
 * A dead session's last lines, opened scrolled to the bottom (FP of CORE-399):
 * the line that says how it ended (« Killed … ») is the last one, a terminal's.
 */
function LastLines({ text }: { text: string }) {
  const ref = useRef<HTMLPreElement>(null);
  useLayoutEffect(() => {
    const pre = ref.current;
    if (pre) pre.scrollTop = pre.scrollHeight;
  }, [text]);
  return (
    <pre ref={ref} className="ri-banner__lines" data-testid="interrupted-banner-lines">
      {text}
    </pre>
  );
}

/**
 * Why a node's outputs were refused, one line each: its frontmatter violations,
 * then its missing outputs (#490). Nothing when the node carries neither.
 */
function ValidationEvidence({ node }: { node: NodeState }) {
  return (
    <>
      {node.frontmatter_violations && node.frontmatter_violations.length > 0 && (
        <ul className="ri-banner__list" data-testid="frontmatter-violation-list">
          {node.frontmatter_violations.map((v, i) => (
            <li key={i}>
              {v.port}.{v.field}: {v.reason}
            </li>
          ))}
        </ul>
      )}
      {/* #490: a `script` node failing on a MISSING output used to paint the
          banner with an empty list. */}
      {node.missing_outputs && node.missing_outputs.length > 0 && (
        <ul className="ri-banner__list" data-testid="missing-output-list">
          {node.missing_outputs.map((m) => (
            <li key={m}>Missing outputs: {m}</li>
          ))}
        </ul>
      )}
    </>
  );
}

/**
 * The Interrupted banner's fact and detail. A merge-back conflict is not a dead session:
 * since ADR-0082 no resolver takes it over, so the node parks here with its work
 * in its sub-worktree, and « Session died » sent the reader looking for a crash.
 */
function interruptedBanner(node: NodeState): {
  title: string;
  text?: string;
  tip?: string;
  children?: ReactNode;
} {
  const reason = node.failure_reason;
  // Outputs that did not validate are no dead session (FP of CORE-504): the
  // banner says which, the limit a provided Runner ships included.
  if (reason && OUTPUTS_REFUSED_PREFIXES.some((prefix) => reason.startsWith(prefix))) {
    const hasEvidence = (node.frontmatter_violations?.length ?? 0) > 0 || (node.missing_outputs?.length ?? 0) > 0;
    return {
      title: "Outputs refused",
      text: "fix them, then Reopen",
      // An event without its evidence still says why, through its reason.
      children: hasEvidence ? <ValidationEvidence node={node} /> : reasonDetail(reason),
    };
  }
  if (reason?.startsWith(MERGE_CONFLICT_PREFIX)) {
    const detail = reason.slice(MERGE_CONFLICT_PREFIX.length);
    return { title: "Merge-back conflict", text: `${detail} · work kept in the node's worktree` };
  }
  // A lost Runner took the work after the node's last turn end with it: the
  // relaunch resumes from its Point de reprise (ADR-0133), so « work presumed
  // intact » would be false. The line stays whole on a 480 px panel beside
  // Relaunch (FP of CORE-492); the tooltip says where it resumes.
  if (reason && lostItsRunner(reason)) {
    return {
      title: "Runner lost",
      text: "work after the last turn end lost",
      tip: "Runner lost · the work after the node's last turn end is lost · Relaunch resumes the node from there, on the Runner its provider gives the Run",
      children: (
        <ul className="ri-banner__list" data-testid="interrupted-banner-reason">
          <li>{reason.slice(RUNNER_LOST_PREFIX.length)}</li>
        </ul>
      ),
    };
  }
  // No session ever ran (FP of CORE-399): « Session died » sent the reader
  // looking for one. The fix is the machine's: its binary, then Reopen. Short
  // enough to stay whole on the line of a 480 px panel, beside Reopen.
  if (reason?.startsWith(HARNESS_MISSING_PREFIX)) {
    return {
      title: "Harness missing",
      text: "install it, then Reopen",
      tip: "Harness missing · no session ran · make its binary available on the Runner, then Reopen",
      children: reasonDetail(reason.slice(HARNESS_MISSING_PREFIX.length)),
    };
  }
  if (reason?.startsWith(HARNESS_UNKNOWN_PREFIX)) {
    return {
      title: "Unknown harness",
      text: "pick another, then Reopen",
      tip: "Unknown harness · no session ran · give it a known harness in Edit › Edit for this run, Save, then Reopen",
      children: reasonDetail(reason.slice(HARNESS_UNKNOWN_PREFIX.length)),
    };
  }
  // A delivery that failed is no dead session (CORE-405): its push, refused by
  // the remote, says so; the work stays where the node left it (ADR-0049).
  if (reason?.startsWith(DELIVERY_FAILED_PREFIX)) {
    const detail = reason.slice(DELIVERY_FAILED_PREFIX.length);
    return {
      title: callFailureTitle(deliveryFailureOf(detail)),
      text: "work kept where the node left it",
      children: reasonDetail(detail),
    };
  }
  // The reason goes under the line, whole (FP of CORE-227): on the line, the
  // early-death hint (« it ended within N s of its start; check that its
  // harness is logged in… ») was cut before the half that says what to do.
  // « work presumed intact » only when established (CORE-405): a harness that
  // exited cleanly. A session killed, or exited in error, says how it ended; a
  // session found gone says nothing more than its cause.
  return {
    title: "Session died",
    text: exitedCleanly(reason) ? "work presumed intact" : (abnormalSessionEnd(reason) ?? undefined),
    children: reason ? reasonDetail(reason) : undefined,
  };
}

/**
 * The status banners stacked between the header and the terminal, one tinted
 * line each: awaiting user, stale, stopped, interrupted,
 * skipped, frontmatter retry and the two failed variants.
 */
export default function NodeBanners({
  node,
  isArchived,
  selectedIter,
  selectedIterStatus,
  completionReleased,
  nodeAwaitsOnLatestIter,
  terminalLive,
  terminalSpectating,
  onShowApprove,
  onOpenChildRun,
  onOpenOrchestration,
  failedChildren = 0,
  failedChildId = null,
  killStale,
  restartIteration,
  retry,
  reopen,
  refused,
  runId,
  setAside = null,
  latestPage = null,
}: {
  node: NodeState;
  isArchived?: boolean;
  selectedIter: number;
  selectedIterStatus: NodeStatus;
  completionReleased: boolean;
  nodeAwaitsOnLatestIter: boolean;
  terminalLive: boolean | null;
  terminalSpectating: boolean;
  /** Approve ▾ is on the panel: « Show Approve » brings it to the screen and rings it. */
  onShowApprove?: () => void;
  onOpenChildRun?: (childRunId: string) => void;
  /** A parent node: the waiting banner's Open Orchestration switches to the tab. */
  onOpenOrchestration?: () => void;
  /** The node's failed child runs, read live, and the first of them. */
  failedChildren?: number;
  failedChildId?: string | null;
  killStale: () => void;
  restartIteration: () => void;
  retry: () => void;
  /** The interrupted banner's Retry: of an item that is interrupted, on screen or not. */
  reopen: () => void;
  /** CORE-205: the gestures on this node the caller may not make, and why; they stay, greyed. */
  refused: NodeGestureRefusals;
  runId: string;
  /** ADR-0133: the Run is set aside; its banner shows on a node it set aside. */
  setAside?: SetAside | null;
  /** CORE-628: the newest page the node mounted, which the wait of its latest iteration opens. */
  latestPage?: ListedPageMount | null;
}) {
  const shownAside = !isArchived && node.set_aside === true && selectedIter === node.iter ? setAside : null;
  // While its Reprise is under way or waits for a Runner, that banner says what comes next.
  const asideHidesWait = shownAside != null && shownAside.phase !== "set_aside";
  // A failed node is retried from its banner too.
  const failedActions = !isArchived && (
    <Button size="sm" icon={RotateCcw} data-testid="failed-retry-btn" disabledReason={refused.retry} onClick={retry}>
      Retry
    </Button>
  );
  return (
    <>
      {/* #588 / ADR-0069 — the declared wait, on the iteration on screen. Only
          the latest iteration carries `node.awaiting`; an older awaiting
          iteration (a reaped one) renders the bare shape. A *derived* wait (a
          child awaiting) is a read-time overlay on the node rollup: the latest
          iteration is trusted through `node.awaiting` as well, so the banner
          cannot vanish when the two disagree. */}
      {(selectedIterStatus === "awaiting_user" || nodeAwaitsOnLatestIter) &&
        !completionReleased &&
        !asideHidesWait && (
        <AwaitingBanner
          awaiting={selectedIter === node.iter ? node.awaiting : null}
          terminalLive={terminalLive ?? true}
          terminalSpectating={terminalSpectating}
          onShowApprove={onShowApprove}
          onOpenChildRun={onOpenChildRun}
          onOpenOrchestration={onOpenOrchestration}
          failedChildren={failedChildren}
          failedChildId={failedChildId}
          pageAction={latestPage && selectedIter === node.iter && <OpenNodePageButton page={latestPage} />}
        />
      )}
      {shownAside && <SetAsideBanner runId={runId} setAside={shownAside} />}

      {/* Stale banner — HISTORICAL RUNS ONLY since #469 (ADR-0032 §1).
          Nothing in the daemon marks a live node `stale` any more: the idle
          threshold that produced it killed healthy agents mid `docker build`. This
          block is therefore dead code for every new Run, and kept because Runs
          recorded before #469 still project `stale` and must still render as they
          always did. Do NOT "clean it up", and do not wire a producer back in to
          give it something to show. */}
      {node.status === "stale" && (
        <NodeBanner
          tone="skipped"
          title="Idle 2m+"
          text="outputs incomplete"
          testId="stale-banner"
          actions={
            !isArchived && (
              <>
                <Button size="sm" icon={Square} data-testid="stale-stop-btn" disabledReason={refused.kill} onClick={killStale}>
                  Stop
                </Button>
                <Button
                  size="sm"
                  icon={RotateCcw}
                  data-testid="stale-retry-btn"
                  disabledReason={refused.restart}
                  onClick={restartIteration}
                >
                  Retry
                </Button>
              </>
            )
          }
        />
      )}

      {node.status === "stopped" && (
        <NodeBanner tone="skipped" title="Stopped" text={node.failure_reason ?? undefined} testId="stopped-banner" />
      )}

      {/* Interrupted banner — #598 / ADR-0049. An infra incident killed the
          session (tmux gone, daemon restart, spawn-abort); the work on disk is
          presumed intact and the run is parked, not failed. The one action that
          matters here is Reopen (Relaunch on a lost Runner, which moves it
          elsewhere): it re-drives the interrupted node (the daemon
          reopens the run atomically on the node retry). */}
      {node.status === "interrupted" && (
        <NodeBanner
          tone="awaiting"
          testId="interrupted-banner"
          {...interruptedBanner(node)}
          actions={
            !isArchived && (
              <Button
                size="sm"
                icon={RotateCcw}
                data-testid="interrupted-reopen-btn"
                disabledReason={refused.retry}
                onClick={reopen}
              >
                {retryVerb(node.status, node.failure_reason, "Reopen")}
              </Button>
            )
          }
        />
      )}

      {/* Skipped banner (#620) — a structurally-unreachable node the resilience
          sweep pruned. It never ran, its branch was not taken. The reason reads
          at node level (skip_reason), lifted from the skip event. */}
      {node.status === "skipped" && (
        <NodeBanner tone="skipped" title="Skipped" text={node.skip_reason ?? "branch not taken"} testId="skipped-banner" />
      )}

      {node.status === "running" && (node.frontmatter_retries ?? 0) > 0 && (
        <NodeBanner
          tone="awaiting"
          title="Frontmatter mismatch"
          text="corrective message sent, awaiting retry"
          testId="frontmatter-retry-banner"
        />
      )}

      {/* Failed banner — output-validation variant (#490): the reason
          VERBATIM, then the evidence, one line each. */}
      {node.status === "failed" && isOutputValidationFailure(node) && (
        <NodeBanner
          tone="failed"
          title="Failed"
          text={node.failure_reason ?? undefined}
          testId="output-validation-banner"
          actions={failedActions}
        >
          <ValidationEvidence node={node} />
        </NodeBanner>
      )}

      {/* Failed banner — generic. Same predicate, inverted: two different tests
          here would let both banners fire (or neither). */}
      {node.status === "failed" && !isOutputValidationFailure(node) && (
        <NodeBanner
          tone="failed"
          title="Failed"
          {...failedDetail(node.failure_reason)}
          testId="failed-banner"
          actions={failedActions}
        />
      )}
    </>
  );
}
