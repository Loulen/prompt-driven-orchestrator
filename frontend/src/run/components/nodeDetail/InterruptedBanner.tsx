import { useLayoutEffect, useRef, type ReactNode } from "react";
import { RotateCcw } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import NodeBanner from "./NodeBanner";
import type { NodeState } from "../../../shared/generated/NodeState";
import {
  abnormalSessionEnd,
  callFailureTitle,
  deliveryFailureOf,
  exitedCleanly,
  lostItsRunner,
  reopensByRetry,
  retryVerb,
  RUNNER_LOST_PREFIX,
} from "../../model/nodeStatus";
import type { NodeGestureRefusals } from "./types";

// The prefix the daemon puts on a merge-back conflict's interruption reason
// (`merge_conflict: <detail>`, #601).
const MERGE_CONFLICT_PREFIX = "merge_conflict: ";
// The prefix of a harness whose binary is absent from the Runner or the sandbox
// image (`harness_binary_missing: <detail>`, #708, CORE-399).
const HARNESS_MISSING_PREFIX = "harness_binary_missing: ";
// The prefix of a harness PDO does not know (`harness_unknown: <detail>`).
const HARNESS_UNKNOWN_PREFIX = "harness_unknown: ";
// The prefix of a node whose delivery failed (`delivery_failed: <detail>`, #654).
const DELIVERY_FAILED_PREFIX = "delivery_failed: ";
// The prefixes of a node interrupted because its outputs did not validate: a
// `script` node at once, an agent after its frontmatter retry (ADR-0049).
const AGENT_OUTPUTS_REFUSED_PREFIX = "frontmatter_retry_exhausted: ";
const OUTPUTS_REFUSED_PREFIXES = ["script_validation_failed: ", AGENT_OUTPUTS_REFUSED_PREFIX];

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
export function ValidationEvidence({ node }: { node: NodeState }) {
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
      text: reason.startsWith(AGENT_OUTPUTS_REFUSED_PREFIX) ? "Reopen: the agent fixes them" : "fix them, then Reopen",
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
  // No session started (FP of CORE-399), at the launch or at a Reopen: « Session died » sent the reader
  // looking for one. The fix is the machine's: its binary, then Reopen. Short
  // enough to stay whole on the line of a 480 px panel, beside Reopen.
  if (reason?.startsWith(HARNESS_MISSING_PREFIX)) {
    return {
      title: "Harness missing",
      text: "install it, then Reopen",
      tip: "Harness missing · no session started · make its binary available on the Runner, then Reopen",
      children: reasonDetail(reason.slice(HARNESS_MISSING_PREFIX.length)),
    };
  }
  if (reason?.startsWith(HARNESS_UNKNOWN_PREFIX)) {
    return {
      title: "Unknown harness",
      text: "pick another, then Reopen",
      tip: "Unknown harness · no session started · give it a known harness in Edit › Edit for this run, Save, then Reopen",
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
 * The banner of a node an incident or a refusal interrupted (ADR-0049): the
 * Run is parked, not failed. Its one action is Reopen, which takes the
 * conversation of its agent up again (Relaunch on a lost Runner, which moves
 * the node elsewhere); the daemon reopens the Run with it.
 */
export default function InterruptedBanner({
  node,
  isArchived,
  isScript,
  reopen,
  refused,
}: {
  node: NodeState;
  isArchived?: boolean;
  isScript: boolean;
  reopen: () => void;
  refused: NodeGestureRefusals;
}) {
  return (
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
            disabledReason={reopensByRetry(node, isScript) ? refused.retry : refused.recover}
            onClick={reopen}
          >
            {retryVerb(node.status, node.failure_reason, "Reopen")}
          </Button>
        )
      }
    />
  );
}
