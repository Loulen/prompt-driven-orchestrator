/**
 * CORE-464: a Run with several active nodes in the Mode Chat: the thread opens
 * on the interactive node, the parallel node's bubbles sit in the same thread
 * under its name, the Réponse goes to the recipient chosen, and a finished
 * node is read from the Path. Fixtures of a multi-node RunState.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { RunState } from "../../../shared/generated/RunState";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const say = (text: string) => [
  { kind: "message", index: 0, speaker: "agent", text },
];
const transcripts: Record<string, unknown[]> = {
  tester: say("Tester here"),
  watcher: say("Watcher here"),
  builder: say("Builder was here"),
};
vi.mock("../../api/transcript", () => ({
  fetchTranscriptPage: async (_r: string, nodeId: string, _i: number, after: number, limit: number) => {
    const all = transcripts[nodeId] ?? [];
    return {
      available: true,
      harness: "claude",
      entries: all.slice(after, after + limit),
      total: all.length,
      messages: all.length,
      tool_calls: 0,
    };
  },
  fetchToolCallDetail: vi.fn(),
}));
const replyToNode = vi.fn();
vi.mock("../../../session/api/sessions", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  replyToNode: (...args: unknown[]) => replyToNode(...args),
}));
vi.mock("../../../session/api/interrupt", () => ({ interruptNode: vi.fn() }));
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchPrompt: async () => "",
  fetchNodeIO: async () => ({ inputs: [], outputs: [], live: [] }),
}));

const { default: ChatModePage } = await import("./ChatModePage");

const state = (id: string, status: string, interactive: boolean, at: number): NodeState =>
  ({
    frontmatter_retries: 0,
    node_id: id,
    harness: "claude",
    status,
    iter: 1,
    started_at: new Date(1_700_000_000_000 + at).toISOString(),
    completed_at: null,
    failure_reason: null,
    iterations: [{ iter: 1, status, started_at: null, completed_at: null, interactive }],
  }) as unknown as NodeState;

const run = (): RunState =>
  ({
    run_id: "r1",
    name: "Nightly",
    pipeline_name: "build",
    status: "running",
    node_defs: [
      { id: "builder", name: "Builder", node_type: "agent" },
      { id: "tester", name: "Tester", node_type: "agent" },
      { id: "watcher", name: "Watcher", node_type: "agent" },
    ],
    nodes: {
      builder: { ...state("builder", "completed", false, 0), completed_at: "2023-11-14T00:00:00Z" },
      tester: state("tester", "running", true, 10),
      watcher: state("watcher", "running", false, 20),
    },
    edges: [],
    loop_states: {},
  }) as unknown as RunState;

const onSelectNode = vi.fn();
const renderPage = (selected: string | null = null) =>
  render(
    <ChatModePage
      run={run()}
      selectedNodeId={selected}
      runsPane={null}
      onOpenCanvas={() => {}}
      onSelectNode={onSelectNode}
    />,
  );

beforeEach(() => {
  onSelectNode.mockReset();
  replyToNode.mockReset().mockResolvedValue({ ok: true, iter: 1, resumed: false, pilot_elsewhere: false });
});

describe("the multi-node thread", () => {
  it("opens on the interactive node, with the parallel node's bubbles under its name", async () => {
    renderPage();
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Tester");
    const section = await screen.findByTestId("chat-node-section");
    expect(within(section).getByTestId("chat-node-separator")).toHaveTextContent("Watcher");
    expect(await within(section).findByText("Watcher here")).toBeInTheDocument();
    expect(section).toHaveAttribute("data-tone", "2");
    expect(await screen.findByText("Tester here")).toBeInTheDocument();
  });

  it("slots the parallel node's bubbles in at their time, under its label (CORE-482)", async () => {
    const at = (min: number) => `2026-12-07T12:0${min}:00Z`;
    const saved = { tester: transcripts.tester, watcher: transcripts.watcher };
    transcripts.tester = [
      { kind: "message", index: 0, speaker: "agent", text: "Tester first", at: at(1) },
      { kind: "message", index: 1, speaker: "agent", text: "Tester last", at: at(5) },
    ];
    transcripts.watcher = [{ kind: "message", index: 0, speaker: "agent", text: "Watcher between", at: at(3) }];
    try {
      renderPage();
      const between = await screen.findByText("Watcher between");
      const first = await screen.findByText("Tester first");
      const last = screen.getByText("Tester last");
      const follows = (a: Node, b: Node) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
      expect(follows(first, between)).toBe(true);
      expect(follows(between, last)).toBe(true);
      const section = screen.getByTestId("chat-node-section");
      expect(section).toContainElement(between);
      expect(within(section).getByTestId("chat-node-separator")).toHaveTextContent("Watcher");
    } finally {
      Object.assign(transcripts, saved);
    }
  });

  it("reads the parallel node's actions like the current node's, on one line inside its section (CORE-482)", async () => {
    const saved = transcripts.watcher;
    transcripts.watcher = [{ kind: "tool", index: 0, name: "Bash", summary: "sleep 240", status: "ok" }];
    try {
      renderPage();
      const section = await screen.findByTestId("chat-node-section");
      const line = await within(section).findByTestId("conversation-activity");
      expect(line).toHaveTextContent("1 action");
      expect(line).toHaveTextContent("Bash sleep 240");
    } finally {
      transcripts.watcher = saved;
    }
  });

  it("opens the parallel node from its separator", async () => {
    renderPage();
    fireEvent.click(await screen.findByTestId("chat-node-separator"));
    expect(onSelectNode).toHaveBeenCalledWith("watcher");
  });
});

describe("the recipient of the Réponse", () => {
  it("defaults to the current node and goes to the node chosen", async () => {
    renderPage();
    const box = await screen.findByTestId("reply-box");
    fireEvent.change(within(box).getByRole("textbox"), { target: { value: "hello" } });
    fireEvent.click(within(screen.getByTestId("chat-recipient")).getByRole("button"));
    fireEvent.click(await screen.findByRole("option", { name: /Watcher/ }));
    fireEvent.keyDown(within(screen.getByTestId("reply-box")).getByRole("textbox"), { key: "Enter" });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "watcher", 1, "hello"));
  });

  it("goes back to the node read once the screen narrows to a phone's, which has no selector (CORE-484)", async () => {
    const width = window.innerWidth;
    try {
      renderPage();
      const box = await screen.findByTestId("reply-box");
      fireEvent.change(within(box).getByRole("textbox"), { target: { value: "hey" } });
      fireEvent.click(within(screen.getByTestId("chat-recipient")).getByRole("button"));
      fireEvent.click(await screen.findByRole("option", { name: /Watcher/ }));
      act(() => {
        window.innerWidth = 390;
        window.dispatchEvent(new Event("resize"));
      });
      expect(screen.queryByTestId("chat-recipient")).toBeNull();
      fireEvent.keyDown(within(screen.getByTestId("reply-box")).getByRole("textbox"), { key: "Enter" });
      await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "tester", 1, "hey"));
    } finally {
      window.innerWidth = width;
      window.dispatchEvent(new Event("resize"));
    }
  });

  it("says another node's wait without guessing it, and leads to its thread (CORE-488)", async () => {
    const r = run();
    r.nodes.watcher = {
      ...r.nodes.watcher,
      status: "awaiting_user",
      awaiting: { cause: "declared", since: "2026-01-01T00:00:00Z" },
    } as NodeState;
    render(<ChatModePage run={r} selectedNodeId={null} runsPane={null} onOpenCanvas={() => {}} onSelectNode={onSelectNode} />);
    await screen.findByTestId("reply-box");
    expect(screen.queryByTestId("chat-input-needed")).toBeNull();
    fireEvent.click(within(screen.getByTestId("chat-recipient")).getByRole("button"));
    fireEvent.click(await screen.findByRole("option", { name: /Watcher/ }));
    const line = await screen.findByTestId("chat-input-needed");
    expect(line).toHaveTextContent("Watcher is waiting for you · its thread shows what for");
    // Its terminal is not the one this page opens: no « Open the terminal » here.
    expect(screen.queryByTestId("chat-input-needed-terminal")).toBeNull();
    fireEvent.click(screen.getByTestId("chat-input-needed-thread"));
    expect(onSelectNode).toHaveBeenCalledWith("watcher");
  });

  it("sends to the current node when nothing else is chosen", async () => {
    renderPage();
    const box = await screen.findByTestId("reply-box");
    const input = within(box).getByRole("textbox");
    fireEvent.change(input, { target: { value: "hi" } });
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "tester", 1, "hi"));
  });
});

describe("the Path", () => {
  it("reads a finished node by choosing it, and a parallel one too", async () => {
    renderPage();
    const others = await screen.findByTestId("chat-path-others");
    fireEvent.click(within(others).getAllByTestId("chat-path-pick")[0]);
    expect(onSelectNode).toHaveBeenCalledWith("builder");
  });

  it("shows a finished node's conversation, with the live nodes still addressable", async () => {
    renderPage("builder");
    expect(await screen.findByText("Builder was here")).toBeInTheDocument();
    expect(screen.getByTestId("chat-recipient")).toBeInTheDocument();
  });
});
