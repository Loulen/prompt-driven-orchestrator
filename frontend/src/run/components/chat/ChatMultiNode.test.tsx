/**
 * CORE-464, CORE-489: a Run with several active nodes in the Mode Chat: the
 * thread holds one section per node in the order they started, the Réponse goes to the recipient chosen, and a finished
 * node is read from the Path. Fixtures of a multi-node RunState.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { forgetArtifactReads } from "../../store/useArtifactText";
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
const markNodeDone = vi.fn();
vi.mock("../../api/completion", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  markNodeDone: (...args: unknown[]) => markNodeDone(...args),
}));
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchPrompt: async () => "",
  fetchNodeIO: async (_r: string, nodeId: string) => ({ inputs: [], outputs: [], live: lives[nodeId] ?? [] }),
}));
/** The live artifacts each node's iteration holds (CORE-490). */
const lives: Record<string, unknown[]> = {};
const texts: Record<string, string> = {};
vi.mock("../../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchArtifact: async (_r: string, path: string) => texts[path] ?? "",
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
  // CORE-490: reads are shared by version; a fixture changes a file under the same one.
  forgetArtifactReads();
  onSelectNode.mockReset();
  replyToNode.mockReset().mockResolvedValue({ ok: true, iter: 1, resumed: false, pilot_elsewhere: false });
});

const sectionOf = (nodeId: string) =>
  screen.getAllByTestId("chat-node-section").find((s) => s.dataset.node === nodeId) as HTMLElement;

describe("the thread of the whole Run (CORE-489)", () => {
  it("is one section per node, in the order they started, each opened by its band", async () => {
    renderPage();
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Tester");
    await screen.findByText("Watcher here");
    const sections = screen.getAllByTestId("chat-node-section");
    expect(sections.map((s) => s.dataset.node)).toEqual(["builder", "tester", "watcher"]);
    expect(within(sectionOf("watcher")).getByTestId("chat-node-separator")).toHaveTextContent(/Watcher.*iteration 1/);
    expect(within(sectionOf("tester")).getByText("Tester here")).toBeInTheDocument();
    expect(await within(sectionOf("builder")).findByText("Builder was here")).toBeInTheDocument();
  });

  it("places a node running alongside at its start, never between another node's rows", async () => {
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
      const last = await screen.findByText("Tester last");
      const follows = (a: Node, b: Node) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
      expect(follows(last, between)).toBe(true);
      expect(sectionOf("watcher")).toContainElement(between);
      expect(sectionOf("tester")).toContainElement(last);
    } finally {
      Object.assign(transcripts, saved);
    }
  });

  it("reads the parallel node's actions like the current node's, on one line inside its section (CORE-482)", async () => {
    const saved = transcripts.watcher;
    transcripts.watcher = [{ kind: "tool", index: 0, name: "Bash", summary: "sleep 240", status: "ok" }];
    try {
      renderPage();
      const line = await screen.findByTestId("conversation-activity");
      expect(sectionOf("watcher")).toContainElement(line);
      expect(line).toHaveTextContent("1 action");
      expect(line).toHaveTextContent("Bash sleep 240");
    } finally {
      transcripts.watcher = saved;
    }
  });

  it("shows a finished node's component at its write, in that node's section, and none of its text artifacts (CORE-490)", async () => {
    const saved = transcripts.builder;
    const liveFile = (name: string) => ({
      name,
      port_type: "markdown",
      declared: false,
      path: `builder/iter-1/live/${name}.md`,
      files: [{ path: `builder/iter-1/live/${name}.md`, exists: true, size: 10, frontmatter: null }],
      schema_warnings: [],
      updated_at: "2023-11-14T00:00:00Z",
    });
    transcripts.builder = [
      { kind: "message", index: 0, speaker: "agent", text: "Builder was here" },
      { kind: "tool", index: 1, name: "Write", summary: "/repo/.pdo/artifacts/builder/iter-1/live/notes.md", status: "ok" },
      { kind: "tool", index: 2, name: "Write", summary: "/repo/.pdo/artifacts/builder/iter-1/live/results.md", status: "ok" },
    ];
    lives.builder = [liveFile("notes"), liveFile("results")];
    texts["builder/iter-1/live/notes.md"] = "# Notes\n\nAll good.";
    texts["builder/iter-1/live/results.md"] = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    try {
      renderPage();
      const frame = await within(sectionOf("builder")).findByTestId("chat-live-artifact");
      await within(frame).findByTestId("injected-table");
      expect(frame).toHaveAttribute("data-live", "results");
      expect(screen.getAllByTestId("chat-live-artifact")).toHaveLength(1);
    } finally {
      transcripts.builder = saved;
      delete lives.builder;
    }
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

describe("an Approve turned down while another node still works (CORE-723)", () => {
  const isStopped = "node tester iter 1 is Stopped: cannot complete";
  const page = (status: string, selected: string | null) => {
    const r = run();
    r.nodes.tester = state("tester", status, true, 10);
    return <ChatModePage run={r} selectedNodeId={selected} runsPane={null} onOpenCanvas={() => {}} />;
  };

  /** Approve is clicked on the tester, which stops while the watcher works, then the daemon refuses. */
  async function stopAcrossApprove(selected: string | null) {
    let answer: (v: unknown) => void = () => {};
    markNodeDone.mockReset().mockImplementation(() => new Promise((r) => (answer = r)));
    const { rerender } = render(page("running", selected));
    const check = await screen.findByTestId("chat-approve-head-btn");
    await waitFor(() => expect(check).not.toHaveAttribute("aria-disabled"));
    fireEvent.click(check);
    rerender(page("stopped", selected));
    await act(async () =>
      answer({ kind: "refused", slug: "completion_rejected", recoverable: false, message: isStopped, missing: [], violations: [], body: {} }),
    );
    return rerender;
  }

  it.each([null, "tester"])("says why though the thread went to the other node (chosen: %s)", async (selected) => {
    await stopAcrossApprove(selected);
    expect(screen.getByTestId("mark-complete-verdict")).toHaveTextContent(isStopped);
  });

  it("drops it once the person reads another node", async () => {
    const rerender = await stopAcrossApprove("tester");
    rerender(page("stopped", "watcher"));
    expect(screen.queryByTestId("mark-complete-verdict")).toBeNull();
  });
});
