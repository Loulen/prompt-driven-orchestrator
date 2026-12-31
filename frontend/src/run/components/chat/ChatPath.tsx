import { useState } from "react";
import { ArrowDown, Repeat } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import { nodeStatusTone } from "../../../shared/ui/kit/statusMeta";
import { STATUS_LABELS } from "../nodeDetail/labels";
import type { RunState } from "../../../shared/generated/RunState";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import type { LoopRegion } from "../../../shared/generated/LoopRegion";
import { CollapseButton } from "../../../shared/ui/PanelRail";
import { outcomeText, readText } from "../../model/branches";
import { useFollowedRunBranches } from "../../store/useRunBranches";
import { conditionPredicates } from "../../model/conditionLabel";
import {
  chatPathOf,
  edgesOfRunState,
  nodeCounter,
  runOperandReader,
  type NodeCounter,
  type PathExit,
  type PathNode,
  type PipelineVariables,
} from "../../model/chatPath";
import type { LoopDecision } from "../../../pipeline/model/loopDecision";
import { wasReached } from "../../model/lastRan";
import { isTerminalRun } from "../../model/runStatus";
import ChatFiles from "./ChatFiles";
import PathCard from "./PathCard";
import PathRunState from "./PathRunState";
import "../../../pipeline/components/canvas.css";

function ExitDetail({ run, exit, variables }: { run: RunState; exit: PathExit; variables?: PipelineVariables }) {
  const value = runOperandReader(run, variables);
  const predicates = conditionPredicates(exit.edge.when, value);
  const answer = exit.answer;
  const read = answer && readText(answer);
  return (
    <div className="chat-path__detail" data-testid="chat-exit-detail">
      {exit.isLimit ? (
        <p>Followed when the loop asks for one more lap and has none left.</p>
      ) : exit.isElse ? (
        <p>Fallback: taken when no other exit of this output matched.</p>
      ) : predicates.length === 0 ? (
        <p>No condition: always taken.</p>
      ) : (
        <ul className="chat-path__preds">
          {predicates.map((p, i) => (
            <li key={i} data-testid="chat-exit-predicate">
              <code>{p.field}</code> {p.op && <span>{p.op}</span>} <code>{p.value}</code>
            </li>
          ))}
        </ul>
      )}
      {answer && (
        <p data-testid="chat-exit-iter">
          {[answer.lap === null ? "In this run" : `Lap ${answer.lap}`, outcomeText(answer), ...(read ? [read] : [])].join(" · ")}
        </p>
      )}
    </div>
  );
}

/**
 * The right zone of Mode Chat (CORE-463, CORE-481 « mini-flux »): a centred
 * column, the node before (« Previous »), the current node (model, effort,
 * duration, cost, with Approve as its foot), then « Next · when it
 * completes »: each exit's condition as the canvas's edge pill above its
 * target, a loop going back as a dashed card with its counter, an exit taken
 * marked so. No guess of where the Run goes. Then the other nodes that
 * started, and the Files. With no node at work (`settled`), the last node that
 * ran has no title and no next node: the sentence on the state of the Run
 * follows it (CORE-757). Reads the Run's pipeline edges (`edges`, from the
 * open Run tab), and the snapshot's own when the tab is not loaded yet.
 */
export default function ChatPath({
  run,
  nodeId,
  iter: shownIter,
  onScreen = false,
  onLive,
  slide,
  edges,
  loops,
  variables,
  counter,
  live,
  settled = false,
  loop = null,
  skipped,
  onSelectNode,
  onCollapse,
  approveSlot,
  titled = true,
}: {
  run: RunState;
  /** The node the Path is about: the current one, the last that ran, or the one on screen; `null` when none ran. */
  nodeId: string | null;
  /** The iteration of the section on screen; the node's own when absent. */
  iter?: number;
  /** It is about the section on screen, not the current node (CORE-489): « On screen », no Approve. */
  onScreen?: boolean;
  /** « Live node »: the thread back to its bottom. */
  onLive?: () => void;
  /** How the mini flow came in: `down` when the reader went up the thread. */
  slide?: { key: string | null; dir: "up" | "down" | null };
  edges: EdgeDef[] | null;
  /** The pipeline's loop regions, which tell the node's own loop apart. */
  loops?: readonly LoopRegion[];
  /** The pipeline's variables, whose defaults the conditions and loop bounds read. */
  variables?: PipelineVariables;
  /** The node's counter, the head's (`nodeCounter`); worked out here when not given. */
  counter?: NodeCounter | null;
  live: boolean;
  /** No node is at work nor waits for the person: the bottom of the thread is about the last that ran. */
  settled?: boolean;
  /** The loop the Run waits a decision on; its buttons follow the sentence. */
  loop?: LoopDecision | null;
  /** « Skipped. » and why, when the node on screen was. */
  skipped?: string;
  /** Read another node: the Sélection moves to it. */
  onSelectNode?: (id: string) => void;
  /** Collapses the Path to its rail (wide screens). */
  onCollapse?: () => void;
  /** The place of Approve, under the current node (`ChatApprove`). */
  approveSlot?: (el: HTMLElement | null) => void;
  /** Its own header (title, collapse); a phone drawer's bar has the title already. */
  titled?: boolean;
}) {
  const [opened, setOpened] = useState<string | null>(null);
  const branches = useFollowedRunBranches(run.run_id);
  // The last node that ran, not one the reader went to.
  const last = settled && !onScreen;
  const at = nodeId ?? "";
  const path = chatPathOf(run, at, edges ?? edgesOfRunState(run), loops, variables, { branches, iter: shownIter, settled: last });
  const state = run.nodes[at];
  const iter = shownIter ?? state?.iter ?? 0;
  // A past iteration counts on the same denominator as the node's latest.
  const shownCounter: NodeCounter | null | undefined =
    state && shownIter !== undefined && shownIter !== state.iter ? nodeCounter(run, at, path, { iter: shownIter, loops, variables }) : counter;
  const status =
    shownIter !== undefined && state && shownIter !== state.iter
      ? (state.iterations.find((i) => i.iter === shownIter)?.status ?? state.status)
      : (state?.status ?? "pending");
  const current: PathNode = {
    id: at,
    name: run.node_defs.find((d) => d.id === at)?.name || at,
    status,
  };
  const exits = last || status === "skipped" ? [] : path.exits;
  const liveButton = onScreen && onLive && (
    <Button
      size="sm"
      tone="ghost"
      icon={ArrowDown}
      onClick={onLive}
      data-testid="chat-path-live"
      title={settled ? "Back to the last node that ran and the state of the Run" : "Back to the live node, at the bottom of the thread"}
    >
      {settled ? "Back to the end" : "Live node"}
    </Button>
  );
  // The other nodes the Run got to (running in parallel, finished, skipped): one click reads them.
  const inPath = new Set([at, ...path.previous.map((p) => p.id), ...exits.map((x) => x.target.id)]);
  const others: PathNode[] = run.node_defs
    .filter((d) => !inPath.has(d.id) && wasReached(run.nodes[d.id]))
    .map((d) => ({ id: d.id, name: d.name || d.id, status: run.nodes[d.id].status }));
  const openedExit = exits.find((x) => x.key === opened) ?? null;

  return (
    <div className="chat-path" data-testid="chat-path">
      {titled && (
        <header className="chat-path__head">
          <h2 className="chat-path__title">Path</h2>
          {liveButton}
          {onCollapse && (
            <CollapseButton
              side="right"
              size="sm"
              label="Collapse the Path"
              kbd="]"
              onCollapse={onCollapse}
              testId="chat-path-collapse"
            />
          )}
        </header>
      )}
      {!titled && liveButton && <div className="chat-path__bar">{liveButton}</div>}
      <div className="chat-path__scroll">
        <div key={slide?.key ?? ""} className="chat-flow" data-slide={slide?.dir ?? undefined} data-last={last || undefined} aria-label="Path of the node" data-testid="chat-flow">
          {path.previous.length > 0 && (
            <section aria-label="Previous" data-testid="chat-path-previous">
              <h3 className="chat-path__title">Previous</h3>
              <div className="chat-flow__row">
                {path.previous.map((p) => (
                  <PathCard key={p.id} run={run} node={p} role="previous" onSelect={onSelectNode} />
                ))}
              </div>
              <div className="chat-flow__edge" aria-hidden="true" />
            </section>
          )}
          {last && nodeId && (
            <section aria-label="Last node that ran" data-testid="chat-path-last">
              <div className="chat-flow__row">
                <div className="chat-flow__current">
                  <PathCard run={run} node={current} role="last" iter={iter} onSelect={onSelectNode} />
                  <div ref={approveSlot} className="chat-flow__approve" data-testid="chat-path-approve" />
                </div>
              </div>
              <div className="chat-flow__edge" aria-hidden="true" />
            </section>
          )}
          {!last && (
            <section aria-label={onScreen ? "On screen" : "Current node"} data-testid="chat-path-current">
              <h3 className="chat-path__title">
                {onScreen ? "On screen" : "Current node"}
                <span className="chat-path__state" data-st={nodeStatusTone(status)} data-testid="chat-path-state">
                  {live && !onScreen ? "live" : STATUS_LABELS[status].toLowerCase()}
                </span>
              </h3>
              <div className="chat-flow__row">
                <div className="chat-flow__current">
                  <PathCard
                    run={run}
                    node={current}
                    role="current"
                    iter={iter}
                    counter={shownCounter === undefined ? nodeCounter(run, at, path, { loops, variables }) : shownCounter}
                  />
                  {!onScreen && <div ref={approveSlot} className="chat-flow__approve" data-testid="chat-path-approve" />}
                  {status === "skipped" && skipped && (
                    <p className="chat-path__why" data-testid="chat-path-skipped">
                      {skipped}
                    </p>
                  )}
                </div>
              </div>
            </section>
          )}
          {exits.length > 0 && (
            <section aria-label="Next, when it completes" data-testid="chat-path-exits">
              <div className="chat-flow__edge chat-flow__edge--split" aria-hidden="true" />
              <h3 className="chat-path__title">Next · when it completes</h3>
              <div className="chat-flow__exits" data-count={Math.min(exits.length, 3)}>
                {exits.map((x) => {
                  const on = opened === x.key;
                  return (
                    <div
                      key={x.key}
                      className="chat-flow__exit"
                      data-testid="chat-exit"
                      data-open={on || undefined}
                      data-else={x.isElse || undefined}
                      data-taken={x.taken || undefined}
                    >
                      <div className="chat-flow__stub" aria-hidden="true" />
                      <button
                        type="button"
                        className="cv-pill chat-flow__cond"
                        data-else={x.isElse || undefined}
                        data-limit={x.isLimit || undefined}
                        data-selected={on || undefined}
                        aria-expanded={on}
                        title={x.label}
                        data-testid="chat-exit-condition"
                        onClick={() => setOpened(on ? null : x.key)}
                      >
                        {x.label}
                      </button>
                      <div className="chat-flow__stub chat-flow__stub--arrow" aria-hidden="true" />
                      {x.loop ? (
                        <button
                          type="button"
                          className="chat-flow__loop"
                          title={`Back to ${x.target.name}, lap ${x.loop}`}
                          onClick={onSelectNode ? () => onSelectNode(x.target.id) : undefined}
                          data-testid="chat-exit-loop"
                        >
                          <Repeat size={12} strokeWidth={1.5} aria-hidden />
                          <span className="chat-flow__loopname">{x.target.name}</span>
                          <span className="chat-path__pill">{x.loop}</span>
                        </button>
                      ) : (
                        <PathCard run={run} node={x.target} role="next" onSelect={onSelectNode} />
                      )}
                      {x.answer && x.taken && (
                        <span className="chat-path__pill chat-flow__taken" data-testid="chat-exit-taken">
                          {outcomeText(x.answer)}
                        </span>
                      )}
                    </div>
                  );
                })}
              </div>
              {openedExit && <ExitDetail run={run} exit={openedExit} variables={variables} />}
            </section>
          )}
        </div>
        {(last || loop || isTerminalRun(run.status)) && <PathRunState run={run} loop={loop} />}
        {others.length > 0 && (
          <section aria-label="Other nodes" data-testid="chat-path-others" className="chat-path__others">
            <h3 className="chat-path__title">Other nodes</h3>
            {others.map((p) => (
              <div key={p.id} className="chat-path__cardwrap">
                <PathCard run={run} node={p} role="other" onSelect={onSelectNode} />
              </div>
            ))}
          </section>
        )}
        {nodeId && <ChatFiles runId={run.run_id} nodeId={nodeId} iter={iter} live={live} />}
      </div>
    </div>
  );
}
