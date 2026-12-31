/**
 * CORE-463, CORE-481: the Path of Mode Chat, from fixtures of a RunState: the
 * node before, the current node, the exits (« Next · when it completes ») with
 * their readable condition as an edge pill and its detail, no guess of the
 * exit, the collapse, and the Files (Current / All, an expected output dashed).
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import type { LapBranch } from "../../../shared/generated/LapBranch";
import type { RunState } from "../../../shared/generated/RunState";

const fetchNodeIO = vi.fn();
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchNodeIO: (...args: unknown[]) => fetchNodeIO(...args),
}));

const fetchRunBranches = vi.fn();
vi.mock("../../api/runs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRunBranches: (id: string) => fetchRunBranches(id),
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

/** What the daemon says of the exits of `test`: the latest lap first. */
function answers(toShip: Partial<LapBranch>[], toImpl: Partial<LapBranch>[] = []) {
  const laps = (given: Partial<LapBranch>[]) => given.map((l) => ({ lap: null, outcome: "pending", forced: false, read: [], reason: null, ...l }));
  const of = (target_node: string, given: Partial<LapBranch>[]) => ({
    source_node: "test", source_ports: ["out"], target_node, target_port: "in", laps: laps(given), waits_for: [],
  });
  fetchRunBranches.mockResolvedValue({ edges: [of("ship", toShip), of("impl", toImpl)] });
}

function renderPath() {
  return render(
    <ChatPath run={run} nodeId="test" edges={edges} live={false} />,
  );
}

beforeEach(() => {
  fetchRunBranches.mockReset();
  fetchRunBranches.mockResolvedValue({ edges: [] });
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

  it("draws the exit a loop out of laps follows as the canvas does, and says when it is", () => {
    render(<ChatPath run={run} nodeId="test" edges={[edge("test", "ship", { limit: true })]} live={false} />);
    const pill = screen.getByTestId("chat-exit-condition");
    expect(pill).toHaveTextContent("limit reached");
    expect(pill).toHaveAttribute("data-limit");
    fireEvent.click(pill);
    expect(screen.getByTestId("chat-exit-detail")).toHaveTextContent(
      "Followed when the loop asks for one more lap and has none left.",
    );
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

  it("opens the detail of a condition on click: predicates, iteration", () => {
    renderPath();
    expect(screen.queryByTestId("chat-exit-detail")).toBeNull();
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(screen.getByTestId("chat-exit-predicate")).toHaveTextContent("verdict eq Pass");
    // Not evaluated yet: no iteration.
    expect(screen.queryByTestId("chat-exit-iter")).toBeNull();
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(screen.queryByTestId("chat-exit-detail")).toBeNull();
  });

  it("reads a $var operand as the Run's value, in the label and its detail (CORE-624)", () => {
    const capped = [{ ...edges[1], when: { iter: { gte: "$max_iter" } } } as EdgeDef];
    render(<ChatPath run={run} nodeId="test" edges={capped} variables={{ max_iter: { default: 5 } }} live={false} />);
    expect(screen.getAllByTestId("chat-exit-condition")[0]).toHaveTextContent("Iter ≥ 5");
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(screen.getByTestId("chat-exit-predicate")).toHaveTextContent("iter gte 5");
  });

  const verdict = (value: string) => [{ field: "verdict", value }];

  it("says what the Run did with an exit, and the value read", async () => {
    answers([{ lap: 2, outcome: "taken", read: verdict("Pass") }]);
    renderPath();
    expect(await screen.findByTestId("chat-exit-taken")).toHaveTextContent("taken");
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(screen.getByTestId("chat-exit-iter")).toHaveTextContent("Lap 2 · taken · verdict = Pass");
  });

  it("reads the daemon alone: a target that ran by another way is no exit taken", async () => {
    answers([{ outcome: "not_taken", read: verdict("Fail") }]);
    const ran = {
      ...run,
      nodes: { ...run.nodes, test: st("test", "completed"), ship: st("ship", "running") },
    } as unknown as RunState;
    render(<ChatPath run={ran} nodeId="test" edges={edges} live={false} />);
    fireEvent.click(screen.getAllByTestId("chat-exit-condition")[0]);
    expect(await screen.findByTestId("chat-exit-iter")).toHaveTextContent("In this run · not taken · verdict = Fail");
    expect(screen.queryByTestId("chat-exit-taken")).toBeNull();
  });

  it("says the lap of the iteration on screen, the exit going back included", async () => {
    answers([{ lap: 2, outcome: "taken" }, { lap: 1, outcome: "not_taken" }], [{ lap: 2, outcome: "not_taken" }, { lap: 1, outcome: "taken" }]);
    render(<ChatPath run={run} nodeId="test" iter={1} onScreen edges={edges} live={false} />);
    const taken = await screen.findByTestId("chat-exit-taken");
    expect(screen.getAllByTestId("chat-exit")[1]).toContainElement(taken);
  });

  it("says a route forced by hand", async () => {
    answers([{ lap: 2, outcome: "taken", forced: true }]);
    renderPath();
    expect(await screen.findByTestId("chat-exit-taken")).toHaveTextContent("taken, forced");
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
    // Iterations count from 1 (CORE-490): « All » of a first iteration reads it alone.
    await waitFor(() => expect(fetchNodeIO).toHaveBeenCalledTimes(2));
    expect(fetchNodeIO).toHaveBeenLastCalledWith("r1", "test", 1);
    expect(fetchNodeIO).not.toHaveBeenCalledWith("r1", "test", 0);
  });

  it("collapses to its rail from its header's button", () => {
    const collapse = vi.fn();
    render(<ChatPath run={run} nodeId="test" edges={edges} live={false} onCollapse={collapse} />);
    expect(screen.queryByTestId("chat-path-open-canvas")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Collapse the Path" }));
    expect(collapse).toHaveBeenCalledTimes(1);
  });
});

describe("the cards of the Path (CORE-489)", () => {
  const cards = () => screen.getAllByTestId("node-card");
  const currentCard = () => within(screen.getByTestId("chat-path-current")).getByTestId("node-card");

  it("draws no ring around the current card", () => {
    renderPath();
    expect(currentCard()).not.toHaveAttribute("data-selected");
  });

  it("paints the current and the previous cards in the colour of their status", () => {
    renderPath();
    expect(currentCard()).toHaveAttribute("data-st", "running");
    const previous = within(screen.getByTestId("chat-path-previous")).getByTestId("node-card");
    expect(previous).toHaveAttribute("data-st", "done");
  });

  it("gives every card its node's icon, the canvas's own: an interactive agent's person", () => {
    const interactive = {
      ...run,
      nodes: { ...run.nodes, test: st("test", "running", { iterations: [{ iter: 1, status: "running", interactive: true }] }) },
    } as unknown as RunState;
    render(<ChatPath run={interactive} nodeId="test" edges={edges} live />);
    expect(within(currentCard()).getByRole("img", { name: "Interactive agent" })).toBeInTheDocument();
    for (const card of cards().filter((c) => c.closest("[data-testid=chat-flow]")))
      expect(card.querySelector(".cv-n__type")).not.toBeNull();
  });

  it("reads the current node as the canvas's meta grid: model, effort, duration, cost", () => {
    renderPath();
    const grid = screen.getByTestId("chat-path-meta");
    expect(grid).toHaveClass("cv-n__grid");
    expect([...grid.querySelectorAll(".cv-n__cell")].map((c) => c.getAttribute("title"))).toEqual([
      "Model: sonnet-5.5",
      "Effort: medium",
      expect.stringMatching(/^Duration/),
      "Cost",
    ]);
  });

  it("rounds a finished node's duration to the second, as its panel does", () => {
    const test = st("test", "completed", { started_at: "2026-01-01T00:01:00.000Z", completed_at: "2026-01-01T00:01:30.673Z" });
    const ended = { ...run, nodes: { ...run.nodes, test } } as unknown as RunState;
    render(<ChatPath run={ended} nodeId="test" edges={edges} live={false} />);
    expect(within(screen.getByTestId("chat-path-meta")).getByTitle("Duration: 31s")).toBeInTheDocument();
  });

  it("says the current node is live, its state in a pill", () => {
    render(<ChatPath run={run} nodeId="test" edges={edges} live />);
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node\s*live/);
    expect(screen.getByTestId("chat-path-state")).toHaveAttribute("data-st", "running");
  });

  it("follows the section on screen: « On screen » and its state, no Approve, « Live node » back", () => {
    const onLive = vi.fn();
    const slot = vi.fn();
    render(
      <ChatPath
        run={run}
        nodeId="impl"
        edges={edges}
        live={false}
        onScreen
        onLive={onLive}
        approveSlot={slot}
        slide={{ key: "impl/1", dir: "down" }}
      />,
    );
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/On screen\s*completed/);
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent("Node impl");
    expect(screen.queryByTestId("chat-path-approve")).toBeNull();
    expect(screen.getByTestId("chat-flow")).toHaveAttribute("data-slide", "down");
    fireEvent.click(screen.getByTestId("chat-path-live"));
    expect(onLive).toHaveBeenCalledTimes(1);
  });

  it("keeps « Live node » in a phone's drawer, which has no header", () => {
    render(<ChatPath run={run} nodeId="impl" edges={edges} live={false} onScreen onLive={() => {}} titled={false} />);
    expect(screen.getByTestId("chat-path-live")).toBeInTheDocument();
  });

  it("counts a past iteration on screen as itself, with its own status and Files", async () => {
    const twice = {
      ...run,
      nodes: {
        ...run.nodes,
        test: st("test", "running", {
          iter: 2,
          iterations: [
            { iter: 1, status: "completed", started_at: "2026-01-01T00:01:00Z", completed_at: "2026-01-01T00:02:00Z" },
            { iter: 2, status: "running", started_at: "2026-01-01T00:03:00Z", completed_at: null },
          ],
        }),
      },
    } as unknown as RunState;
    render(<ChatPath run={twice} nodeId="test" iter={1} edges={edges} live={false} onScreen />);
    // In its loop: the lap read, out of the loop's laps, as the current card counts them.
    expect(screen.getByTestId("chat-path-iter")).toHaveTextContent("1/5");
    expect(screen.getByTestId("chat-path-state")).toHaveTextContent("completed");
    await waitFor(() => expect(fetchNodeIO).toHaveBeenCalledWith("r1", "test", 1));
  });
});

