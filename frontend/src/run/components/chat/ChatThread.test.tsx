/**
 * CORE-489: the Mode Chat's thread over the whole Run, through the page: one
 * section per (node, iteration), opened at the bottom; the sections far above
 * the screen wait as skeletons and load as they near it; the Path follows the
 * section the reading line crosses, without touching the Sélection; a node
 * that starts adds its section at the bottom; the address brings a node's
 * last section into view; the brief shows only by the Apparence. The layout
 * of the pane is a fixture (`layout`): jsdom lays nothing out.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { RunState } from "../../../shared/generated/RunState";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

vi.mock("../../api/appearance", () => ({
  fetchAppearance: vi.fn().mockResolvedValue({ appearance: null }),
  saveAppearance: vi.fn(async (document: unknown) => ({ appearance: document })),
}));

const say = (text: string) => [
  { kind: "message", index: 0, speaker: "prompt", text: `Brief of ${text}` },
  { kind: "message", index: 1, speaker: "agent", text },
];
const transcripts: Record<string, unknown[]> = {
  "analyst/1": say("Analyst lap 1"),
  "analyst/2": say("Analyst lap 2"),
  "reviewer/1": say("Reviewer lap 1"),
  "reviewer/2": say("Reviewer here"),
  "writer/1": say("Writer here"),
};
const defaultPage = async (_r: string, nodeId: string, iter: number, after: number, limit: number) => {
  const all = transcripts[`${nodeId}/${iter}`] ?? [];
  return { available: true, harness: "claude", entries: all.slice(after, after + limit), total: all.length, messages: all.length, tool_calls: 0 };
};
const fetchTranscriptPage = vi.fn(defaultPage);
vi.mock("../../api/transcript", () => ({
  fetchTranscriptPage: (...args: Parameters<typeof fetchTranscriptPage>) => fetchTranscriptPage(...args),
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

const { resetAppearance } = await import("../../../hooks/useAppearance");
const { setChatBrief } = await import("../../../hooks/useChatBrief");
const { default: ChatModePage } = await import("./ChatModePage");

const at = (min: number) => `2026-12-08T11:${String(min).padStart(2, "0")}:00Z`;

function nodeState(id: string, status: string, laps: [string, number, number | null][]): NodeState {
  const last = laps[laps.length - 1];
  return {
    frontmatter_retries: 0,
    node_id: id,
    harness: "claude",
    status,
    iter: laps.length,
    started_at: at(last[1]),
    completed_at: last[2] === null ? null : at(last[2]),
    failure_reason: null,
    iterations: laps.map(([s, start, end], i) => ({
      iter: i + 1,
      status: s,
      started_at: at(start),
      completed_at: end === null ? null : at(end),
      interactive: id === "reviewer",
    })),
  } as unknown as NodeState;
}

/** A Run that went Analyst, Reviewer, Analyst again (a loop), Reviewer live. */
function run(extra: Record<string, NodeState> = {}): RunState {
  return {
    run_id: "r1",
    name: "Nightly",
    pipeline_name: "core460-chat",
    status: "running",
    started_at: at(0),
    node_defs: [
      { id: "analyst", name: "Analyst", node_type: "agent" },
      { id: "reviewer", name: "Reviewer", node_type: "agent" },
      { id: "writer", name: "Writer", node_type: "agent" },
    ],
    nodes: {
      analyst: nodeState("analyst", "completed", [
        ["completed", 1, 10],
        ["completed", 20, 30],
      ]),
      reviewer: nodeState("reviewer", "running", [
        ["completed", 11, 19],
        ["running", 31, null],
      ]),
      ...extra,
    },
    edges: [],
    loop_states: {},
  } as unknown as RunState;
}

const onSelectNode = vi.fn();
const page = (r: RunState, selectedNodeId: string | null = null) => (
  <ChatModePage run={r} selectedNodeId={selectedNodeId} runsPane={null} onOpenCanvas={() => {}} onSelectNode={onSelectNode} />
);

// The layout fixture: the pane is 500 px high at the top of the screen; each section sits where `boxes` says.
const PANE = 500;
let boxes: Record<string, [number, number]> = {};
const realRect = HTMLElement.prototype.getBoundingClientRect;
function layout(next: Record<string, [number, number]>) {
  boxes = next;
}
/** A pane of 3000 px of content in 500, its scrollTop clamped like a browser's, at its bottom. */
function pane(el: HTMLElement) {
  let top = 2500;
  Object.defineProperty(el, "scrollHeight", { configurable: true, value: 3000 });
  Object.defineProperty(el, "clientHeight", { configurable: true, value: PANE });
  Object.defineProperty(el, "scrollTop", {
    configurable: true,
    get: () => top,
    set: (v: number) => (top = Math.max(0, Math.min(2500, v))),
  });
}
const scrollTo = (el: HTMLElement, top: number) => {
  el.scrollTop = top;
  fireEvent.scroll(el);
};
const sections = () => screen.getAllByTestId("chat-node-section");
const sectionOf = (key: string) => sections().find((s) => s.dataset.section === key) as HTMLElement;
const fetched = (key: string) => fetchTranscriptPage.mock.calls.some((c) => `${c[1]}/${c[2]}` === key);

beforeEach(() => {
  localStorage.clear();
  resetAppearance();
  onSelectNode.mockReset();
  fetchTranscriptPage.mockClear();
  replyToNode.mockReset().mockResolvedValue({ ok: true, iter: 2, resumed: false, pilot_elsewhere: false });
  // The earlier sections far above the screen, the live one at its bottom.
  layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-2000, -100], "reviewer/2": [-100, 500] });
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    if (this.dataset.testid === "conversation-scroll") return { top: 0, bottom: PANE, height: PANE } as DOMRect;
    const box = this.dataset.section ? boxes[this.dataset.section] : undefined;
    return (box ? { top: box[0], bottom: box[1], height: box[1] - box[0] } : { top: 0, bottom: 0, height: 0 }) as DOMRect;
  };
});
afterEach(() => {
  HTMLElement.prototype.getBoundingClientRect = realRect;
  resetAppearance();
});

describe("the thread of the whole Run", () => {
  it("opens with the Run's start, then one section per node and iteration, in the order they started", async () => {
    render(page(run()));
    expect(screen.getByTestId("chat-run-started")).toHaveTextContent(/Run started · .+ · core460-chat/);
    expect(sections().map((s) => s.dataset.section)).toEqual(["analyst/1", "reviewer/1", "analyst/2", "reviewer/2"]);
    const band = within(sectionOf("analyst/2")).getByTestId("chat-node-separator");
    expect(band).toHaveTextContent("Analyst");
    expect(band).toHaveTextContent("iteration 2");
    expect(band).toHaveTextContent("10m 0s");
    expect(within(band).getByRole("img", { name: "Agent" })).toBeInTheDocument();
    expect(within(sectionOf("reviewer/2")).getByRole("img", { name: "Interactive agent" })).toBeInTheDocument();
    expect(await within(sectionOf("reviewer/2")).findByText("Reviewer here")).toBeInTheDocument();
  });

  it("opens at its bottom, on the live node", async () => {
    render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    scroll.scrollTop = 0;
    await screen.findByText("Reviewer here");
    // Following the bottom: what arrives keeps the reader there.
    await waitFor(() => expect(scroll.scrollTop).toBe(2500));
    expect(screen.queryByTestId("chat-back-live")).toBeNull();
  });

  it("keeps the sections far above as skeletons, and loads each as it nears the screen", async () => {
    render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    await screen.findByText("Reviewer here");
    // `analyst/2` ends 100 px above the screen: within the margin, it loads; the two above it wait.
    await within(sectionOf("analyst/2")).findByText("Analyst lap 2");
    expect(within(sectionOf("analyst/1")).getByTestId("chat-node-loading")).toBeInTheDocument();
    expect(within(sectionOf("reviewer/1")).getByTestId("chat-node-loading")).toBeInTheDocument();
    expect(fetched("analyst/1")).toBe(false);

    layout({ "analyst/1": [-1500, -300], "reviewer/1": [-300, 100], "analyst/2": [100, 2000], "reviewer/2": [2000, 2600] });
    scrollTo(scroll, 600);
    expect(await within(sectionOf("reviewer/1")).findByText("Reviewer lap 1")).toBeInTheDocument();
    expect(await within(sectionOf("analyst/1")).findByText("Analyst lap 1")).toBeInTheDocument();
  });

  it("keeps a loading section's skeleton until its first rows land, so the ones above stay far", async () => {
    let land: () => void = () => {};
    const waited = new Promise<void>((done) => (land = done));
    fetchTranscriptPage.mockImplementationOnce(async (...args) => {
      await waited;
      return fetchTranscriptPage.getMockImplementation()!(...args);
    });
    render(page(run()));
    // The last section is read at once, its page not here yet: it is still a skeleton, not an empty body.
    await waitFor(() => expect(fetched("reviewer/2")).toBe(true));
    expect(within(sectionOf("reviewer/2")).getByTestId("chat-node-loading")).toBeInTheDocument();
    expect(within(sectionOf("reviewer/2")).queryByTestId("chat-node-body")).toBeNull();
    land();
    expect(await within(sectionOf("reviewer/2")).findByText("Reviewer here")).toBeInTheDocument();
    expect(within(sectionOf("reviewer/2")).queryByTestId("chat-node-loading")).toBeNull();
  });

  it("stops waiting on a tail that comes back empty: the section shows its body", async () => {
    // Counts of 60 rows, then a tail read with none (the transcript was rewritten in between).
    fetchTranscriptPage.mockImplementation(async (_r, nodeId, iter) =>
      nodeId === "reviewer" && iter === 2
        ? { available: true, harness: "claude", entries: [], total: 60, messages: 60, tool_calls: 0 }
        : { available: true, harness: "claude", entries: [], total: 0, messages: 0, tool_calls: 0 },
    );
    try {
      render(page(run()));
      await waitFor(() => expect(within(sectionOf("reviewer/2")).getByTestId("chat-node-body")).toBeInTheDocument());
      expect(within(sectionOf("reviewer/2")).queryByTestId("chat-node-loading")).toBeNull();
    } finally {
      fetchTranscriptPage.mockImplementation(defaultPage);
    }
  });

  it("moves the Path to the section on screen, with a slide, and leaves the Sélection where it is", async () => {
    render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    await screen.findByText("Reviewer here");
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node\s*live/);

    // The reading line, at 40 % of the pane (200 px), crosses `analyst/2`.
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-1000, 300], "reviewer/2": [300, 900] });
    scrollTo(scroll, 1800);
    await waitFor(() => expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/On screen\s*completed/));
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent("Analyst");
    expect(screen.getByTestId("chat-path-iter")).toHaveTextContent("2/2");
    expect(screen.getByTestId("chat-flow")).toHaveAttribute("data-slide", "down");
    // The head keeps the current node, and nothing was selected.
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Reviewer");
    expect(onSelectNode).not.toHaveBeenCalled();

    // Reading down again: the flow slides up.
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-2000, -100], "reviewer/2": [-100, 400] });
    scrollTo(scroll, 2200);
    await waitFor(() => expect(screen.getByTestId("chat-path-current")).toHaveTextContent("Reviewer"));
    expect(screen.getByTestId("chat-flow")).toHaveAttribute("data-slide", "up");
  });

  it("brings the reader back to the live node from « Back to … (live) » and from the Path's « Live node »", async () => {
    render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    await screen.findByText("Reviewer here");
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-1000, 300], "reviewer/2": [300, 900] });
    scrollTo(scroll, 1800);
    fireEvent.click(await screen.findByTestId("chat-back-live"));
    expect(scroll.scrollTop).toBe(2500);
    await waitFor(() => expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node\s*live/));

    scrollTo(scroll, 1800);
    expect(await screen.findByTestId("chat-back-live")).toHaveTextContent("Back to Reviewer (live)");
    fireEvent.click(await screen.findByTestId("chat-path-live"));
    expect(scroll.scrollTop).toBe(2500);
  });

  it("sends the Réponse to the live node, whatever section is on screen", async () => {
    render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    await screen.findByText("Reviewer here");
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-1000, 300], "reviewer/2": [300, 900] });
    scrollTo(scroll, 1800);
    await waitFor(() => expect(screen.getByTestId("chat-path-current")).toHaveTextContent("On screen"));
    const input = within(screen.getByTestId("reply-box")).getByRole("textbox");
    fireEvent.change(input, { target: { value: "Go on" } });
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "reviewer", 2, "Go on"));
    expect(scroll.scrollTop).toBe(2500);
  });

  it("adds the section of a node that starts at the bottom, with no gesture", async () => {
    const { rerender } = render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    await screen.findByText("Reviewer here");
    rerender(page(run({ writer: nodeState("writer", "running", [["running", 40, null]]) })));
    expect(sections().map((s) => s.dataset.section).at(-1)).toBe("writer/1");
    expect(await within(sectionOf("writer/1")).findByText("Writer here")).toBeInTheDocument();
    expect(scroll.scrollTop).toBe(2500);
  });

  it("brings the last section of the node the address names into view", async () => {
    const { rerender } = render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    await screen.findByText("Reviewer here");
    // `analyst/2` sits 1000 px above the pane's top: its top comes to the top, 8 px of room above it.
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-1000, -100], "reviewer/2": [-100, 500] });
    rerender(page(run(), "analyst"));
    expect(scroll.scrollTop).toBe(2500 - 1000 - 8);
    expect(await within(sectionOf("analyst/2")).findByText("Analyst lap 2")).toBeInTheDocument();
    expect(screen.getByTestId("chat-back-live")).toBeInTheDocument();
  });

  it("brings the section the address names into view on a cold opening, and holds it there while the thread loads", async () => {
    // Opened at `/nodes/analyst`: nothing is laid out yet, the thread is too short to scroll.
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-1000, -100], "reviewer/2": [-100, 500] });
    const { rerender } = render(page(run(), "analyst"));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    // The rows land: the section asked for comes to the top instead of the bottom.
    expect(await within(sectionOf("analyst/2")).findByText("Analyst lap 2")).toBeInTheDocument();
    await waitFor(() => expect(scroll.scrollTop).toBe(2500 - 1000 - 8));
    expect(screen.getByTestId("chat-back-live")).toBeInTheDocument();

    // What lands above moves the section: the thread puts it back at the top.
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-800, 100], "reviewer/2": [100, 700] });
    rerender(page(run(), "analyst"));
    expect(scroll.scrollTop).toBe(1492 - 800 - 8);

    // Once the reader moves, the thread no longer holds the section.
    scrollTo(scroll, 600);
    // A frame passes before anything lands: the thread reads where the reader now is.
    await act(() => new Promise<void>((done) => requestAnimationFrame(() => done())));
    rerender(page(run({ writer: nodeState("writer", "running", [["running", 40, null]]) }), "analyst"));
    await within(sectionOf("writer/1")).findByText("Writer here");
    expect(scroll.scrollTop).toBe(600);
  });

  it("hides the brief by default, and shows it in each section by the Apparence", async () => {
    render(page(run()));
    await screen.findByText("Reviewer here");
    await within(sectionOf("analyst/2")).findByText("Analyst lap 2");
    expect(screen.queryAllByTestId("conversation-brief")).toHaveLength(0);
    act(() => setChatBrief(true));
    await waitFor(() => expect(within(sectionOf("reviewer/2")).getByTestId("conversation-brief")).toBeInTheDocument());
    expect(within(sectionOf("analyst/2")).getByTestId("conversation-brief")).toBeInTheDocument();
    act(() => setChatBrief(false));
    expect(screen.queryAllByTestId("conversation-brief")).toHaveLength(0);
  });

  it("keeps the live node's gestures and the Path's bottom on it when the address names a finished node", async () => {
    render(page(run(), "analyst"));
    expect(screen.getByTestId("chat-node-name")).toHaveTextContent("Analyst");
    await screen.findByText("Reviewer here");
    // The working line stays in the live section, under the live node.
    expect(within(sectionOf("reviewer/2")).getByTestId("chat-working")).toBeInTheDocument();
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node\s*live/);
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent("Reviewer");
  });

  it("keeps « Current node » while the reader reads up inside the live section", async () => {
    render(page(run()));
    const scroll = screen.getByTestId("conversation-scroll");
    pane(scroll);
    await screen.findByText("Reviewer here");
    layout({ "analyst/1": [-4000, -3000], "reviewer/1": [-3000, -2000], "analyst/2": [-2000, -300], "reviewer/2": [-300, 900] });
    scrollTo(scroll, 2300);
    expect(await screen.findByTestId("chat-back-live")).toBeInTheDocument();
    expect(screen.getByTestId("chat-path-current")).toHaveTextContent(/Current node\s*live/);
    expect(screen.getByTestId("chat-path-approve")).toBeInTheDocument();
  });
});

