/**
 * CORE-461, CORE-481: the Run's page in Mode Chat. The thread of the current
 * node read from fixtures of a transcript, the Réponse box on the existing
 * path, the Runs on the left, the one-line head (breadcrumb and icons), the
 * collapse of the side columns, and the way to the Mode Canvas.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetPanelCollapse } from "../../../hooks/usePanelCollapse";
import { PANEL_COLLAPSE_KEYS } from "../../../lib/panelCollapse";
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
  it("shows the Runs on the left and the thread of the whole Run, the current node last", async () => {
    renderPage(run([node("a", { status: "completed" }), node("b", { started_at: "2026-01-01T00:05:00Z" })]));
    expect(screen.getByTestId("chat-runs")).toContainElement(
      screen.getByTestId("runs-pane-fixture"),
    );
    // `b` runs: it is the node that needs a look.
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Node b");
    const sections = screen.getAllByTestId("chat-node-section");
    expect(sections.map((s) => s.dataset.node)).toEqual(["a", "b"]);
    expect(
      await within(sections[1]).findByTestId("conversation-message-agent"),
    ).toHaveTextContent("I read the panel.");
    expect(within(sections[1]).getByTestId("conversation-message-human")).toHaveTextContent(
      "Keep going",
    );
    expect(
      fetchTranscriptPage.mock.calls.some((c) => c[0] === "r1" && c[1] === "b" && c[2] === 1),
    ).toBe(true);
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

  it("says a selected node has not started, under the thread of what did, the Réponse still to the live node", async () => {
    const r = run([node("a"), node("w", { status: "pending" })]);
    renderPage(r, { selectedNodeId: "w" });
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Node w");
    expect(screen.getByTestId("chat-thread-note")).toHaveTextContent("Node w has not started yet");
    expect(screen.getAllByTestId("chat-node-section").map((s) => s.dataset.node)).toEqual(["a"]);
    fireEvent.change(screen.getByTestId("reply-input"), { target: { value: "Hi" } });
    fireEvent.click(screen.getByTestId("reply-send"));
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "a", 1, "Hi"));
  });

  it("says a Run with no node started has no conversation yet", () => {
    renderPage(run([node("w", { status: "pending" })]), { selectedNodeId: "w" });
    expect(screen.getByText("Not started yet, no conversation to show")).toBeInTheDocument();
    expect(screen.queryByTestId("reply-box")).toBeNull();
    expect(fetchTranscriptPage).not.toHaveBeenCalled();
  });

  it("heads the thread with the breadcrumb and icons only: no Run name, no status word, no duration", () => {
    const onOpenCanvas = vi.fn();
    const r = run([node("b")]);
    r.cost = { usd: 1.5, partial: false } as RunState["cost"];
    renderPage(r, { onOpenCanvas });
    const head = screen.getByTestId("chat-breadcrumb").closest("header")!;
    expect(screen.getByTestId("chat-breadcrumb")).toHaveTextContent("build");
    expect(screen.getByTestId("chat-breadcrumb")).toHaveTextContent("Node b");
    // What the head writes (an icon's <title> is its name, not text on screen).
    const written = head.cloneNode(true) as HTMLElement;
    written.querySelectorAll("title").forEach((t) => t.remove());
    expect(written.textContent).toBe("buildNode b");
    expect(screen.queryByTestId("chat-run-name")).toBeNull();
    // The status stays readable: the icon's name.
    expect(head.querySelector('[role="img"]')).toHaveAccessibleName("Running");
    const terminal = screen.getByRole("button", { name: "Terminal" });
    expect(terminal).not.toHaveTextContent("Terminal");
    fireEvent.click(terminal);
    expect(onOpenCanvas).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("chat-reply-hint")).toHaveTextContent(
      "Enter to send · Shift+Enter for a new line",
    );
    fireEvent.click(screen.getByRole("button", { name: "Canvas view" }));
    expect(onOpenCanvas).toHaveBeenCalledTimes(2);
  });

  it("counts the laps of a node that ran more than once in the breadcrumb", () => {
    const iterations = [1, 2].map((iter) => ({ iter, status: "running", started_at: null, completed_at: null }));
    renderPage(run([node("b", { iter: 2, iterations } as Partial<NodeState>)]));
    expect(screen.getByTestId("chat-node-iter")).toHaveTextContent("2/2");
  });

  it("counts the node in the head as the loop card of its Path does (CORE-484)", () => {
    const iterations = [1, 2].map((iter) => ({ iter, status: "running", started_at: null, completed_at: null }));
    const r = run([node("b", { iter: 2, iterations } as Partial<NodeState>)]);
    r.loop_states = { l: { loop_node_id: "l", current_iter: 2, max_iter: 5, break_received: false, done: false } };
    const back = { source: { node: "b", port: "out" }, target: { node: "b", port: "in" }, when: { v: { eq: "NO" } } };
    renderPage(r, { edges: [back] as never });
    expect(screen.getByTestId("chat-node-iter")).toHaveTextContent("2/5");
    expect(screen.getByTestId("chat-node-iter")).toHaveAttribute("title", "Lap 2 of 5 of the loop");
    expect(screen.getByTestId("chat-exit-loop")).toHaveTextContent("2/5");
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

  describe("collapsible columns (CORE-481)", () => {
    afterEach(() => {
      localStorage.clear();
      resetPanelCollapse();
    });
    const collapsed = (id: string) => screen.getByTestId(id).hasAttribute("data-collapsed");

    it("collapses the Path to its rail and reopens it, kept on the device", () => {
      const { unmount } = renderPage(run([node("b")]));
      expect(collapsed("chat-path-zone")).toBe(false);
      fireEvent.click(screen.getByRole("button", { name: "Collapse the Path" }));
      expect(collapsed("chat-path-zone")).toBe(true);
      expect(localStorage.getItem(PANEL_COLLAPSE_KEYS.path)).toBe("1");
      unmount();
      // A reload: still collapsed, its rail reopens it.
      renderPage(run([node("b")]));
      expect(collapsed("chat-path-zone")).toBe(true);
      fireEvent.click(screen.getByTestId("path-rail-expand"));
      expect(collapsed("chat-path-zone")).toBe(false);
    });

    it("collapses the Runs to the rail it is given", () => {
      localStorage.setItem(PANEL_COLLAPSE_KEYS.runs, "1");
      renderPage(run([node("b")]), { runsRail: <div data-testid="runs-rail-fixture" /> });
      expect(collapsed("chat-runs")).toBe(true);
      expect(screen.getByTestId("chat-runs")).toContainElement(screen.getByTestId("runs-rail-fixture"));
    });

    it("toggles the Runs with `[` and the Path with `]`, not while typing", () => {
      renderPage(run([node("b")]));
      fireEvent.keyDown(window, { key: "[" });
      expect(collapsed("chat-runs")).toBe(true);
      fireEvent.keyDown(window, { key: "]" });
      expect(collapsed("chat-path-zone")).toBe(true);
      fireEvent.keyDown(screen.getByTestId("reply-input"), { key: "]" });
      expect(collapsed("chat-path-zone")).toBe(true);
      fireEvent.keyDown(window, { key: "]" });
      fireEvent.keyDown(window, { key: "[" });
      expect(collapsed("chat-path-zone")).toBe(false);
      expect(collapsed("chat-runs")).toBe(false);
    });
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

    it("titles the Path drawer once, in its bar, at a phone's width (CORE-484)", () => {
      const width = window.innerWidth;
      window.innerWidth = 390;
      try {
        renderPage(run([node("b")]), { runsPane: rows });
        open("chat-open-path");
        const drawer = screen.getByTestId("chat-path-zone");
        expect(within(drawer).getAllByText("Path")).toHaveLength(1);
        expect(within(drawer).queryByRole("button", { name: "Collapse the Path" })).toBeNull();
      } finally {
        window.innerWidth = width;
      }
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
