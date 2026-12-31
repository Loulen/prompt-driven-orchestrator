/**
 * CORE-757: what the Mode Chat shows of a Run with no node at work: the last
 * node that ran, how the Run ended, the decision on a loop out of laps, and a
 * skipped node with its reason. No prompt is ever requested here.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import type { NodeStatus } from "../../../shared/generated/NodeStatus";
import type { RunState } from "../../../shared/generated/RunState";
import { resetArchivedRunRows } from "../../store/runsList/archivedRunRows";
import { loopDecision } from "../../../pipeline/model/loopDecision";
import { closed, loopPipeline, outOfLaps } from "../../../pipeline/model/loopDecision.fixture";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const fetchTranscriptPage = vi.fn();
vi.mock("../../api/transcript", () => ({
  fetchTranscriptPage: (...args: unknown[]) => fetchTranscriptPage(...args),
  fetchToolCallDetail: vi.fn(),
}));
const fetchPrompt = vi.fn();
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchPrompt: (...args: unknown[]) => fetchPrompt(...args),
  fetchNodeIO: async () => ({ inputs: [], outputs: [], live: [] }),
}));
const fetchRunBranches = vi.fn();
const fetchArchivedRuns = vi.fn();
vi.mock("../../api/runs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRunBranches: (id: string) => fetchRunBranches(id),
  fetchArchivedRuns: (query: string) => fetchArchivedRuns(query),
}));
const bumpRegion = vi.fn();
vi.mock("../../api/commands", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  bumpRegion: (...args: unknown[]) => bumpRegion(...args),
}));

const { default: ChatModePage } = await import("./ChatModePage");

const at = (min: number) => `2026-12-30T14:${String(min).padStart(2, "0")}:00Z`;
type Lap = [NodeStatus, number];

/** A node through its laps, each started at a minute; a skip starts and ends at once. */
function node(id: string, laps: Lap[], extra: object = {}) {
  const rows = laps.map(([status, min], i) => ({
    iter: i + 1,
    status,
    started_at: at(min),
    completed_at: status === "running" ? null : at(status === "skipped" ? min : min + 1),
  }));
  const last = rows[rows.length - 1];
  return {
    node_id: id, status: last.status, iter: last.iter, started_at: last.started_at, completed_at: last.completed_at,
    failure_reason: null, frontmatter_retries: 0, iterations: rows, ...extra,
  };
}

const edge = (from: string, to: string, extra: object = {}) =>
  ({ source: { node: from, port: "out" }, target: { node: to, port: "in" }, ...extra }) as EdgeDef;
const EDGES = [
  edge("impl", "test"),
  edge("test", "fix", { when: { verdict: { eq: "FAIL" } } }),
  edge("test", "end", { when: { verdict: { eq: "PASS" } } }),
];
const DEAD = "structurally unreachable: every incoming edge to 'fix' is dead (its producing branch was not taken)";
const FIX_SKIPPED = node("fix", [["skipped", 5]], { pruned: true, skip_reason: DEAD });

function run(status: string, nodes: ReturnType<typeof node>[], over: object = {}, type = "agent"): RunState {
  return {
    run_id: "r1",
    name: "Fix the date format",
    pipeline_name: "Test and fix",
    status,
    started_at: at(0),
    node_defs: [["impl", "Implementer"], ["test", "Tester"], ["fix", "Fixer"]].map(([id, name]) => ({ id, name, node_type: type })),
    nodes: Object.fromEntries(nodes.map((n) => [n.node_id, n])),
    end_node: { id: "end", ports: [] },
    edges: [],
    loop_states: {},
    ...over,
  } as unknown as RunState;
}
const RAN = [node("impl", [["completed", 1]]), node("test", [["completed", 3]])];
const completed = (type?: string) => run("completed", [...RAN, FIX_SKIPPED], {}, type);

const lap = (n: number | null, outcome: string, value: string) => ({
  lap: n, outcome, forced: false, read: [{ field: "verdict", value }], reason: null,
});
const branch = (from: string, to: string, laps: object[]) => ({
  source_node: from, source_ports: ["out"], target_node: to, target_port: "in", laps, waits_for: [],
});

type Props = Parameters<typeof ChatModePage>[0];
const page = (r: RunState, over: Partial<Props> = {}) => (
  <ChatModePage run={r} selectedNodeId={null} runsPane={null} edges={EDGES} onOpenCanvas={() => {}} onSelectNode={() => {}} {...over} />
);
const flow = () => screen.getByTestId("chat-flow");
const names = (testId: string) =>
  within(screen.getByTestId(testId)).getAllByTestId("chat-path-pick").map((c) => c.dataset.node);

beforeEach(() => {
  resetArchivedRunRows();
  fetchArchivedRuns.mockReset().mockResolvedValue({ runs: [] });
  fetchPrompt.mockReset().mockResolvedValue("");
  bumpRegion.mockReset().mockResolvedValue({ run_status: "running", spawned: [{ node_id: "coder", iter: 6 }] });
  fetchRunBranches.mockReset().mockResolvedValue({
    edges: [
      branch("impl", "test", [{ ...lap(null, "taken", ""), read: [] }]),
      branch("test", "fix", [lap(null, "not_taken", "PASS")]),
      branch("test", "end", [lap(null, "taken", "PASS")]),
    ],
  });
  fetchTranscriptPage.mockReset().mockResolvedValue({ available: false, harness: null, entries: [], total: 0, messages: 0, tool_calls: 0 });
});

describe("the Path of a Run with no node at work", () => {
  it.each([
    ["completed", {}, "The Run reached End"],
    ["halted", { failure_reason: "cancelled" }, "The Run was cancelled"],
    ["failed", {}, "The Run failed"],
    ["awaiting_user", {}, "The Run waits for you"],
    // Ended by the pipeline itself, nobody cancelled it.
    ["halted", { failure_reason: "too many errors" }, "The Run was halted"],
    ["skipped", {}, "The Run was skipped"],
  ])("%s %o: the last node that ran, then « %s »", (status, over, sentence) => {
    render(page(run(status, [...RAN, FIX_SKIPPED], over)));
    expect(screen.getByTestId("chat-run-end")).toHaveTextContent(sentence);
    expect(names("chat-path-previous")).toEqual(["impl"]);
    expect(names("chat-path-last")).toEqual(["test"]);
    expect(flow()).not.toHaveTextContent(/Current node|Next/);
    expect(screen.queryByTestId("chat-path-exits")).toBeNull();
    // The head names that node too.
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Tester");
  });

  it("in a loop, the node of the last lap, whatever its place in the pipeline", () => {
    const looped = [
      node("impl", [["completed", 1], ["completed", 5]]),
      node("test", [["completed", 3], ["skipped", 7]], { skip_reason: "no spec" }),
    ];
    render(page(run("completed", looped)));
    expect(names("chat-path-last")).toEqual(["impl"]);
  });

  it("leaves out of « Previous » a node whose branch was not taken", async () => {
    const joined = [...EDGES, edge("impl", "ship"), edge("fix", "ship"), edge("test", "ship")];
    const r = run("completed", [...RAN, FIX_SKIPPED, node("ship", [["completed", 8]])]);
    r.node_defs.push({ id: "ship", name: "Ship", node_type: "agent" } as never);
    fetchRunBranches.mockResolvedValue({
      edges: [branch("impl", "ship", [lap(null, "not_taken", "x")]), branch("fix", "ship", []), branch("test", "ship", [lap(null, "taken", "PASS")])],
    });
    render(page(r, { edges: joined }));
    expect(names("chat-path-last")).toEqual(["ship"]);
    await waitFor(() => expect(names("chat-path-previous")).toEqual(["test"]));
    expect(names("chat-path-others")).toEqual(["impl", "fix"]);
  });

  it.each([
    ["waiting_for_runner", "The Run waits for a Runner"],
    ["preparing", "The Run is being prepared"],
    ["halted", "The Run was cancelled"],
  ])("%s before any node ran: its state, no node", (status, sentence) => {
    render(page(run(status, [], { failure_reason: "cancelled" })));
    expect(screen.getByTestId("chat-run-end")).toHaveTextContent(sentence);
    expect(within(screen.getByTestId("chat-path")).queryByTestId("node-card")).toBeNull();
    expect(screen.queryByTestId("chat-files")).toBeNull();
  });

  /** A node that waits for a session slot: its lap has no row, its times are those of the lap before. */
  const queued = (id: string, ran: Lap[] = [], status: NodeStatus = "waiting") => {
    const rows = ran.length ? node(id, ran) : null;
    return { ...node(id, [["pending", 0]]), status, iter: ran.length + 1, started_at: rows?.started_at ?? null, completed_at: null, iterations: rows?.iterations ?? [] } as unknown as ReturnType<typeof node>;
  };

  it.each([
    ["halted", queued("impl"), "The Run was cancelled"],
    ["running", queued("impl"), "The Run waits for a free session slot"],
    // Stopped with the Run, by its cancel or its archive, before its first session.
    ["halted", queued("impl", [], "stopped"), "The Run was cancelled"],
    ["archived", { ...queued("impl", [], "stopped"), iterations: [{ iter: 1, status: "stopped", started_at: null, completed_at: at(2) }] }, "The Run was archived"],
  ])("%s while its first node waited for a session slot: its state, no node", (status, impl, sentence) => {
    render(page(run(status as string, [impl as ReturnType<typeof node>], { failure_reason: "cancelled" })));
    expect(screen.getByTestId("chat-run-end")).toHaveTextContent(sentence as string);
    expect(within(screen.getByTestId("chat-path")).queryByTestId("node-card")).toBeNull();
  });

  it("does not list before a loop's node the next one, which waits for its first slot", () => {
    const looped = [edge("impl", "test"), edge("test", "impl")];
    const { rerender } = render(page(run("running", [node("impl", [["completed", 1]]), queued("test")]), { edges: looped }));
    expect(names("chat-path-last")).toEqual(["impl"]);
    expect(screen.queryByTestId("chat-path-previous")).toBeNull();
    expect(screen.queryByTestId("chat-path-others")).toBeNull();
    // At lap 2 it did run, and led there.
    rerender(page(run("running", [node("impl", [["completed", 1], ["completed", 5]]), queued("test", [["completed", 3]])]), { edges: looped }));
    expect(names("chat-path-last")).toEqual(["impl"]);
    expect(names("chat-path-previous")).toEqual(["test"]);
  });

  it("a Run whose nodes are not known yet says its state too", () => {
    render(page(run("waiting_for_runner", [], { node_defs: [] })));
    expect(screen.getByTestId("chat-run-end")).toHaveTextContent("The Run waits for a Runner");
  });

  it("an archived Run says how it ended", async () => {
    fetchArchivedRuns.mockResolvedValue({ runs: [{ run_id: "r1", archived_from: "completed" }] });
    render(page(run("archived", RAN)));
    expect(screen.getByTestId("chat-run-end")).toHaveTextContent("The Run was archived");
    await waitFor(() => expect(screen.getByTestId("chat-run-end")).toHaveTextContent("The Run reached End"));
  });

  it("keeps « Current node » and no sentence while a node works or waits for the person", () => {
    const { rerender } = render(page(run("running", [RAN[0], node("test", [["running", 3]])])));
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node\s*live/);
    expect(screen.queryByTestId("chat-run-end")).toBeNull();
    rerender(page(run("awaiting_user", [RAN[0], node("test", [["awaiting_user", 3]])])));
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node\s*live/);
    expect(screen.queryByTestId("chat-run-end")).toBeNull();
  });
});

describe("a loop out of laps, from the Path", () => {
  const show = (r: RunState) =>
    render(page(r, { edges: loopPipeline().edges, loops: loopPipeline().loops, loop: loopDecision(loopPipeline(), r, "review-loop") }));
  const idle = () => {
    const r = outOfLaps();
    r.nodes.docs!.status = "completed";
    return r;
  };

  it("offers the three buttons of the banner under the sentence, and « Add laps… » works", async () => {
    show(idle());
    const end = screen.getByTestId("chat-run-end");
    expect(end).toHaveTextContent("The Run waits for you");
    expect(end).toHaveTextContent("Loop out of laps");
    expect(within(end).getByTestId("loop-continue")).toHaveTextContent("Continue to Ship");
    expect(within(end).getByTestId("loop-cancel-run")).toBeInTheDocument();
    fireEvent.click(within(end).getByTestId("loop-add-laps"));
    fireEvent.keyDown(screen.getByTestId("add-laps-input"), { key: "Enter" });
    await waitFor(() => expect(bumpRegion).toHaveBeenCalledWith("run-1", "review-loop", 1));
  });

  it("offers them under the node at work beside the loop", () => {
    show(outOfLaps());
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node.*Docs/);
    expect(within(screen.getByTestId("chat-run-end")).getByTestId("loop-decision")).toBeInTheDocument();
  });

  it("says a loop closed by hand is closed", () => {
    show(closed(idle()));
    expect(screen.getByTestId("chat-run-end")).toHaveTextContent("Loop closed");
  });
});

describe("a skipped node", () => {
  const WHY = "Skipped. The branch from Tester was not taken (verdict = PASS).";

  it("says so in the thread, with its reason, and reads neither its transcript nor its prompt", async () => {
    render(page(completed()));
    const section = screen.getAllByTestId("chat-node-section").find((s) => s.dataset.node === "fix")!;
    await waitFor(() => expect(section).toHaveTextContent(WHY));
    expect(section).not.toHaveTextContent("No message");
    await waitFor(() => expect(fetchTranscriptPage).toHaveBeenCalled());
    expect(fetchTranscriptPage.mock.calls.filter((c) => c[1] === "fix")).toEqual([]);
    expect(fetchPrompt).not.toHaveBeenCalled();
  });

  it.each(["agent", "script"])("opened by hand (%s), shows « skipped » and its reason in the Path, and a way back", async (type) => {
    render(page(completed(type), { selectedNodeId: "fix" }));
    const card = screen.getByTestId("chat-path-current");
    expect(card).toHaveTextContent(/On screen\s*skipped/);
    expect(card).toHaveTextContent("Fixer");
    await waitFor(() => expect(within(card).getByTestId("chat-path-skipped")).toHaveTextContent(WHY));
    expect(screen.queryByTestId("chat-path-exits")).toBeNull();
    expect(fetchPrompt).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId("chat-path-live"));
    expect(names("chat-path-last")).toEqual(["test"]);
  });

  it("gives way to the section on screen once the reader scrolls", () => {
    render(page(completed(), { selectedNodeId: "fix" }));
    act(() => void fireEvent.wheel(screen.getByTestId("conversation-scroll")));
    expect(screen.queryByTestId("chat-path-skipped")).toBeNull();
  });

  it("says a script node was skipped where its conversation would be", async () => {
    render(page(completed("script"), { selectedNodeId: "fix" }));
    await waitFor(() => expect(screen.getByTestId("chat-thread")).toHaveTextContent(WHY));
  });

  it("keeps the daemon's words for a required input that never came", () => {
    const fix = node("fix", [["skipped", 5]], { pruned: true, skip_reason: "required input 'spec' of 'fix' is unreachable" });
    render(page(run("completed", [...RAN, fix]), { selectedNodeId: "fix" }));
    expect(screen.getByTestId("chat-path-skipped")).toHaveTextContent("Skipped. Required input 'spec' of 'fix' is unreachable.");
  });
});
