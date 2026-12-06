/**
 * CORE-464: a Run with several active nodes in the Mode Chat: the thread opens
 * on the interactive node, the parallel node's bubbles sit in the same thread
 * under its name, the Réponse goes to the recipient chosen, and a finished
 * node is read from the Path. Fixtures of a multi-node RunState.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
    fireEvent.keyDown(within(screen.getByTestId("reply-box")).getByRole("textbox"), {
      key: "Enter",
      ctrlKey: true,
    });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "watcher", 1, "hello"));
  });

  it("sends to the current node when nothing else is chosen", async () => {
    renderPage();
    const box = await screen.findByTestId("reply-box");
    const input = within(box).getByRole("textbox");
    fireEvent.change(input, { target: { value: "hi" } });
    fireEvent.keyDown(input, { key: "Enter", ctrlKey: true });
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
