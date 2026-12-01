/**
 * CORE-354 (review): the session's tools — import, copy, full screen, the OS
 * terminal — sit right of the `Conversation | Terminal` tabs and act on the
 * tab on screen: the terminal's under the Terminal, the thread's under the
 * Conversation.
 */
import { createPortal } from "react-dom";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";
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
  fetchSettings: vi.fn().mockResolvedValue({}),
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
// The terminal hands its tools to the slot it is given, as the real one does.
vi.mock("../../session/components/TmuxTerminal", () => ({
  default: ({ toolsTarget }: { toolsTarget?: HTMLElement | null }) => (
    <div data-testid="tmux-terminal">
      {toolsTarget ? createPortal(<span data-testid="tmux-terminal-tools" />, toolsTarget) : <span data-testid="tmux-terminal-tools-inline" />}
    </div>
  ),
}));
const attachSession = vi.fn().mockResolvedValue(undefined);
vi.mock("../../session/api/sessions", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  attachSession: (...args: unknown[]) => attachSession(...args),
}));
const copyToClipboard = vi.fn().mockResolvedValue(true);
vi.mock("../../shared/lib/clipboard", () => ({
  copyToClipboard: (...args: unknown[]) => copyToClipboard(...args),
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
  { kind: "message", index: 0, speaker: "prompt", text: "Do the thing." },
  { kind: "message", index: 1, speaker: "agent", text: "Which layout, strip or card?" },
];

beforeEach(() => {
  localStorage.clear();
  resetAppearance();
  resetUnreadable();
  saveAppearance.mockReset().mockImplementation(async (document: unknown) => ({ appearance: document }));
  attachSession.mockClear();
  copyToClipboard.mockClear();
  const entries = THREAD;
  fetchTranscriptPage.mockReset().mockImplementation(async () => ({
    available: true,
    harness: "claude",
    entries,
    total: entries.length,
    messages: entries.length,
    tool_calls: 0,
  } satisfies TranscriptPage));
});
afterEach(() => {
  localStorage.clear();
  resetAppearance();
});

const tools = () => within(screen.getByTestId("session-tools"));

describe("the session's tools beside the tabs", () => {
  it("sit in the tabs' row under the Conversation: import, copy, full screen, OS terminal", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByTestId("conversation-message-agent");
    const row = screen.getByTestId("session-head");
    expect(within(row).getByTestId("session-view-switch")).toBeInTheDocument();
    expect(within(row).getByTestId("session-tools")).toBeInTheDocument();
    for (const id of ["term-import", "term-copy", "term-expand", "term-detach"]) {
      expect(tools().getByTestId(id)).toBeInTheDocument();
    }
    // Nothing selected in the thread: nothing to copy.
    expect(tools().getByTestId("term-copy")).toBeDisabled();
  });

  it("imports into the node from the Conversation", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByTestId("conversation-message-agent");
    fireEvent.click(tools().getByTestId("term-import"));
    expect(screen.getByTestId("import-files-modal")).toBeInTheDocument();
  });

  it("copies the text selected in the thread", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    const message = await screen.findByTestId("conversation-message-agent");
    const range = document.createRange();
    range.selectNodeContents(message);
    const selection = window.getSelection()!;
    selection.removeAllRanges();
    selection.addRange(range);
    fireEvent(document, new Event("selectionchange"));
    await waitFor(() => expect(tools().getByTestId("term-copy")).toBeEnabled());
    fireEvent.click(tools().getByTestId("term-copy"));
    await waitFor(() => expect(copyToClipboard).toHaveBeenCalledWith(expect.stringContaining("Which layout, strip or card?")));
    selection.removeAllRanges();
  });

  it("lifts the Conversation, its reply box with it, over the app, and Escape brings it back", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByTestId("conversation-message-agent");
    fireEvent.click(tools().getByTestId("term-expand"));
    const full = screen.getByTestId("conversation-fullsize");
    expect(within(full).getByTestId("conversation-view")).toBeInTheDocument();
    expect(within(full).getByTestId("reply-box")).toBeInTheDocument();
    expect(screen.getByTestId("terminal-overlay-backdrop")).toBeInTheDocument();
    // The reply box keeps its keys while lifted.
    const input = within(full).getByTestId("reply-input");
    fireEvent.change(input, { target: { value: "strip" } });
    expect(input).toHaveValue("strip");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("conversation-fullsize")).toBeNull();
    expect(screen.getByTestId("session-zone")).toBeInTheDocument();
  });

  it("opens the session in the OS terminal from the Conversation", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    await screen.findByTestId("conversation-message-agent");
    fireEvent.click(tools().getByTestId("term-detach"));
    await waitFor(() => expect(attachSession).toHaveBeenCalledWith("pdo-r1-worker-iter-1"));
  });

  it("offers no OS terminal once the session has ended", async () => {
    render(<NodeDetailPanel node={node({ status: "completed", completed_at: "2026-01-01T00:10:00Z" })} runId="r1" />);
    await screen.findByTestId("conversation-message-agent");
    expect(tools().queryByTestId("term-detach")).toBeNull();
  });

  it("hands the terminal's own tools to the same row under the Terminal", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" />);
    fireEvent.click(screen.getByTestId("session-tab-terminal"));
    await waitFor(() => expect(tools().getByTestId("tmux-terminal-tools")).toBeInTheDocument());
    // The Conversation's own tools are gone: one set, the tab's on screen.
    expect(tools().queryByTestId("term-import")).toBeNull();
    expect(screen.queryByTestId("tmux-terminal-tools-inline")).toBeNull();
  });
});
