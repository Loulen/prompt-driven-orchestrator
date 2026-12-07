/**
 * CORE-463, CORE-481: the Path of Mode Chat, from fixtures of a RunState: the
 * node before, the current node, the exits (« Next · when it completes ») with
 * their readable condition as an edge pill and its detail, no guess of the
 * exit, the collapse, and the Files (Current / All, an expected output dashed).
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import type { RunState } from "../../../shared/generated/RunState";

const fetchNodeIO = vi.fn();
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchNodeIO: (...args: unknown[]) => fetchNodeIO(...args),
}));

const { default: ChatPath } = await import("./ChatPath");

const edge = (from: string, to: string, extra: Partial<EdgeDef> = {}): EdgeDef =>
  ({ source: { node: from, port: "out" }, target: { node: to, port: "in" }, ...extra }) as EdgeDef;

const edges = [
  edge("impl", "test"),
  edge("test", "ship", { when: { verdict: { eq: "Pass" } } }),
  edge("test", "impl", { when: { verdict: { eq: "Fail" } } }),
  edge("test", "end", { else: true }),
];

function st(id: string, status: string, extra: object = {}) {
  return {
    node_id: id,
    status,
    iter: 1,
    // `impl` ran before the others: an exit back to it is a loop.
    started_at: status === "pending" ? null : `2026-01-01T00:0${id === "impl" ? 0 : 1}:00Z`,
    completed_at: status === "completed" ? "2026-01-01T00:01:00Z" : null,
    iterations: [{}, {}],
    agent: { model: "sonnet-5.5", effort: "medium" },
    ...extra,
  };
}

const run = {
  run_id: "r1",
  status: "running",
  node_defs: ["impl", "test", "ship"].map((id) => ({ id, name: `Node ${id}`, node_type: "agent" })),
  nodes: { impl: st("impl", "completed"), test: st("test", "running"), ship: st("ship", "pending") },
  end_node: { id: "end", ports: [] },
  edges: [],
  loop_states: {
    l: { loop_node_id: "l", current_iter: 2, max_iter: 5, break_received: false, done: false },
  },
} as unknown as RunState;

const file = (path: string) => ({ path, exists: true, size: 100, frontmatter: null });

function renderPath() {
  return render(
    <ChatPath run={run} nodeId="test" edges={edges} live={false} />,
  );
}

beforeEach(() => {
  fetchNodeIO.mockReset();
  fetchNodeIO.mockImplementation((_r: string, _n: string, iter: number) =>
    Promise.resolve({
      inputs: [{ port: "brief", repeated: false, files: [file("in/brief.md")] }],
      outputs: [
        { port: "report", repeated: false, files: [file(`out/report-${iter}.md`)] },
        { port: "verdict", repeated: false, files: [], missing: true },
      ],
    }),
  );
});

describe("ChatPath", () => {
  it("shows the previous node, the current one and the exits with their conditions", () => {
    renderPath();
    expect(screen.getByTestId("chat-path-previous")).toHaveTextContent("Node impl");
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent("Node test");
    expect(screen.getByTestId("chat-path-meta")).toHaveTextContent("sonnet-5.5");
    const labels = screen.getAllByTestId("chat-exit-condition").map((b) => b.textContent);
    expect(labels).toEqual(["Verdict = Pass", "Verdict = Fail", "else"]);
    expect(screen.getByTestId("chat-exit-loop")).toHaveTextContent("Node impl2/5");
    expect(screen.getByTestId("chat-path-exits")).toHaveTextContent("Next · when it completes");
  });

  it("counts the current node as its loop card does, not as its iterations (CORE-484)", () => {
    renderPath();
    // `test` ran twice, its loop is at lap 2 of 5: the card reads the lap, as the loop card.
    expect(screen.getByTestId("chat-path-iter")).toHaveTextContent("2/5");
    expect(screen.getByTestId("chat-exit-loop")).toHaveTextContent("2/5");
  });

  it("leaves its title to the phone drawer's bar: « Path » once (CORE-484)", () => {
    render(<ChatPath run={run} nodeId="test" edges={edges} live={false} titled={false} />);
    expect(screen.getByTestId("chat-path")).not.toHaveTextContent(/^Path/);
    expect(screen.queryByRole("heading", { name: "Path" })).toBeNull();
  });

  it("draws each condition as the canvas's edge pill, above its target", () => {
    renderPath();
    const exits = screen.getAllByTestId("chat-exit");
    expect(exits).toHaveLength(3);
    const pill = within(exits[0]).getByTestId("chat-exit-condition");
    expect(pill).toHaveClass("cv-pill");
    expect(exits[0]).toHaveTextContent("Node ship");
    expect(within(exits[2]).getByTestId("chat-exit-condition")).toHaveAttribute("data-else");
  });

  it("guesses no exit: nothing reads « likely »", () => {
    renderPath();
    expect(screen.queryByTestId("chat-exit-likely")).toBeNull();
    expect(screen.getByTestId("chat-path")).not.toHaveTextContent(/likely/i);
  });

  it("gives Approve its place under the current node", () => {
    const slot = vi.fn();
    render(<ChatPath run={run} nodeId="test" edges={edges} live={false} approveSlot={slot} />);
    const place = screen.getByTestId("chat-path-approve");
    expect(slot).toHaveBeenCalledWith(place);
    expect(screen.getByTestId("chat-path-current")).toContainElement(place);
  });

  it("opens the detail of a condition on click: predicates, last value, iteration", () => {
    renderPath();
    expect(screen.queryByTestId("chat-exit-detail")).toBeNull();
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(screen.getByTestId("chat-exit-predicate")).toHaveTextContent("verdict eq Pass");
    // Not evaluated yet: no last value, no iteration.
    expect(screen.queryByTestId("chat-exit-last-value")).toBeNull();
    expect(screen.queryByTestId("chat-exit-iter")).toBeNull();
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(screen.queryByTestId("chat-exit-detail")).toBeNull();
  });

  it("shows the last evaluated value once the node has been evaluated", () => {
    const done = {
      ...run,
      nodes: { ...run.nodes, test: st("test", "completed"), ship: st("ship", "running") },
    } as unknown as RunState;
    render(<ChatPath run={done} nodeId="test" edges={edges} live={false} />);
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(screen.getByTestId("chat-exit-last-value")).toHaveTextContent("verdict = Pass");
    expect(screen.getByTestId("chat-exit-iter")).toHaveTextContent("Iteration 1 · taken");
    expect(screen.getByTestId("chat-exit-taken")).toBeInTheDocument();
  });

  it("explains the fallback exit", () => {
    renderPath();
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[2]);
    expect(screen.getByTestId("chat-exit-detail")).toHaveTextContent("no other exit");
  });

  it("lists the Files, an unwritten output dashed as expected, and switches Current / All", async () => {
    renderPath();
    await waitFor(() => expect(screen.getByTestId("chat-file-expected")).toHaveTextContent("verdict"));
    expect(screen.getByTestId("chat-files-inputs")).toHaveTextContent("brief");
    expect(fetchNodeIO).toHaveBeenCalledTimes(1);
    expect(fetchNodeIO).toHaveBeenLastCalledWith("r1", "test", 1);

    fireEvent.click(screen.getByRole("radio", { name: /All/ }));
    await waitFor(() => expect(fetchNodeIO).toHaveBeenCalledWith("r1", "test", 0));
    expect(fetchNodeIO).toHaveBeenCalledWith("r1", "test", 1);
  });

  it("collapses to its rail from its header's button", () => {
    const collapse = vi.fn();
    render(<ChatPath run={run} nodeId="test" edges={edges} live={false} onCollapse={collapse} />);
    expect(screen.queryByTestId("chat-path-open-canvas")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Collapse the Path" }));
    expect(collapse).toHaveBeenCalledTimes(1);
  });
});
