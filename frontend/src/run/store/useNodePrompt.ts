import { useEffect, useState } from "react";
import type { NodeState } from "../../shared/generated/NodeState";
import { ApiError } from "../../shared/http/client";
import { fetchPrompt } from "../api/nodes";
import { iterationIsLive, lapNeverStarted } from "../model/iterationDuration";
import { skippedUnrun } from "../model/lastRan";
import { iterationStartOnShow, iterationStatusOnShow } from "../model/nodeStatus";

/** How often a live iteration's prompt is asked for again while it is not there. */
const PROMPT_RETRY_MS = 2000;

/** The prompt of the iteration on screen: its text once read, or `missing`
 *  when there is none to read. Neither while it is being read. */
export interface NodePrompt {
  text: string | null;
  missing: boolean;
}

const UNREAD: NodePrompt = { text: null, missing: false };
const MISSING: NodePrompt = { text: null, missing: true };

/**
 * The rendered prompt of iteration `iter` of the node, never another's: what
 * was read belongs to one start of one iteration, and is read again on a new
 * one. A lap whose launch failed has none (CORE-684), nor has one skipped
 * without running.
 *
 * The daemon writes the prompt just after it records the start, so a live
 * iteration without its prompt is asked again, and once more when it settles.
 *
 * #315: the prompt lives in the node's working dir, which is destroyed on
 * archive and is not among the preserved set (ADR-0020 keeps artifacts +
 * pipeline.yaml + pipeline.prompts/). An archived run would always answer 404:
 * nothing is asked, and the panel shows an honest note.
 */
export function useNodePrompt(runId: string, node: NodeState, iter: number, isArchived?: boolean): NodePrompt {
  const [read, setRead] = useState<{ of: string; prompt: NodePrompt } | null>(null);
  const nodeId = node.node_id;
  const of = `${runId}/${nodeId}/${iter}@${iterationStartOnShow(node, iter)}`;
  const current = iter === node.iter;
  const row = node.iterations?.find((it) => it.iter === iter) ?? node;
  const unrun = skippedUnrun({
    status: iterationStatusOnShow(node, iter),
    startedAt: row.started_at,
    completedAt: row.completed_at,
  });
  const neverStarted = unrun || lapNeverStarted(node, iter);
  const live = iterationIsLive(iterationStatusOnShow(node, iter));
  const asked = !isArchived && !neverStarted && !(current && node.status === "pending");

  useEffect(() => {
    if (!asked) return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const load = () => {
      fetchPrompt(runId, nodeId, iter).then(
        (text) => {
          if (!cancelled) setRead({ of, prompt: { text, missing: false } });
        },
        (e: unknown) => {
          if (cancelled) return;
          if (live) timer = setTimeout(load, PROMPT_RETRY_MS);
          else if (e instanceof ApiError && e.status === 404) {
            // The text already read of this start stays.
            setRead((was) => (was?.of === of && was.prompt.text !== null ? was : { of, prompt: MISSING }));
          }
        },
      );
    };
    load();
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [runId, nodeId, iter, of, live, asked]);

  if (neverStarted) return MISSING;
  return read?.of === of ? read.prompt : UNREAD;
}
