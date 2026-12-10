/**
 * CORE-365: the Réponse from a node's panel. Under the Conversation (never
 * under the Terminal, where one types in the terminal itself), on the current
 * iteration while it lives: Enter, Ctrl/⌘+Enter or Send types and submits the
 * message into the agent's session, silently (CORE-488: its bubble is the
 * receipt); the box turns to « Answer » while the agent waits; a refusal reads
 * in the daemon's words and keeps the text.
 */
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";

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
  default: () => <div data-testid="tmux-terminal" />,
}));
vi.mock("../../shared/ui/resizable", () => ({
  ResizablePanelGroup: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
  ResizablePanel: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
  ResizableHandle: () => <div />,
}));
vi.mock("../api/transcript", () => ({
  fetchTranscriptPage: vi.fn().mockResolvedValue({
    available: true,
    harness: "claude",
    entries: [],
    total: 0,
    messages: 0,
    tool_calls: 0,
  }),
  fetchToolCallDetail: vi.fn().mockResolvedValue({ input: "ls", output: "a\nb", diff: [], is_error: false, truncated: false }),
}));
vi.mock("../../settings/api/appearance", () => ({
  fetchAppearance: vi.fn().mockResolvedValue({ appearance: null }),
  saveAppearance: vi.fn(async (document: unknown) => ({ appearance: document })),
}));
const replyToNode = vi.fn();
vi.mock("../../session/api/sessions", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  replyToNode: (...args: unknown[]) => replyToNode(...args),
}));

const { default: NodeDetailPanel } = await import("./NodeDetailPanel");
const { resetAppearance } = await import("../../hooks/useAppearance");
const { pinConversationPanel } = await import("../../test/appearance");
const { resetUnreadable } = await import("../store/unreadableTranscripts");
const { ApiError } = await import("../../shared/http/client");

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

const waiting = (cause: string) =>
  node({ status: "awaiting_user", awaiting: { cause, message: "Which layout?", since: "2026-01-01T00:00:00Z" } });

beforeEach(() => {
  localStorage.clear();
  // The Terminal is the default: these tests are about the Conversation.
  pinConversationPanel();
  resetUnreadable();
  replyToNode.mockReset().mockResolvedValue({ ok: true, iter: 1, resumed: false, pilot_elsewhere: false });
});
afterEach(() => {
  localStorage.clear();
  resetAppearance();
});

const input = () => screen.getByTestId("reply-input") as HTMLTextAreaElement;

describe("the Réponse from a node's panel (CORE-365)", () => {
  it("sends with Enter into the node's current iteration, silently (CORE-488)", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    expect(input()).toHaveAttribute("placeholder", "Message the agent…");
    expect(screen.getByTestId("reply-box")).not.toHaveAttribute("data-awaiting");
    // No hint line under the box until something is sent.
    expect(screen.queryByTestId("reply-status")).toBeNull();
    // Empty: Send is greyed, with why.
    expect(screen.getByTestId("reply-send")).toHaveAttribute("aria-disabled", "true");

    fireEvent.change(input(), { target: { value: "Also check the logs" } });
    fireEvent.keyDown(input(), { key: "Enter" });

    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "worker", 1, "Also check the logs"));
    await waitFor(() => expect(input().value).toBe(""));
    expect(screen.queryByTestId("reply-status")).toBeNull();
    expect(screen.queryByText(/^Sent/)).toBeNull();
  });

  it("keeps Shift+Enter for a line break, and Ctrl/⌘+Enter sends as well", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    fireEvent.change(input(), { target: { value: "first line" } });
    fireEvent.keyDown(input(), { key: "Enter", shiftKey: true });
    expect(replyToNode).not.toHaveBeenCalled();
    fireEvent.keyDown(input(), { key: "Enter", metaKey: true });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledTimes(1));
    fireEvent.change(input(), { target: { value: "second" } });
    fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(replyToNode).toHaveBeenCalledTimes(2));
  });

  it("asks for an answer while the agent waits on a question or at the end of its turn", () => {
    for (const cause of ["declared", "turn_ended"]) {
      const { unmount } = render(<NodeDetailPanel node={waiting(cause)} runId="r1" />);
      expect(screen.getByTestId("reply-box")).toHaveAttribute("data-awaiting");
      expect(input()).toHaveAttribute("placeholder", "Answer the agent…");
      expect(input()).toHaveAttribute("rows", "3");
      unmount();
    }
    // A completion to approve is no question: the box stays a message.
    render(<NodeDetailPanel node={waiting("completion_not_released")} runId="r1" />);
    expect(input()).toHaveAttribute("placeholder", "Message the agent…");
  });

  it("sends a spectator's Réponse silently too", async () => {
    replyToNode.mockResolvedValue({ ok: true, iter: 1, resumed: true, pilot_elsewhere: true });
    render(<NodeDetailPanel node={waiting("declared")} runId="r1" />);
    fireEvent.change(input(), { target: { value: "30 days" } });
    fireEvent.click(screen.getByTestId("reply-send"));
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "worker", 1, "30 days"));
    await waitFor(() => expect(input().value).toBe(""));
    expect(screen.queryByTestId("reply-status")).toBeNull();
  });

  it("is not shown under the Terminal tab, and comes back with the Conversation", () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    fireEvent.click(screen.getByTestId("session-tab-terminal"));
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
    expect(screen.queryByTestId("reply-box")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("session-tab-conversation"));
    expect(screen.getByTestId("reply-box")).toBeInTheDocument();
  });

  it("reads a refusal in the daemon's words and keeps the text", async () => {
    replyToNode.mockRejectedValue(
      new ApiError("409", {
        status: 409,
        body: {
          error: "node_session_not_live",
          recoverable: true,
          message: "node worker iter 1 has no live session; nothing sent",
        },
      }),
    );
    render(<NodeDetailPanel node={node()} runId="r1" />);
    fireEvent.change(input(), { target: { value: "hello" } });
    fireEvent.click(screen.getByTestId("reply-send"));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Not sent: node worker iter 1 has no live session; nothing sent. Your text is kept.");
    expect(input().value).toBe("hello");
  });

  it("is absent from an ended session, an archived run and a script node", () => {
    const ended = node({ status: "completed", completed_at: "2026-01-01T01:00:00Z" });
    const cases = [
      <NodeDetailPanel key="ended" node={ended} runId="r1" />,
      <NodeDetailPanel key="archived" node={node()} runId="r1" isArchived />,
      <NodeDetailPanel key="script" node={node({ harness: undefined })} runId="r1" isScript />,
    ];
    for (const panel of cases) {
      const { unmount } = render(panel);
      expect(screen.queryByTestId("reply-box")).toBeNull();
      unmount();
    }
  });

  it("is absent from an older iteration of a node that runs again", async () => {
    const again = node({
      iter: 2,
      iterations: [
        { iter: 1, status: "completed", started_at: "2026-01-01T00:00:00Z", completed_at: "2026-01-01T00:10:00Z" },
        { iter: 2, status: "running", started_at: "2026-01-01T00:20:00Z", completed_at: null },
      ] as NodeState["iterations"],
    });
    render(<NodeDetailPanel node={again} runId="r1" />);
    expect(screen.getByTestId("reply-box")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /^Iteration 2 of/ }));
    fireEvent.click(await screen.findByTestId("iter-option-1"));
    await act(async () => {});
    expect(screen.queryByTestId("reply-box")).toBeNull();
  });
});

const proposing = (options: string[], multi?: boolean, since = "2026-01-01T00:00:00Z") =>
  node({
    status: "awaiting_user",
    awaiting: { cause: "declared", message: "Which one?", since, options, multi },
  });

describe("the answers a wait proposes (CORE-367)", () => {
  it("sends one option as the Réponse in a click, and leaves the box to type anything else", async () => {
    render(<NodeDetailPanel node={proposing(["Validate", "Iterate", "Discuss first"])} runId="r1" />);
    const chips = screen.getAllByRole("button", { name: /^(Validate|Iterate|Discuss first)$/ });
    expect(chips.map((c) => c.textContent)).toEqual(["Validate", "Iterate", "Discuss first"]);
    expect(screen.queryByTestId("reply-options-send")).toBeNull();
    fireEvent.change(input(), { target: { value: "my draft" } });

    fireEvent.click(screen.getByTestId("reply-option-1"));

    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "worker", 1, "Iterate"));
    expect(screen.queryByTestId("reply-status")).toBeNull();
    expect(input().value).toBe("my draft");
  });

  it("with --multi, checks the options then sends them joined", async () => {
    render(<NodeDetailPanel node={proposing(["CORE-363", "CORE-365", "CORE-366"], true)} runId="r1" />);
    const sendPicked = () => screen.getByTestId("reply-options-send");
    expect(sendPicked()).toHaveTextContent("Send selection");
    expect(sendPicked()).toHaveAttribute("aria-disabled", "true");

    fireEvent.click(screen.getByTestId("reply-option-2"));
    fireEvent.click(screen.getByTestId("reply-option-0"));
    fireEvent.click(screen.getByTestId("reply-option-1"));
    fireEvent.click(screen.getByTestId("reply-option-1"));
    expect(replyToNode).not.toHaveBeenCalled();
    expect(screen.getByTestId("reply-option-0")).toHaveAttribute("aria-checked", "true");
    expect(screen.getByTestId("reply-option-1")).toHaveAttribute("aria-checked", "false");
    expect(sendPicked()).toHaveTextContent("Send 2 selected");
    expect(sendPicked()).not.toHaveAttribute("aria-disabled", "true");

    fireEvent.click(sendPicked());
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "worker", 1, "CORE-363, CORE-366"));
    await waitFor(() => expect(screen.getByTestId("reply-option-0")).toHaveAttribute("aria-checked", "false"));
  });

  it("starts a new wait with nothing checked, even with the same labels", () => {
    const { rerender } = render(<NodeDetailPanel node={proposing(["A", "B"], true)} runId="r1" />);
    fireEvent.click(screen.getByTestId("reply-option-0"));
    expect(screen.getByTestId("reply-option-0")).toHaveAttribute("aria-checked", "true");
    rerender(<NodeDetailPanel node={proposing(["A", "B"], true, "2026-01-01T00:05:00Z")} runId="r1" />);
    expect(screen.getByTestId("reply-option-0")).toHaveAttribute("aria-checked", "false");
    expect(screen.getByTestId("reply-options-send")).toHaveTextContent("Send selection");
  });

  it("shows no option once the wait is lifted, nor on a wait that proposes none", () => {
    const { rerender } = render(<NodeDetailPanel node={proposing(["Yes", "No"])} runId="r1" />);
    expect(screen.getByTestId("reply-options")).toBeInTheDocument();
    rerender(<NodeDetailPanel node={node()} runId="r1" />);
    expect(screen.queryByTestId("reply-options")).toBeNull();
    rerender(<NodeDetailPanel node={waiting("declared")} runId="r1" />);
    expect(screen.queryByTestId("reply-options")).toBeNull();
  });
});
