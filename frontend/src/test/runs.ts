import type { RetryPreviewResult } from "../run/api/nodes";
import type { NodeState } from "../shared/generated/NodeState";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import type { RunState } from "../shared/generated/RunState";

/** `09:30` on 23 December 2026, half an hour before the page opens. */
export const clock = (time: string) => `2026-12-23T${time}:00Z`;

/** A node of a Run on its lap `iter`: `running` since 09:50, ended at 09:58 when it is over. */
export function step(status: NodeStatus, over: Partial<NodeState> = {}): NodeState {
  const begun = status !== "pending" && status !== "waiting" && status !== "skipped";
  const over_ = begun && status !== "running" && status !== "awaiting_user";
  return {
    node_id: "", status, iter: begun ? 1 : 0, iterations: [], failure_reason: null, frontmatter_retries: 0,
    started_at: begun ? clock("09:50") : null, completed_at: over_ ? clock("09:58") : null, ...over,
  };
}
/** What a node or a Run cost, all of it read. */
export const spent = (usd: number | null, over: object = {}) => ({ usd, form: "reported", reported_in_usd: true, partial: false, executions: 1, readable_executions: 1, ...over }) as NonNullable<NodeState["cost"]>;

/** What a Retry would undo, as the daemon says it: `affected` nodes reset, and the sessions it ends, `impl 1` for the lap 1 of `impl`. */
export const undoes = (affected = 0, ...sessions: string[]): RetryPreviewResult => ({
  downstream: [], affected_count: affected, with_artifacts: [], sessions_ended: sessions.map((s) => ({ node_id: s.split(" ")[0], iter: Number(s.split(" ")[1]) })),
});

/** A Run with nothing but its nodes: `runOf({ a: step("running") })`. */
export const runOf = (nodes: Record<string, NodeState> = {}, over: Partial<RunState> = {}): RunState => ({
  run_id: "r1", status: "running", pipeline_name: "flow", input: null, started_at: clock("09:45"), completed_at: null,
  nodes: Object.fromEntries(Object.entries(nodes).map(([id, n]) => [id, { ...n, node_id: id }])),
  edges: [], node_defs: [], loop_states: {}, foreach_states: {}, collection_states: {}, switch_states: {}, sandbox: "off", sessions_spawned: 1, ...over,
}) as RunState;
