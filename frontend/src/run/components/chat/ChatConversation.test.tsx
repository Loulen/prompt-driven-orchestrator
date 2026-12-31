/**
 * CORE-462: the gestures of the Mode Chat's thread: the « is working… » line
 * and Interrupt, the options of a wait, Approve, the live artifact preview and
 * its Expand. Fixtures of a transcript and of a RunState; the gestures are the
 * existing ones, mocked at their API.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { forgetArtifactReads } from "../../store/useArtifactText";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { RunState } from "../../../shared/generated/RunState";
import type { TranscriptEntry } from "../../../shared/generated/TranscriptEntry";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

let entries: TranscriptEntry[] = [];
vi.mock("../../api/transcript", () => ({
  fetchTranscriptPage: async (_r: string, _n: string, _i: number, after: number, limit: number) => ({
    available: true,
    harness: "claude",
    entries: entries.slice(after, after + limit),
    total: entries.length,
    messages: entries.length,
    tool_calls: 0,
  }),
  fetchToolCallDetail: vi.fn(),
}));
const replyToNode = vi.fn();
vi.mock("../../../session/api/sessions", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  replyToNode: (...args: unknown[]) => replyToNode(...args),
}));
vi.mock("../../../session/components/TmuxTerminal", () => ({
  default: ({ session }: { session: string }) => <div data-testid="tmux-terminal" data-session={session} />,
}));
const interruptNode = vi.fn();
vi.mock("../../../session/api/interrupt", () => ({
  interruptNode: (...args: unknown[]) => interruptNode(...args),
}));
const markNodeDone = vi.fn();
vi.mock("../../api/completion", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  markNodeDone: (...args: unknown[]) => markNodeDone(...args),
}));
let live: LiveArtifactIO[] = [];
let artifactText = "---\ntitle: x\n---\n# Report body\n\nAll good.";
/** A file's own text, when a test gives one; any other file reads `artifactText`. */
let texts: Record<string, string> = {};
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchPrompt: async () => "",
  fetchNodeIO: async () => ({ inputs: [], outputs: [], live }),
}));
vi.mock("../../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchArtifact: async (_run: string, path: string) => texts[path] ?? artifactText,
}));

const { default: ChatModePage } = await import("./ChatModePage");

function node(overrides: Partial<NodeState> = {}): NodeState {
  return {
    frontmatter_retries: 0,
    node_id: "b",
    harness: "claude",
    status: "running",
    iter: 1,
    started_at: new Date(Date.now() - 65_000).toISOString(),
    completed_at: null,
    failure_reason: null,
    iterations: [{ iter: 1, status: "running", started_at: null, completed_at: null, interactive: true }],
    ...overrides,
  } as NodeState;
}

function run(n: NodeState): RunState {
  return {
    run_id: "r1",
    name: "Nightly",
    pipeline_name: "build",
    status: "running",
    node_defs: [{ id: n.node_id, name: "Tester", node_type: "agent" }],
    nodes: { [n.node_id]: n },
    edges: [],
    loop_states: {},
  } as unknown as RunState;
}

const renderPage = (n: NodeState) =>
  render(<ChatModePage run={run(n)} selectedNodeId={null} runsPane={null} onOpenCanvas={() => {}} />);

const artifact = (over: Partial<LiveArtifactIO> = {}): LiveArtifactIO => ({
  name: "report",
  port_type: "markdown",
  declared: true,
  path: "b/iter-1/live/report.md",
  files: [{ path: "b/iter-1/live/report.md", exists: true, size: 10, frontmatter: null }],
  schema_warnings: [],
  updated_at: "2026-01-01T00:00:00Z",
  ...over,
});

beforeEach(() => {
  // CORE-490: reads are shared by version; a fixture changes a file under the same one.
  forgetArtifactReads();
  entries = [
    { kind: "message", index: 0, speaker: "prompt", text: "Go", at: new Date(Date.now() - 65_000).toISOString() },
    { kind: "tool", index: 1, name: "Bash", summary: "ls -la", status: "pending" },
  ];
  live = [];
  texts = {};
  artifactText = "---\ntitle: x\n---\n# Report body\n\nAll good.";
  replyToNode.mockReset().mockResolvedValue({ ok: true, iter: 1, resumed: false, pilot_elsewhere: false });
  interruptNode.mockReset().mockResolvedValue({ kind: "sent" });
  markNodeDone.mockReset().mockResolvedValue({ kind: "completed" });
});

describe("the agent at work", () => {
  it("shows the action in progress and the time since its turn began", async () => {
    renderPage(node());
    const bar = await screen.findByTestId("chat-working");
    expect(within(bar).getByTestId("chat-working-what")).toHaveTextContent("Bash");
    expect(within(bar).getByTestId("chat-working-what")).toHaveTextContent("ls -la");
    expect(within(bar).getByTestId("chat-working-time")).toHaveTextContent(/1m \d+s/);
  });

  it("says the node is working when no call is in progress", async () => {
    entries = [{ kind: "message", index: 0, speaker: "agent", text: "thinking" }];
    renderPage(node());
    expect(await screen.findByTestId("chat-working-what")).toHaveTextContent("Tester is working…");
  });

  it("says it seems to wait at its prompt once quiet 30 s after its own message, counting from it", async () => {
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go", at: new Date(Date.now() - 120_000).toISOString() },
      { kind: "message", index: 1, speaker: "agent", text: "Done A.", at: new Date(Date.now() - 45_000).toISOString() },
    ];
    renderPage(node());
    const bar = await screen.findByTestId("chat-working");
    await waitFor(() => expect(within(bar).getByTestId("chat-working-what")).toHaveTextContent("Tester seems to wait at its prompt"));
    expect(bar).toHaveAttribute("data-quiet");
    expect(bar.querySelector(".d-spin")).toBeNull();
    expect(within(bar).getByTestId("chat-working-time")).toHaveTextContent(/^4\ds$/);
    expect(within(bar).getByTestId("chat-interrupt")).toBeInTheDocument();
  });

  it("interrupts through the terminal's key, and says why when it could not", async () => {
    renderPage(node());
    fireEvent.click(await screen.findByTestId("chat-interrupt"));
    await waitFor(() => expect(interruptNode).toHaveBeenCalledWith("r1", "b", 1));
    expect(screen.queryByTestId("chat-interrupt-refusal")).toBeNull();
    interruptNode.mockResolvedValue({ kind: "refused", message: "Another browser has control" });
    fireEvent.click(screen.getByTestId("chat-interrupt"));
    expect(await screen.findByTestId("chat-interrupt-refusal")).toHaveTextContent("Another browser has control");
  });

  it("shows no bar and no Interrupt once the agent waits for the person", async () => {
    renderPage(
      node({
        status: "awaiting_user",
        awaiting: { cause: "declared", since: "2026-01-01T00:00:00Z", message: "Which?", options: ["A", "B"] },
      } as Partial<NodeState>),
    );
    await screen.findByTestId("reply-box");
    expect(screen.queryByTestId("chat-working")).toBeNull();
    expect(screen.queryByTestId("chat-interrupt")).toBeNull();
  });

  it("keeps the lifecycle gestures out of the thread", async () => {
    renderPage(node());
    await screen.findByTestId("chat-working");
    for (const label of ["Retry", "Start", "Restart", "Stop"]) {
      expect(screen.queryByRole("button", { name: new RegExp(`^${label}`) })).toBeNull();
    }
  });
});

describe("options of a declared wait", () => {
  const waiting = () =>
    node({
      status: "awaiting_user",
      awaiting: { cause: "declared", since: "2026-01-01T00:00:00Z", message: "Which?", options: ["Staging", "Prod"] },
    } as Partial<NodeState>);

  it("are the answers the node proposes; a click fills the line, Enter sends it (CORE-482)", async () => {
    renderPage(waiting());
    await screen.findByTestId("reply-options");
    // The line above the box says who waits and for what (CORE-488), the answers under it.
    expect(screen.getByTestId("chat-input-needed")).toHaveTextContent("Tester is waiting for your answer · Which?");
    expect(screen.queryByTestId("chat-input-needed-terminal")).toBeNull();
    fireEvent.click(screen.getByTestId("reply-option-1"));
    const input = within(screen.getByTestId("reply-box")).getByRole("textbox");
    expect(input).toHaveValue("Prod");
    expect(input).toHaveFocus();
    expect(replyToNode).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "b", 1, "Prod"));
  });

  it("with several answers allowed, are checked then sent together, as in the node panel", async () => {
    renderPage(
      node({
        status: "awaiting_user",
        awaiting: { cause: "declared", since: "2026-01-01T00:00:00Z", message: "Which?", options: ["Staging", "Prod"], multi: true },
      } as Partial<NodeState>),
    );
    fireEvent.click(await screen.findByTestId("reply-option-0"));
    fireEvent.click(screen.getByTestId("reply-option-1"));
    expect(within(screen.getByTestId("reply-box")).getByRole("textbox")).toHaveValue("");
    fireEvent.click(screen.getByTestId("reply-options-send"));
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "b", 1, expect.stringContaining("Staging")));
  });

  it("are absent when the node declared none", async () => {
    renderPage(node({ status: "awaiting_user", awaiting: { cause: "declared", since: "2026-01-01T00:00:00Z" } } as Partial<NodeState>));
    await screen.findByTestId("reply-box");
    expect(screen.queryByTestId("reply-options")).toBeNull();
    expect(screen.getByTestId("reply-box")).toHaveAttribute("data-awaiting");
  });
});

describe("the Réponse line (CORE-482)", () => {
  it("sends on Enter and breaks the line on Shift+Enter, to the node named in it", async () => {
    renderPage(node());
    const box = await screen.findByTestId("reply-box");
    // One node with a live session: no recipient to choose (CORE-488).
    expect(within(box).queryByTestId("chat-recipient")).toBeNull();
    const input = within(box).getByRole("textbox");
    expect(input).toHaveAttribute("placeholder", "Message Tester…");
    fireEvent.change(input, { target: { value: "first line" } });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
    expect(replyToNode).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "b", 1, "first line"));
    // No hint line of its own: the keys are in the send icon's tooltip (CORE-488).
    expect(screen.queryByTestId("chat-reply-hint")).toBeNull();
  });

  it("is one field and its send at a phone's width: no recipient, no keyboard hint (CORE-484)", async () => {
    const width = window.innerWidth;
    window.innerWidth = 390;
    try {
      renderPage(node());
      const box = await screen.findByTestId("reply-box");
      expect(within(box).queryByTestId("chat-recipient")).toBeNull();
      expect(screen.queryByTestId("chat-reply-hint")).toBeNull();
      expect(within(box).getByRole("textbox")).toHaveAttribute("placeholder", "Message Tester…");
    } finally {
      window.innerWidth = width;
    }
  });
});

describe("the thread after a Réponse (CORE-484)", () => {
  /** A scroll pane of 1000 px of content in 200 px, its scrollTop clamped like a browser's. */
  function measure(el: HTMLElement) {
    let top = 0;
    Object.defineProperty(el, "scrollHeight", { configurable: true, value: 1000 });
    Object.defineProperty(el, "clientHeight", { configurable: true, value: 200 });
    Object.defineProperty(el, "scrollTop", {
      configurable: true,
      get: () => top,
      set: (v: number) => {
        top = Math.max(0, Math.min(800, v));
      },
    });
  }

  it("goes back to the bottom on send, then brings the person's bubble into view above what follows it", async () => {
    const rect = HTMLElement.prototype.getBoundingClientRect;
    // The bubble lands 300 px above the pane's top: a live artifact under it fills the pane.
    HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
      return { top: this.dataset.from === "human" ? -300 : 0 } as DOMRect;
    };
    try {
      renderPage(node());
      const scroll = await screen.findByTestId("conversation-scroll");
      measure(scroll);
      scroll.scrollTop = 100;
      fireEvent.scroll(scroll);
      const input = within(await screen.findByTestId("reply-box")).getByRole("textbox");
      fireEvent.change(input, { target: { value: "Prod" } });
      fireEvent.keyDown(input, { key: "Enter" });
      await waitFor(() => expect(scroll.scrollTop).toBe(800));
      entries = [...entries, { kind: "message", index: 2, speaker: "prompt", text: "Prod" }];
      await screen.findByTestId("conversation-message-human", {}, { timeout: 4000 });
      // 800 + (-300) - the 8 px margin: the bubble at the top of the pane.
      await waitFor(() => expect(scroll.scrollTop).toBe(492));
    } finally {
      HTMLElement.prototype.getBoundingClientRect = rect;
    }
  });
});

describe("the thread after a Réponse, the Transcript first (CORE-484)", () => {
  it("brings the bubble into view even when the Transcript has it before the daemon answers", async () => {
    const rect = HTMLElement.prototype.getBoundingClientRect;
    HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
      return { top: this.dataset.from === "human" ? -300 : 0 } as DOMRect;
    };
    let answer: (v: unknown) => void = () => {};
    replyToNode.mockReset().mockReturnValue(new Promise((resolve) => (answer = resolve)));
    try {
      renderPage(node());
      const scroll = await screen.findByTestId("conversation-scroll");
      let top = 0;
      Object.defineProperty(scroll, "scrollHeight", { configurable: true, value: 1000 });
      Object.defineProperty(scroll, "clientHeight", { configurable: true, value: 200 });
      Object.defineProperty(scroll, "scrollTop", {
        configurable: true,
        get: () => top,
        set: (v: number) => (top = Math.max(0, Math.min(800, v))),
      });
      const input = within(await screen.findByTestId("reply-box")).getByRole("textbox");
      fireEvent.change(input, { target: { value: "Prod" } });
      fireEvent.keyDown(input, { key: "Enter" });
      entries = [...entries, { kind: "message", index: 2, speaker: "prompt", text: "Prod" }];
      await screen.findByTestId("conversation-message-human", {}, { timeout: 4000 });
      await waitFor(() => expect(scroll.scrollTop).toBe(492));
      answer({ ok: true, iter: 1, resumed: false, pilot_elsewhere: false });
    } finally {
      HTMLElement.prototype.getBoundingClientRect = rect;
    }
  });
});

describe("the roles of the thread (CORE-482)", () => {
  it("tells the agent, the person, the tool calls and PDO's brief apart", async () => {
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go" },
      { kind: "message", index: 1, speaker: "agent", text: "Looking" },
      { kind: "tool", index: 2, name: "Bash", summary: "ls", status: "ok" },
      { kind: "tool", index: 3, name: "Read", summary: "README.md", status: "ok" },
      { kind: "message", index: 4, speaker: "prompt", text: "Stripe" },
    ];
    renderPage(node());
    expect(await screen.findByTestId("conversation-message-agent")).toHaveAttribute("data-from", "agent");
    expect(screen.getByTestId("conversation-message-human")).toHaveAttribute("data-from", "human");
    expect(screen.getByTestId("conversation-activity")).toHaveTextContent("2 actions· Bash ls, Read README.md");
  });

  it("says « no result » of a call the node ended without answering (CORE-662)", async () => {
    renderPage(node({ status: "interrupted", completed_at: new Date().toISOString() }));
    const row = await screen.findByTestId("conversation-activity");
    expect(row).toHaveTextContent("1 action· Bash ls -lano result");
    expect(row).toHaveAttribute("data-state", "unanswered");
  });
});

describe("Approve", () => {
  const ready = () =>
    node({
      status: "awaiting_user",
      awaiting: { cause: "completion_not_released", since: "2026-01-01T00:00:00Z" },
    } as Partial<NodeState>);

  it("releases an interactive node that is ready, from the Path", async () => {
    renderPage(ready());
    const button = await screen.findByTestId("chat-approve-btn");
    expect(screen.getByTestId("chat-path-current")).toContainElement(button);
    await waitFor(() => expect(button).toBeEnabled());
    fireEvent.click(button);
    await waitFor(() => expect(markNodeDone).toHaveBeenCalledWith("r1", "b", 1));
  });

  it("is also a check in the head of the thread, the same action", async () => {
    renderPage(ready());
    const check = await screen.findByTestId("chat-approve-head-btn");
    expect(check).toHaveAccessibleName("Approve");
    expect(check.closest("header")).not.toBeNull();
    await waitFor(() => expect(check).not.toHaveAttribute("aria-disabled"));
    fireEvent.click(check);
    await waitFor(() => expect(markNodeDone).toHaveBeenCalledWith("r1", "b", 1));
  });

  it("is not offered on a node that is not interactive", async () => {
    const n = ready();
    n.iterations = [{ iter: 1, status: "awaiting_user", started_at: null, completed_at: null, interactive: false }];
    renderPage(n);
    await screen.findByTestId("reply-box");
    expect(screen.queryByTestId("chat-approve")).toBeNull();
    expect(screen.queryByTestId("chat-approve-head")).toBeNull();
  });
});

describe("an Approve turned down (CORE-723)", () => {
  const refusal = (slug: string, message: string, recoverable: boolean) => ({
    kind: "refused",
    slug,
    recoverable,
    message,
    missing: [],
    violations: [],
    body: {},
  });
  const isStopped = "node b iter 1 is Stopped: cannot complete";
  const page = (status: NodeState["status"]) => (
    <ChatModePage
      run={run(node({ status, iterations: [{ iter: 1, status, started_at: null, completed_at: null, interactive: true }] } as Partial<NodeState>))}
      selectedNodeId={null}
      runsPane={null}
      onOpenCanvas={() => {}}
    />
  );
  const approve = async () => {
    const check = await screen.findByTestId("chat-approve-head-btn");
    await waitFor(() => expect(check).not.toHaveAttribute("aria-disabled"));
    fireEvent.click(check);
  };

  it("says why under the head when the node stopped meanwhile, until it runs again", async () => {
    let answer: (v: unknown) => void = () => {};
    markNodeDone.mockImplementation(() => new Promise((r) => (answer = r)));
    const { rerender } = render(page("running"));
    await approve();
    rerender(page("stopped"));
    expect(screen.queryByTestId("mark-complete-verdict")).toBeNull();
    await act(async () => answer(refusal("completion_rejected", isStopped, false)));
    expect(screen.queryByTestId("chat-approve-head")).toBeNull();
    const verdict = screen.getByTestId("mark-complete-verdict");
    expect(verdict).toHaveTextContent(isStopped);
    expect(verdict).not.toHaveTextContent("now failed");
    rerender(page("running"));
    expect(screen.queryByTestId("mark-complete-verdict")).toBeNull();
  });

  it("says any other refusal too, beside an Approve still offered", async () => {
    markNodeDone.mockResolvedValue(refusal("missing_outputs", "outputs are incomplete", true));
    render(page("awaiting_user"));
    await approve();
    expect(await screen.findByTestId("mark-complete-verdict")).toHaveTextContent("outputs are incomplete");
    expect(screen.getByTestId("chat-approve-head")).toBeInTheDocument();
  });

  it("stays in sight when the terminal takes the thread's place", async () => {
    markNodeDone.mockResolvedValue(refusal("missing_outputs", "outputs are incomplete", true));
    render(page("awaiting_user"));
    fireEvent.click(await screen.findByTestId("chat-open-terminal"));
    await approve();
    const verdict = await screen.findByTestId("mark-complete-verdict");
    expect(screen.getByTestId("chat-conversation")).not.toContainElement(verdict);
  });

  it("shows in the Path's drawer on a phone when Approve was clicked there", async () => {
    const width = window.innerWidth;
    window.innerWidth = 390;
    try {
      markNodeDone.mockResolvedValue(refusal("missing_outputs", "outputs are incomplete", true));
      render(page("awaiting_user"));
      fireEvent.click(screen.getByTestId("chat-open-path"));
      const button = await screen.findByTestId("chat-approve-btn");
      await waitFor(() => expect(button).not.toHaveAttribute("aria-disabled"));
      fireEvent.click(button);
      const verdict = await screen.findByTestId("mark-complete-verdict");
      expect(screen.getByTestId("chat-path-zone")).toContainElement(verdict);
      fireEvent.click(screen.getByTestId("chat-path-zone-close"));
      expect(screen.getByTestId("chat-thread")).toContainElement(screen.getByTestId("mark-complete-verdict"));
    } finally {
      window.innerWidth = width;
    }
  });
});

describe("the live artifact", () => {
  it("of a component shows in the thread, marked live, then Expand opens the enlarged panel", async () => {
    artifactText = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    live = [artifact({ name: "results" })];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    expect(within(preview).getByTestId("chat-live-mark")).toHaveTextContent("live");
    await within(preview).findByTestId("injected-table");
    fireEvent.click(within(preview).getByTestId("chat-live-expand"));
    expect(await screen.findByTestId("artifact-modal")).toBeInTheDocument();
  });

  it("of text alone stays out of the thread: only the Files list it (CORE-490)", async () => {
    live = [artifact()];
    renderPage(node());
    const row = await within(screen.getByTestId("chat-files")).findByTestId("chat-live-row");
    await waitFor(() => expect(within(row).getByTestId("chat-live-type")).toHaveTextContent("markdown"));
    expect(screen.queryByTestId("chat-live-artifact")).toBeNull();
    expect(screen.queryByTestId("chat-live-body")).toBeNull();
  });

  it("renders a live artifact of a component by the catalogue, with no « injected » label", async () => {
    artifactText = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    live = [artifact({ name: "results" })];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    expect(await within(preview).findByTestId("injected-table")).toBeInTheDocument();
    expect(within(preview).getByTestId("chat-live-component")).toBeInTheDocument();
    expect(preview.querySelector("header")).not.toHaveTextContent(/injected|graph/i);
  });

  it("frames a component's artifact once: kind, caption, file, live and time in the header (CORE-482)", async () => {
    artifactText = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    live = [artifact({ name: "results", files: [{ path: "b/iter-1/live/results.md", exists: true, size: 10, frontmatter: null }] })];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    const table = await within(preview).findByTestId("injected-table");
    await waitFor(() => expect(preview).toHaveAttribute("data-kind", "Table"));
    const head = preview.querySelector("header")!;
    expect(within(head).getByTestId("chat-frame-title")).toHaveTextContent("Results");
    expect(head).toHaveTextContent("live/results.md");
    expect(head).toHaveTextContent(/\d\d:\d\d/);
    expect(table).toHaveAttribute("data-framed");
    expect(within(preview).getAllByText("Results")).toHaveLength(1);
    expect(table.closest(".ri-cv__msg")).toBeNull();
  });

  it("enlarges a component's artifact like a component of a message: its caption once, its tools in the header (CORE-482)", async () => {
    artifactText = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    live = [artifact({ name: "results" })];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    await within(preview).findByTestId("injected-table");
    fireEvent.click(within(preview).getByTestId("chat-live-expand"));
    const modal = await screen.findByTestId("artifact-modal");
    expect(within(modal).getByTestId("chat-expanded-head")).toHaveTextContent("Results");
    const table = await within(modal).findByTestId("injected-table");
    expect(table).toHaveAttribute("data-framed");
    expect(within(modal).getAllByText("Results")).toHaveLength(1);
    // Its meta line names the kind only, as a message's component does: no Run, no size.
    await waitFor(() => expect(within(modal).getByTestId("artifact-meta")).toHaveTextContent(/^markdown$/));
  });

  it("names the file and the time of the write in the enlarged panel, which a phone's frame leaves out (CORE-484)", async () => {
    artifactText = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    live = [artifact({ name: "results", files: [{ path: "b/iter-1/live/results.md", exists: true, size: 10, frontmatter: null }] })];
    const width = window.innerWidth;
    window.innerWidth = 390;
    try {
      renderPage(node());
      const preview = await screen.findByTestId("chat-live-artifact");
      await waitFor(() => expect(preview).toHaveAttribute("data-kind", "Table"));
      expect(preview.querySelector("header")).not.toHaveTextContent("live/results.md");
      fireEvent.click(within(preview).getByRole("button", { name: "Expand" }));
      const head = await screen.findByTestId("chat-expanded-head");
      expect(head).toHaveTextContent("live/results.md");
      expect(head).toHaveTextContent(/\d\d:\d\d/);
    } finally {
      window.innerWidth = width;
    }
  });

  it("shows a table among text whole, not cut to a preview (CORE-482)", async () => {
    artifactText = 'Some context.\n\n```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```\n\nMore text.';
    live = [artifact({ name: "mixed" })];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    await within(preview).findByTestId("injected-table");
    expect(preview.querySelector(".chat-art__body")).not.toHaveAttribute("data-cut");
  });

  it("keeps a form sent once the thread holds its Réponse, written after the artifact (reload, CORE-482)", async () => {
    artifactText = '```openui\nroot = Form([{name: "env", label: "Environment", type: "choice", options: ["staging","prod"]}], "Deploy")\n```';
    live = [artifact({ name: "deploy", updated_at: "2026-01-01T00:00:00Z" })];
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go", at: "2025-12-31T23:59:00Z" },
      { kind: "message", index: 1, speaker: "prompt", text: "Form reply: env: staging", at: "2026-01-01T00:01:00Z" },
    ];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    const form = await within(preview).findByTestId("injected-form");
    expect(form).toHaveAttribute("data-state", "sent");
  });

  it("poses the form again when the artifact is written after the last Réponse", async () => {
    artifactText = '```openui\nroot = Form([{name: "env", label: "Environment", type: "choice", options: ["staging","prod"]}], "Deploy")\n```';
    live = [artifact({ name: "deploy", updated_at: "2026-01-01T00:05:00Z" })];
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go", at: "2025-12-31T23:59:00Z" },
      { kind: "message", index: 1, speaker: "prompt", text: "Form reply: env: staging", at: "2026-01-01T00:01:00Z" },
    ];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    const form = await within(preview).findByTestId("injected-form");
    expect(form).not.toHaveAttribute("data-state");
  });

  it("shows nothing for an artifact not produced yet", async () => {
    live = [artifact({ files: [{ path: "p", exists: false, size: null, frontmatter: null }] })];
    renderPage(node());
    await screen.findByTestId("chat-working");
    expect(screen.queryByTestId("chat-live-artifact")).toBeNull();
  });
});

describe("a component born of a live artifact's write (CORE-483)", () => {
  const ROOT = "/repo/.pdo/artifacts";
  const TABLE = '```openui\nroot = Table(["Step","Status"], [["Cart", "done"]], "Checkout steps")\n```';
  const results = () =>
    artifact({ name: "results", path: "b/iter-1/live/results.md", files: [{ path: "b/iter-1/live/results.md", exists: true, size: 10, frontmatter: null }] });
  const write = (index: number, name = "Write", path = `${ROOT}/b/iter-1/live/results.md`): TranscriptEntry => ({
    kind: "tool",
    index,
    name,
    summary: path,
    status: "ok",
  });
  const say = (index: number, text: string): TranscriptEntry => ({ kind: "message", index, speaker: "agent", text });
  /** The thread's own rows and frames, in their order on screen. */
  const order = () =>
    Array.from(screen.getByTestId("conversation-scroll").querySelectorAll("[data-testid]"))
      .map((el) => el.getAttribute("data-testid"))
      .filter((id) => id === "conversation-activity" || id === "chat-live-artifact" || id === "conversation-message-agent");

  it("is posed in the thread under the row of actions that wrote its file, not at the foot", async () => {
    artifactText = TABLE;
    live = [results()];
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go" },
      say(1, "Here are the steps."),
      write(2),
      say(3, "Anything else?"),
    ];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    await within(preview).findByTestId("injected-table");
    expect(order()).toEqual(["conversation-message-agent", "conversation-activity", "chat-live-artifact", "conversation-message-agent"]);
    expect(screen.getByTestId("conversation-activity")).toHaveTextContent("Write live/results.md");
    expect(preview.querySelector("header")).not.toHaveTextContent("write");
  });

  it("stays under its first write once rewritten, updated in place, its header counting the writes (CORE-490)", async () => {
    artifactText = TABLE;
    live = [results()];
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go" },
      write(1),
      say(2, "Add a row?"),
      { kind: "message", index: 3, speaker: "prompt", text: "Yes" },
      { kind: "tool", index: 4, name: "Edit", summary: "/repo/src/cart.ts", status: "ok" },
      write(5, "Edit"),
    ];
    renderPage(node());
    await within(await screen.findByTestId("chat-live-artifact")).findByTestId("injected-table");
    expect(screen.getAllByTestId("chat-live-artifact")).toHaveLength(1);
    expect(order()).toEqual(["conversation-activity", "chat-live-artifact", "conversation-message-agent", "conversation-activity"]);
    expect(screen.getByTestId("chat-live-artifact").querySelector("header")).toHaveTextContent(/\d\d:\d\d · 2nd write/);
  });

  it("closes its node's section when no write of the rows names it (a Bash redirection), never a text artifact (CORE-490)", async () => {
    texts = { "b/iter-1/live/report.md": "# Progress" };
    artifactText = TABLE;
    live = [artifact(), results()];
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go" },
      { kind: "tool", index: 1, name: "Bash", summary: "cat > live/results.md", status: "ok" },
      say(2, "Table written."),
    ];
    renderPage(node());
    const frame = await screen.findByTestId("chat-live-artifact");
    await within(frame).findByTestId("injected-table");
    expect(frame).toHaveAttribute("data-live", "results");
    expect(screen.getAllByTestId("chat-live-artifact")).toHaveLength(1);
    expect(order()).toEqual(["conversation-activity", "conversation-message-agent", "chat-live-artifact"]);
  });

  it("is written nowhere in the message: a message that only says what it shows stays text", async () => {
    artifactText = TABLE;
    live = [results()];
    entries = [{ kind: "message", index: 0, speaker: "prompt", text: "Go" }, say(1, "The steps are in the table."), write(2)];
    renderPage(node());
    await screen.findByTestId("chat-live-artifact");
    expect(screen.queryByTestId("chat-component")).toBeNull();
  });

  it("still renders a block an agent wrote in its message (earlier Runs)", async () => {
    entries = [{ kind: "message", index: 0, speaker: "prompt", text: "Go" }, say(1, TABLE)];
    renderPage(node());
    const frame = await screen.findByTestId("chat-component");
    expect(await within(frame).findByTestId("injected-table")).toBeInTheDocument();
    expect(screen.queryByTestId("chat-live-artifact")).toBeNull();
  });

  it("shows only the component: a live artifact of text, written alongside, is in the Files alone (CORE-490)", async () => {
    texts = { "b/iter-1/live/report.md": "# Progress\n\nStep 3/4." };
    artifactText = TABLE;
    live = [artifact(), results()];
    entries = [
      { kind: "message", index: 0, speaker: "prompt", text: "Go" },
      write(1, "Write", `${ROOT}/b/iter-1/live/report.md`),
      say(2, "Now the table."),
      write(3),
    ];
    renderPage(node());
    const frame = await screen.findByTestId("chat-live-artifact");
    await within(frame).findByTestId("injected-table");
    expect(screen.getAllByTestId("chat-live-artifact")).toHaveLength(1);
    expect(frame).toHaveAttribute("data-live", "results");
    expect(order()).toEqual(["conversation-activity", "conversation-message-agent", "conversation-activity", "chat-live-artifact"]);
    const rows = within(screen.getByTestId("chat-files-live")).getAllByTestId("chat-live-row");
    expect(rows.map((r) => r.getAttribute("data-live"))).toEqual(["report", "results"]);
  });

  it("sends its form's Réponse as readable text and marks it answered", async () => {
    artifactText = '```openui\nroot = Form([{name: "env", label: "Environment", type: "choice", options: ["staging","prod"], required: true}], "Deploy")\n```';
    live = [artifact({ name: "deploy", files: [{ path: "b/iter-1/live/deploy.md", exists: true, size: 10, frontmatter: null }] })];
    entries = [{ kind: "message", index: 0, speaker: "prompt", text: "Go" }, write(1, "Write", `${ROOT}/b/iter-1/live/deploy.md`)];
    renderPage(node());
    const form = await within(await screen.findByTestId("chat-live-artifact")).findByTestId("injected-form");
    fireEvent.change(within(form).getByRole("combobox"), { target: { value: "staging" } });
    fireEvent.click(within(form).getByTestId("injected-form-submit"));
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "b", 1, "Form reply: env: staging"));
    await waitFor(() => expect(form).toHaveAttribute("data-state", "sent"));
  });

  it("lets « Ask about » of its diagram fill the Réponse line without sending", async () => {
    artifactText =
      '```openui\nroot = Architecture([{id: "api", title: "Checkout API"}, {id: "web", title: "Web shop"}], [{from: "web", to: "api"}], [], "Checkout flow")\n```';
    live = [artifact({ name: "architecture", files: [{ path: "b/iter-1/live/architecture.md", exists: true, size: 10, frontmatter: null }] })];
    entries = [{ kind: "message", index: 0, speaker: "prompt", text: "Go" }, write(1, "Write", `${ROOT}/b/iter-1/live/architecture.md`)];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-artifact");
    fireEvent.click(await within(preview).findByTestId("arch-node-api"));
    fireEvent.click(within(preview).getByTestId("arch-ask"));
    expect(within(screen.getByTestId("reply-box")).getByRole("textbox")).toHaveValue("About Checkout API: ");
    expect(replyToNode).not.toHaveBeenCalled();
  });
});

describe("the Réponse line, CORE-488", () => {
  it("leaves silently: the box empties, no « Sent » line", async () => {
    renderPage(node());
    const input = within(await screen.findByTestId("reply-box")).getByRole("textbox");
    fireEvent.change(input, { target: { value: "go on" } });
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(input).toHaveValue(""));
    expect(screen.queryByTestId("reply-status")).toBeNull();
    expect(screen.queryByText(/Sent —/)).toBeNull();
  });

  it("keeps the text on a refusal, and says it above the field", async () => {
    replyToNode.mockRejectedValue(new Error("the node no longer has a live session."));
    renderPage(node());
    const input = within(await screen.findByTestId("reply-box")).getByRole("textbox");
    fireEvent.change(input, { target: { value: "go on" } });
    fireEvent.keyDown(input, { key: "Enter" });
    const status = await screen.findByTestId("reply-status");
    expect(status).toHaveTextContent("Not sent: the node no longer has a live session. Your text is kept.");
    expect(status).toHaveAttribute("role", "alert");
    expect(input).toHaveValue("go on");
  });

  it("says a permission only the terminal shows above the box, and opens the terminal in the thread's place", async () => {
    renderPage(
      node({ status: "awaiting_user", awaiting: { cause: "declared", since: "2026-01-01T00:00:00Z" } } as Partial<NodeState>),
    );
    const line = await screen.findByTestId("chat-input-needed");
    await waitFor(() => expect(line).toHaveTextContent("Tester asks your permission in its terminal · to run Bash: ls -la"));
    // The thread no longer carries its own « Your input needed » card.
    expect(screen.queryByTestId("conversation-open-terminal")).toBeNull();
    fireEvent.click(screen.getByTestId("chat-input-needed-terminal"));
    expect(await screen.findByTestId("tmux-terminal")).toHaveAttribute("data-session", "pdo-r1-b-iter-1");
  });

  it("names the harness of a dialog only its terminal shows", async () => {
    renderPage(
      node({
        status: "awaiting_user",
        awaiting: {
          cause: "harness_dialog",
          since: "2026-01-01T00:00:00Z",
          message: "Do you trust the managed settings?",
          dialog: { id: "managed", title: "Managed settings", hint: "", summary: "trust your organization's managed settings? 1 (yes) or 2 (exit)" },
        },
      } as Partial<NodeState>),
    );
    expect(await screen.findByTestId("chat-input-needed")).toHaveTextContent(
      "Claude Code is asking you in Tester's terminal · trust your organization's managed settings? 1 (yes) or 2 (exit)",
    );
  });

  it("shows no line while the agent works", async () => {
    renderPage(node());
    await screen.findByTestId("reply-box");
    expect(screen.queryByTestId("chat-input-needed")).toBeNull();
  });
});
