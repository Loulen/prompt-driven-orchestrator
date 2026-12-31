import { RotateCcw, Square } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import NodeBanner from "./NodeBanner";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { NodeStatus } from "../../../shared/generated/NodeStatus";
import AwaitingBanner from "./AwaitingBanner";
import InterruptedBanner from "./InterruptedBanner";
import SetAsideBanner from "./SetAsideBanner";
import ValidationEvidence from "./ValidationEvidence";
import type { SetAside } from "../../../shared/generated/SetAside";
import { isOutputValidationFailure, retryVerb } from "../../model/nodeStatus";
import type { NodeGestureRefusals } from "./types";
import type { ListedPageMount } from "../../../platform/api/pages";
import { OpenNodePageButton } from "../../../platform/components/NodePagesSection";

// The prefix of a node whose harness exited on its dialog at start
// (`harness_dialog_exit: <what it asked>`, CORE-400).
const HARNESS_DIALOG_EXIT_PREFIX = "harness_dialog_exit: ";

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
        <InterruptedBanner
          node={node}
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
