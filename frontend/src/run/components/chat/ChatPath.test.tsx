/**
 * CORE-463: the Path of Mode Chat, from fixtures of a RunState: the node
 * before, the current node, the exits with their readable condition and its
 * detail, and the Files (Current / All, an expected output dashed).
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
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
    <ChatPath run={run} nodeId="test" edges={edges} live={false} onOpenCanvas={() => {}} />,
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
    expect(screen.getByTestId("chat-exit-likely")).toBeInTheDocument();
    expect(screen.getByTestId("chat-exit-loop")).toHaveTextContent("2/5");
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
    render(<ChatPath run={done} nodeId="test" edges={edges} live={false} onOpenCanvas={() => {}} />);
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

  it("opens the whole pipeline", () => {
    const open = vi.fn();
    render(<ChatPath run={run} nodeId="test" edges={edges} live={false} onOpenCanvas={open} />);
    fireEvent.click(screen.getByTestId("chat-path-open-canvas"));
    expect(open).toHaveBeenCalled();
  });
});
