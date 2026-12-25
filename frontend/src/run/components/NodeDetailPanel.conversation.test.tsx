/**
 * CORE-363: the Mode Conversation of a node's panel. An agent node opens on
 * its Conversation — the Transcript read as a thread, no terminal mounted —
 * under `Terminal | Conversation` tabs; the tab chosen is the Actor's
 * Apparence. A script node, or a harness PDO does not read, shows its
 * terminal with the Conversation greyed and saying why. « Open the terminal »
 * switches this panel only.
 */
import { AGENT_MIN_ROWS } from "../../session/model/minRows";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";
import type { SecretRequest } from "../../shared/generated/SecretRequest";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";
import type { TranscriptPage } from "../../shared/generated/TranscriptPage";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(async (questions: unknown[]) => questions.map(() => ({ decision: "allow" }))),
}));
vi.mock("../../settings/api/settings", () => ({
  fetchArtifact: vi.fn(),
  artifactUrl: (runId: string, path: string) => `/runs/${runId}/artifact?path=${path}`,
}));
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
vi.mock("../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../api/commands", () => ({ killNode: vi.fn(), restartNode: vi.fn() }));
vi.mock("../api/completion", () => ({ markNodeDone: vi.fn(), releaseNodeCompletion: vi.fn() }));
vi.mock("../api/nodes", () => ({
  fetchPrompt: vi.fn().mockResolvedValue(""),
  fetchNodeIO: vi.fn().mockResolvedValue({ inputs: [], outputs: [] }),
  stopNode: vi.fn(),
  retryNode: vi.fn(),
  retryNodePreview: vi.fn(),
  startNode: vi.fn(),
}));
vi.mock("../../workspace/api/provisioning", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/provisioning")>()),
  previewProvisioning: vi.fn().mockResolvedValue({ entries: [], rules: [], conflicts: [] }),
}));
vi.mock("../../session/components/TmuxTerminal", () => ({
  default: ({ minRows }: { minRows?: number }) => <div data-testid="tmux-terminal" data-min-rows={minRows} />,
}));
vi.mock("../../shared/ui/resizable", () => ({
  ResizablePanelGroup: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
  ResizablePanel: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
  ResizableHandle: () => <div />,
}));
const fetchTranscriptPage = vi.fn();
vi.mock("../api/transcript", () => ({
  fetchTranscriptPage: (...args: unknown[]) => fetchTranscriptPage(...args),
  fetchToolCallDetail: vi.fn().mockResolvedValue({ input: "ls", output: "a\nb", diff: [], is_error: false, truncated: false }),
}));
const saveAppearance = vi.fn();
vi.mock("../../settings/api/appearance", () => ({
  fetchAppearance: vi.fn().mockResolvedValue({ appearance: null }),
  saveAppearance: (...args: unknown[]) => saveAppearance(...args),
}));

const { default: NodeDetailPanel } = await import("./NodeDetailPanel");
const { resetAppearance } = await import("../../hooks/useAppearance");
const { resetUnreadable } = await import("../store/unreadableTranscripts");
const { pinTerminalPanel, pinConversationPanel } = await import("../../test/appearance");
const { TRANSCRIPT_POLL_MS } = await import("../store/useTranscript");

function node(overrides: Partial<NodeState> = {}): NodeState {
  return {
    frontmatter_retries: 0,
    node_id: "worker",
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

const THREAD: TranscriptEntry[] = [
  { kind: "message", index: 0, speaker: "prompt", text: "# PDO Runtime Preamble\nDo the thing." },
  { kind: "tool", index: 1, name: "Bash", summary: "cat output.md", status: "ok" },
  { kind: "tool", index: 2, name: "Read", summary: "panel.tsx", status: "ok" },
  { kind: "message", index: 3, speaker: "agent", text: "I read the **panel**." },
  { kind: "message", index: 4, speaker: "prompt", text: "[pdo-runtime] your output is missing" },
  { kind: "message", index: 5, speaker: "prompt", text: "Keep going" },
  { kind: "tool", index: 6, name: "Bash", summary: "vite build", status: "pending" },
];

/** The daemon's paging: `limit` entries from `after`, where the next page starts, the counts of the whole transcript. */
function serve(entries: TranscriptEntry[], extra: Partial<TranscriptPage> = {}): void {
  fetchTranscriptPage.mockReset().mockImplementation(async (_run: string, _node: string, _iter: number, after: number, limit: number) => ({
    ...page(entries, extra),
    entries: entries.slice(after, after + limit),
    ...(after + limit < entries.length ? { next: after + limit } : {}),
  }));
}

function page(entries: TranscriptEntry[], extra: Partial<TranscriptPage> = {}): TranscriptPage {
  return {
    available: true,
    harness: "claude",
    entries,
    total: entries.length,
    messages: entries.filter((e) => e.kind === "message").length,
    tool_calls: entries.filter((e) => e.kind === "tool").length,
    ...extra,
  };
}

beforeEach(() => {
  localStorage.clear();
  // The Terminal is the default: these tests are about the Conversation.
  pinConversationPanel();
  resetUnreadable();
  saveAppearance.mockReset().mockImplementation(async (document: unknown) => ({ appearance: document }));
  serve(THREAD);
});
afterEach(() => {
  localStorage.clear();
  resetAppearance();
});

const tab = (mode: "conversation" | "terminal") => screen.getByTestId(`session-tab-${mode}`);

describe("the Mode Conversation of a node's panel (CORE-363)", () => {
  it("opens an agent node on its Conversation: the thread, no terminal", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    expect(tab("conversation")).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByTestId("tmux-terminal")).toBeNull();
    expect(await screen.findByTestId("conversation-brief")).toHaveTextContent("Instructions PDO gave the agent");
    // Chronological: the brief, the folded calls, the agent, PDO's line, a person, the running call.
    const rows = screen.getByTestId("conversation-view").querySelectorAll(".ri-cv__list > *");
    expect(Array.from(rows, (row) => row.getAttribute("data-testid"))).toEqual([
      "conversation-brief",
      "conversation-activity",
      "conversation-message-agent",
      "conversation-runtime",
      "conversation-message-human",
      "conversation-activity",
    ]);
    expect(screen.getByTestId("conversation-runtime")).toHaveTextContent("PDO: your output is missing");
    const [done, running] = screen.getAllByTestId("conversation-activity");
    expect(done).toHaveAttribute("data-state", "done");
    // Folded, a row names its first call (or the one still running).
    expect(done).toHaveTextContent("Bash· cat output.md+1");
    expect(running).toHaveAttribute("data-state", "running");
    // The Transcript tab below is still there, the same as before.
    expect(screen.getByTestId("detail-tabs")).toHaveTextContent("Transcript");
  });

  it("unfolds an activity into its calls, and the brief into the prompt", async () => {
    const user = userEvent.setup();
    render(<NodeDetailPanel node={node()} runId="r1" />);
    const [done] = await screen.findAllByTestId("conversation-activity");
    await user.click(done.querySelector("button")!);
    const calls = within(screen.getByTestId("conversation-activity-calls"));
    expect(calls.getAllByTestId("transcript-tool-toggle").map((b) => b.textContent)).toEqual([
      expect.stringContaining("cat output.md"),
      expect.stringContaining("panel.tsx"),
    ]);
    await user.click(screen.getByText("Instructions PDO gave the agent"));
    expect(screen.getByTestId("conversation-brief-body")).toHaveTextContent("Do the thing.");
  });

  describe("a secret its agent requests", () => {
    const awaiting = { cause: "secret_requested", message: "secret DEMO", secret: "DEMO", since: "2026-12-24T10:00:00Z" };
    const waiting = () => node({ status: "awaiting_user", awaiting });
    const requests: SecretRequest[] = [
      { name: "DEMO", node_id: "worker", iter: 1, requested_at: "2026-12-24T10:00:00Z", state: "open" },
    ];

    it("closes the thread with its card, the reply box saying where the value goes", async () => {
      render(<NodeDetailPanel node={waiting()} runId="r1" secretRequests={requests} />);
      await screen.findByTestId("conversation-brief");
      const rows = screen.getByTestId("conversation-view").querySelectorAll(".ri-cv__list > *");
      expect(rows[rows.length - 1]).toHaveAttribute("data-testid", "secret-card");
      expect(screen.getByTestId("awaiting-banner-title")).toHaveTextContent("Secret requested");
      expect(screen.getByTestId("secret-notice")).toHaveTextContent("Don't paste the value here");
      expect(screen.getByTestId("reply-box")).toHaveAttribute("data-awaiting");
      expect(screen.getByTestId("reply-input")).toHaveAttribute("placeholder", "Message the agent…");
    });

    it("keeps its card under the Terminal, which shows no thread", () => {
      pinTerminalPanel();
      render(<NodeDetailPanel node={waiting()} runId="r1" secretRequests={requests} />);
      // The card takes its height from the area, never from the agent's window.
      expect(screen.getByTestId("tmux-terminal")).toHaveAttribute("data-min-rows", String(AGENT_MIN_ROWS));
      // Right after the session's body: the layout that leaves the terminal its place.
      const under = screen.getByTestId("under-terminal");
      expect(within(under).getByTestId("secret-value")).toBeInTheDocument();
      expect(under.previousElementSibling).toHaveClass("ri-session__body");
    });

    it("gives a script's terminal the rows its area shows", () => {
      pinTerminalPanel();
      render(<NodeDetailPanel node={node()} runId="r1" isScript />);
      expect(screen.getByTestId("tmux-terminal")).not.toHaveAttribute("data-min-rows");
    });
  });

  it("lays out its tabs Terminal first, then Conversation", () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    const tabs = within(screen.getByTestId("session-view-switch")).getAllByRole("tab");
    expect(tabs.map((t) => t.getAttribute("data-testid"))).toEqual(["session-tab-terminal", "session-tab-conversation"]);
  });

  it("switches to the Terminal and writes the choice to the Actor's Apparence", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByTestId("conversation-brief");
    fireEvent.click(tab("terminal"));
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
    expect(screen.queryByTestId("conversation-view")).toBeNull();
    await waitFor(() => expect(saveAppearance).toHaveBeenCalled());
    // Back to the default, the Terminal: no deviation left.
    expect(saveAppearance.mock.calls.at(-1)![0]).toMatchObject({ elements: {} });
    fireEvent.click(tab("conversation"));
    expect(await screen.findByTestId("conversation-view")).toBeInTheDocument();
    await waitFor(() =>
      expect(saveAppearance.mock.calls.at(-1)![0]).toMatchObject({ elements: { "run.node.conversation": true } }),
    );
  });

  it("opens on the Terminal for an Actor who chose it", () => {
    pinTerminalPanel();
    render(<NodeDetailPanel node={node()} runId="r1" />);
    expect(tab("terminal")).toHaveAttribute("aria-selected", "true");
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
  });

  it("forces the Terminal on a script node, the Conversation greyed with why", async () => {
    render(<NodeDetailPanel node={node({ harness: undefined })} runId="r1" isScript />);
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
    const conversation = tab("conversation");
    expect(conversation).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(conversation);
    expect(screen.queryByTestId("conversation-view")).toBeNull();
    await userEvent.setup().hover(conversation);
    expect(await screen.findByRole("tooltip")).toHaveTextContent("A script node has no conversation");
    expect(saveAppearance).not.toHaveBeenCalled();
  });

  it("falls back to the Terminal for a harness PDO does not read, and remembers it", async () => {
    serve([], { available: false, harness: "opencode" });
    const { unmount } = render(<NodeDetailPanel node={node({ harness: "opencode" })} runId="r1" />);
    expect(await screen.findByTestId("tmux-terminal")).toBeInTheDocument();
    expect(tab("conversation")).toHaveAttribute("aria-disabled", "true");
    unmount();
    // The next node on that harness opens on its terminal at once.
    render(<NodeDetailPanel node={node({ node_id: "other", harness: "opencode" })} runId="r1" />);
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
  });

  it("offers « Open the terminal » while the agent is blocked in a dialog, switching this panel only", async () => {
    const awaiting = node({
      status: "awaiting_user",
      awaiting: { cause: "declared", message: "Pick a layout", since: "2026-01-01T00:00:00Z" },
    });
    render(<NodeDetailPanel node={awaiting} runId="r1" />);
    fireEvent.click(await screen.findByTestId("conversation-open-terminal-btn"));
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
    expect(tab("terminal")).toHaveAttribute("aria-selected", "true");
    // The Actor's choice stays the Conversation.
    expect(saveAppearance).not.toHaveBeenCalled();
  });

  it("drops the card's switch once the wait that asked for it is over", async () => {
    const awaiting = node({
      status: "awaiting_user",
      awaiting: { cause: "declared", message: "Pick a layout", since: "2026-01-01T00:00:00Z" },
    });
    const { rerender } = render(<NodeDetailPanel node={awaiting} runId="r1" />);
    fireEvent.click(await screen.findByTestId("conversation-open-terminal-btn"));
    expect(tab("terminal")).toHaveAttribute("aria-selected", "true");
    rerender(<NodeDetailPanel node={node()} runId="r1" />);
    await waitFor(() => expect(tab("conversation")).toHaveAttribute("aria-selected", "true"));
    expect(screen.queryByTestId("tmux-terminal")).toBeNull();
    // A later wait does not bring the old switch back.
    rerender(<NodeDetailPanel node={awaiting} runId="r1" />);
    await act(async () => {});
    expect(tab("conversation")).toHaveAttribute("aria-selected", "true");
  });

  it("reads a background task's notice as the harness's line, not a person's", async () => {
    serve([
      THREAD[0],
      { kind: "message", index: 1, speaker: "prompt", text: "<task-notification>\n<summary>Background command done</summary>\n</task-notification>" },
    ]);
    render(<NodeDetailPanel node={node()} runId="r1" />);
    expect(await screen.findByTestId("conversation-notice")).toHaveTextContent("Background command done");
    expect(screen.queryByTestId("conversation-message-human")).toBeNull();
  });

  it("points at the terminal while no message came yet: a dialog may hold the agent", async () => {
    serve([]);
    render(<NodeDetailPanel node={node()} runId="r1" />);
    fireEvent.click(await screen.findByTestId("conversation-empty-terminal"));
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
    expect(saveAppearance).not.toHaveBeenCalled();
  });

  it("offers no terminal card while the agent works, nor on a question the thread reads", async () => {
    serve(THREAD.slice(0, 6));
    const asked = node({
      status: "awaiting_user",
      awaiting: { cause: "declared", message: "Which layout?", since: "2026-01-01T00:00:00Z" },
    });
    const { rerender } = render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByTestId("conversation-brief");
    expect(screen.queryByTestId("conversation-open-terminal")).toBeNull();
    rerender(<NodeDetailPanel node={asked} runId="r1" />);
    await act(async () => {});
    expect(screen.queryByTestId("conversation-open-terminal")).toBeNull();
  });

  it("lets a finished node's thread be read again", async () => {
    const ended = node({ status: "completed", completed_at: "2026-01-01T01:00:00Z" });
    serve(THREAD.slice(0, 4));
    render(<NodeDetailPanel node={ended} runId="r1" isArchived />);
    expect(await screen.findByTestId("conversation-message-agent")).toHaveTextContent("I read the panel.");
    expect(screen.queryByTestId("terminal-minimized")).toBeNull();
  });

  it("shows a native question as its card, answerable, in place of « Open the terminal » (CORE-366)", async () => {
    serve([
      ...THREAD.slice(0, 4),
      {
        kind: "tool",
        index: 4,
        name: "AskUserQuestion",
        summary: "",
        status: "pending",
        question: {
          questions: [
            {
              header: "Layout",
              question: "Should the reply box stay under the Terminal too?",
              multi_select: false,
              options: [
                { label: "Yes, both views", description: "One way to reply, whatever the view" },
                { label: "Conversation only", description: "The terminal has its own input" },
              ],
            },
          ],
        },
      },
    ]);
    const asked = node({
      status: "awaiting_user",
      awaiting: { cause: "declared", message: "Should the reply box stay under the Terminal too?", since: "2026-01-01T00:00:00Z" },
    });
    render(<NodeDetailPanel node={asked} runId="r1" />);
    expect(await screen.findByTestId("question-card")).toHaveTextContent("Your input needed");
    expect(screen.getByTestId("question-chip-0-1")).toHaveTextContent("Conversation only");
    expect(screen.getByTestId("question-submit")).toBeInTheDocument();
    expect(screen.queryByTestId("conversation-open-terminal")).toBeNull();
  });
});

describe("a tool call its iteration ended without answering (CORE-662)", () => {
  const ended = (status: NodeState["status"]) => node({ status, completed_at: "2026-01-01T01:00:00Z" });

  it("reads « no result », not done, once the node is interrupted under the reader's eyes", async () => {
    const { rerender } = render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByTestId("conversation-brief");
    rerender(<NodeDetailPanel node={ended("interrupted")} runId="r1" />);
    const [answered, unanswered] = screen.getAllByTestId("conversation-activity");
    expect(unanswered).toHaveAttribute("data-state", "unanswered");
    expect(unanswered).toHaveTextContent("no result");
    expect(unanswered.querySelector(".d-spin")).toBeNull();
    expect(answered).toHaveAttribute("data-state", "done");
    expect(answered).not.toHaveTextContent("no result");
  });

  it("keeps the cross of a failed call, and says « no result » of the one the row names", async () => {
    serve([
      THREAD[0],
      { kind: "tool", index: 1, name: "Bash", summary: "make", status: "error" },
      { kind: "tool", index: 2, name: "Read", summary: "spec.md", status: "pending" },
    ]);
    render(<NodeDetailPanel node={ended("failed")} runId="r1" />);
    const row = await screen.findByTestId("conversation-activity");
    expect(row).toHaveAttribute("data-state", "error");
    expect(row).toHaveTextContent("Read· spec.mdno result+1");
  });

  describe("read again once the node ended", () => {
    beforeEach(() => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
    });
    afterEach(() => {
      vi.useRealTimers();
    });
    const beat = () => act(() => vi.advanceTimersByTimeAsync(TRANSCRIPT_POLL_MS));

    /** The panel open on a running node whose last call is pending, then that node ended and its last read done. */
    async function endUnderTheReader(status: NodeState["status"]) {
      const { rerender } = render(<NodeDetailPanel node={node()} runId="r1" />);
      await screen.findByTestId("conversation-brief");
      fetchTranscriptPage.mockClear();
      rerender(<NodeDetailPanel node={ended(status)} runId="r1" />);
      await act(async () => {});
      expect(fetchTranscriptPage).toHaveBeenCalledTimes(1);
      expect(screen.getAllByTestId("conversation-activity")[1]).toHaveTextContent("no result");
    }

    it("shows the answer that lands after the node completed, then stops reading", async () => {
      await endUnderTheReader("completed");
      serve([...THREAD.slice(0, 6), { kind: "tool", index: 6, name: "Bash", summary: "vite build", status: "ok" }]);
      await beat();
      const last = screen.getAllByTestId("conversation-activity")[1];
      expect(last).toHaveAttribute("data-state", "done");
      expect(last).not.toHaveTextContent("no result");
      for (let i = 0; i < 3; i += 1) await beat();
      expect(fetchTranscriptPage).toHaveBeenCalledTimes(1);
    });

    it("gives up after five more reads when the answer never lands", async () => {
      await endUnderTheReader("interrupted");
      for (let i = 0; i < 8; i += 1) await beat();
      expect(fetchTranscriptPage).toHaveBeenCalledTimes(1 + 5);
      expect(screen.getAllByTestId("conversation-activity")[1]).toHaveAttribute("data-state", "unanswered");
    });
  });
});

// A session that dies in a tool call, then is resumed, leaves that call without an answer.
describe("a live Conversation behind a tool call without an answer (CORE-649)", () => {
  type Status = "pending" | "ok";
  /** « Go », a Read, a line, a Grep, then the agent's lines: `total` entries in all. */
  const session = (total: number, read: Status, grep: Status = "ok"): TranscriptEntry[] => [
    { kind: "message", index: 0, speaker: "prompt", text: "Go" },
    { kind: "tool", index: 1, name: "Read", summary: "spec.md", status: read },
    { kind: "message", index: 2, speaker: "agent", text: "line 2" },
    { kind: "tool", index: 3, name: "Grep", summary: "debounce", status: grep },
    ...Array.from({ length: total - 4 }, (_, i) => ({
      kind: "message" as const,
      index: i + 4,
      speaker: "agent" as const,
      text: `line ${i + 4}`,
    })),
  ];
  /** `n` live reads, each rendered before the next one starts from what it loaded. */
  const beats = async (n: number) => {
    for (let i = 0; i < n; i += 1) await act(() => vi.advanceTimersByTimeAsync(TRANSCRIPT_POLL_MS));
  };
  const states = () => screen.getAllByTestId("conversation-activity").map((row) => row.getAttribute("data-state"));

  /** The panel open on the whole of a session that has `total` entries. */
  async function openOn(total: number, read: Status, grep: Status = "ok") {
    serve(session(total, read, grep));
    render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByText(`line ${total - 1}`);
    // The oldest entries, when the session is longer than the first page.
    await waitFor(() => expect(states()).toHaveLength(2));
  }

  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  // A page is 50 entries: 49 entries loaded from the call on, then 50.
  it.each([50, 51])("opened on %i entries, keeps following the agent", async (opened) => {
    await openOn(opened, "pending");
    serve(session(opened + 3, "pending"));
    await beats(3);
    expect(screen.getByText(`line ${opened + 2}`)).toBeInTheDocument();
    serve(session(opened + 90, "pending"));
    await beats(3);
    expect(screen.getByText(`line ${opened + 89}`)).toBeInTheDocument();
  });

  it.each([50, 51, 120])("shows the answer that lands once %i entries are written", async (total) => {
    await openOn(total, "pending");
    expect(states()).toEqual(["running", "done"]);
    serve(session(total + 3, "ok"));
    await beats(2);
    expect(states()).toEqual(["done", "done"]);
    expect(screen.getByText(`line ${total + 2}`)).toBeInTheDocument();
  });

  it("shows the answer to one of two calls left without one", async () => {
    await openOn(120, "pending", "pending");
    serve(session(121, "pending", "ok"));
    await beats(2);
    expect(states()).toEqual(["running", "done"]);
    expect(screen.getByText("line 120")).toBeInTheDocument();
  });
});
