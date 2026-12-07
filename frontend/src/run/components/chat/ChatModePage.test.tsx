/**
 * CORE-461: the Run's page in Mode Chat. The thread of the current node read
 * from fixtures of a transcript, the Réponse box on the existing path, the
 * Runs on the left, and the way to the Mode Canvas.
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { RunState } from "../../../shared/generated/RunState";
import type { TranscriptEntry } from "../../../shared/generated/TranscriptEntry";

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
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchNodeIO: () => Promise.resolve({ inputs: [], outputs: [] }),
}));
const replyToNode = vi.fn();
vi.mock("../../../session/api/sessions", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  replyToNode: (...args: unknown[]) => replyToNode(...args),
}));

const { default: ChatModePage } = await import("./ChatModePage");

function node(id: string, overrides: Partial<NodeState> = {}): NodeState {
  return {
    frontmatter_retries: 0,
    node_id: id,
    harness: "claude",
    status: "running",
    iter: 1,
    started_at: "2026-01-01T00:00:00Z",
    completed_at: null,
    failure_reason: null,
    iterations: [],
    ...overrides,
  };
}

function run(nodes: NodeState[], defs: Record<string, unknown> = {}): RunState {
  return {
    run_id: "r1",
    name: "Nightly build",
    pipeline_name: "build",
    status: "running",
    node_defs: nodes.map((n) => ({
      id: n.node_id,
      name: `Node ${n.node_id}`,
      node_type: "agent",
      ...(defs[n.node_id] as object),
    })),
    nodes: Object.fromEntries(nodes.map((n) => [n.node_id, n])),
    edges: [],
    loop_states: {},
  } as unknown as RunState;
}

const THREAD: TranscriptEntry[] = [
  {
    kind: "message",
    index: 0,
    speaker: "prompt",
    text: "# PDO Runtime Preamble\nDo the thing.",
  },
  {
    kind: "tool",
    index: 1,
    name: "Bash",
    summary: "cat output.md",
    status: "ok",
  },
  {
    kind: "message",
    index: 2,
    speaker: "agent",
    text: "I read the **panel**.",
  },
  { kind: "message", index: 3, speaker: "prompt", text: "Keep going" },
];

beforeEach(() => {
  fetchTranscriptPage
    .mockReset()
    .mockImplementation(
      async (
        _r: string,
        _n: string,
        _i: number,
        after: number,
        limit: number,
      ) => ({
        available: true,
        harness: "claude",
        entries: THREAD.slice(after, after + limit),
        total: THREAD.length,
        messages: 3,
        tool_calls: 1,
      }),
    );
  replyToNode
    .mockReset()
    .mockResolvedValue({
      ok: true,
      iter: 1,
      resumed: false,
      pilot_elsewhere: false,
    });
});

const renderPage = (
  r: RunState | null,
  extra: Partial<Parameters<typeof ChatModePage>[0]> = {},
) =>
  render(
    <ChatModePage
      run={r}
      selectedNodeId={null}
      runsPane={<div data-testid="runs-pane-fixture">runs</div>}
      onOpenCanvas={() => {}}
      {...extra}
    />,
  );

describe("ChatModePage", () => {
  it("shows the Runs on the left and the thread of the current node", async () => {
    renderPage(run([node("a", { status: "completed" }), node("b")]));
    expect(screen.getByTestId("chat-runs")).toContainElement(
      screen.getByTestId("runs-pane-fixture"),
    );
    // `b` runs: it is the node that needs a look.
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Node b");
    expect(screen.getByTestId("chat-run-name")).toHaveTextContent(
      "Nightly build",
    );
    expect(
      await screen.findByTestId("conversation-message-agent"),
    ).toHaveTextContent("I read the panel.");
    expect(screen.getByTestId("conversation-message-human")).toHaveTextContent(
      "Keep going",
    );
    expect(fetchTranscriptPage.mock.calls[0].slice(0, 3)).toEqual([
      "r1",
      "b",
      1,
    ]);
  });

  it("puts the Path of the current node on the right, from the edges it is given", () => {
    renderPage(run([node("a", { status: "completed" }), node("b")]), {
      edges: [
        { source: { node: "a", port: "out" }, target: { node: "b", port: "in" } },
        { source: { node: "b", port: "out" }, target: { node: "a", port: "in" }, else: true },
      ] as never,
    });
    const zone = screen.getByTestId("chat-path-zone");
    expect(zone).toContainElement(screen.getByTestId("chat-path"));
    expect(screen.getByTestId("chat-path-previous")).toHaveTextContent("Node a");
    expect(screen.getByTestId("chat-exit-condition")).toHaveTextContent("else");
  });

  it("reads the node the Sélection names, not the one that needs a look", async () => {
    renderPage(run([node("a", { status: "completed" }), node("b")]), {
      selectedNodeId: "a",
    });
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Node a");
    await screen.findAllByTestId("conversation-message-agent");
    expect(
      fetchTranscriptPage.mock.calls.some(
        (c) => c[0] === "r1" && c[1] === "a" && c[2] === 1,
      ),
    ).toBe(true);
  });

  it("sends the Réponse through the existing path and offers none on a finished node", async () => {
    const { rerender } = renderPage(run([node("b")]));
    fireEvent.change(screen.getByTestId("reply-input"), {
      target: { value: "Also check the logs" },
    });
    fireEvent.click(screen.getByTestId("reply-send"));
    await waitFor(() =>
      expect(replyToNode).toHaveBeenCalledWith(
        "r1",
        "b",
        1,
        "Also check the logs",
      ),
    );
    rerender(
      <ChatModePage
        run={run([node("b", { status: "completed" })])}
        selectedNodeId={null}
        runsPane={null}
        onOpenCanvas={() => {}}
      />,
    );
    expect(screen.queryByTestId("reply-box")).toBeNull();
  });

  it("opens the Mode Canvas from the header and from the thread's terminal card", () => {
    const onOpenCanvas = vi.fn();
    renderPage(run([node("b")]), { onOpenCanvas });
    fireEvent.click(screen.getByTestId("chat-open-canvas"));
    expect(onOpenCanvas).toHaveBeenCalledTimes(1);
  });

  it("says a selected node has not started instead of showing another one", () => {
    const r = run([node("a"), node("w", { status: "pending" })]);
    renderPage(r, { selectedNodeId: "w" });
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Node w");
    expect(
      screen.getByText("Not started yet, no conversation to show"),
    ).toBeInTheDocument();
    expect(screen.queryByTestId("reply-box")).toBeNull();
    expect(fetchTranscriptPage).not.toHaveBeenCalled();
  });

  it("shows the pipeline > node breadcrumb, a Terminal button and the send hint", () => {
    const onOpenCanvas = vi.fn();
    renderPage(run([node("b")]), { onOpenCanvas });
    expect(screen.getByTestId("chat-breadcrumb")).toHaveTextContent("build");
    expect(screen.getByTestId("chat-breadcrumb")).toHaveTextContent("Node b");
    fireEvent.click(screen.getByTestId("chat-open-terminal"));
    expect(onOpenCanvas).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("chat-reply-hint")).toHaveTextContent(
      "Enter to send · Shift+Enter for a new line",
    );
  });

  it("says so while the Run loads, and for a script node", () => {
    const { unmount } = renderPage(null);
    expect(screen.getByText("Loading the Run…")).toBeInTheDocument();
    unmount();
    renderPage(run([node("s")], { s: { node_type: "script" } }));
    expect(
      screen.getByText("A script node has no conversation"),
    ).toBeInTheDocument();
    expect(screen.queryByTestId("reply-box")).toBeNull();
  });

  describe("phone drawers (CORE-465)", () => {
    const rows = (
      <div>
        <div className="lp-row" data-testid="row-other">
          Other run
        </div>
        <input data-testid="runs-filter" />
      </div>
    );
    const open = (id: string) => fireEvent.click(screen.getByTestId(id));
    const isOpen = (id: string) => screen.getByTestId(id).hasAttribute("data-open");

    it("keeps both drawers closed until their icon is pressed, and closes them by the cross", () => {
      renderPage(run([node("b")]), { runsPane: rows });
      expect(isOpen("chat-runs")).toBe(false);
      expect(isOpen("chat-path-zone")).toBe(false);
      open("chat-open-runs");
      expect(isOpen("chat-runs")).toBe(true);
      expect(isOpen("chat-path-zone")).toBe(false);
      open("chat-runs-close");
      expect(isOpen("chat-runs")).toBe(false);
      open("chat-open-path");
      expect(isOpen("chat-path-zone")).toBe(true);
      expect(screen.getByTestId("chat-path-zone")).toContainElement(screen.getByTestId("chat-path"));
      open("chat-path-zone-close");
      expect(isOpen("chat-path-zone")).toBe(false);
    });

    it("closes an open drawer with Escape", () => {
      renderPage(run([node("b")]), { runsPane: rows });
      open("chat-open-path");
      fireEvent.keyDown(window, { key: "Escape" });
      expect(isOpen("chat-path-zone")).toBe(false);
    });

    it("closes the Runs drawer when a Run is chosen, not when its filter is used", () => {
      renderPage(run([node("b")]), { runsPane: rows });
      open("chat-open-runs");
      fireEvent.click(screen.getByTestId("runs-filter"));
      expect(isOpen("chat-runs")).toBe(true);
      fireEvent.click(screen.getByTestId("row-other"));
      expect(isOpen("chat-runs")).toBe(false);
    });

    it("closes the drawer when the Run shown changes", () => {
      const { rerender } = renderPage(run([node("b")]), { runsPane: rows });
      open("chat-open-runs");
      const other = { ...run([node("b")]), run_id: "r2" } as RunState;
      rerender(<ChatModePage run={other} selectedNodeId={null} runsPane={rows} onOpenCanvas={() => {}} />);
      expect(isOpen("chat-runs")).toBe(false);
    });
  });
});
