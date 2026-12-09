/**
 * ADR-0133: a node of a Run set aside, in its panel. It opens on the
 * Conversation without touching the Actor's choice, says it is set aside (its
 * header, its banner with Resume), keeps its Réponse under both modes, shows
 * its terminal as its last screen, and says where an answer's Reprise stands.
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";
import type { SetAside } from "../../shared/generated/SetAside";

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
const resumeRun = vi.fn();
vi.mock("../api/commands", () => ({ killNode: vi.fn(), restartNode: vi.fn(), resumeRun: (...args: unknown[]) => resumeRun(...args) }));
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
  default: ({ held }: { held?: { as: string; footer?: React.ReactNode } | null }) => (
    <div data-testid="tmux-terminal" data-held={held?.as}>
      {held?.footer}
    </div>
  ),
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
  fetchToolCallDetail: vi.fn(),
}));

const saveAppearance = vi.fn(async (document: unknown) => ({ appearance: document }));
vi.mock("../../settings/api/appearance", () => ({
  fetchAppearance: vi.fn().mockResolvedValue({ appearance: null }),
  saveAppearance: (document: unknown) => saveAppearance(document),
}));
const replyToNode = vi.fn();
vi.mock("../../session/api/sessions", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  replyToNode: (...args: unknown[]) => replyToNode(...args),
}));

const { default: NodeDetailPanel } = await import("./NodeDetailPanel");
const { resetAppearance } = await import("../../hooks/useAppearance");
const { pinTerminalPanel } = await import("../../test/appearance");
const { resetUnreadable } = await import("../store/unreadableTranscripts");

function node(overrides: Partial<NodeState> = {}): NodeState {
  return {
    frontmatter_retries: 0,
    node_id: "grill",
    harness: "claude",
    status: "awaiting_user",
    iter: 1,
    started_at: "2026-12-08T16:00:00Z",
    completed_at: null,
    failure_reason: null,
    iterations: [],
    awaiting: { cause: "declared", message: "Q7: drained until Enable?", since: "2026-12-08T16:14:00Z" },
    set_aside: true,
    ...overrides,
  } as NodeState;
}

const SINCE = "2026-12-08T16:42:00Z";
const aside = (over: Partial<SetAside> = {}): SetAside => ({ since: SINCE, runner_name: "aws-1", phase: "set_aside", ...over });

beforeEach(() => {
  localStorage.clear();
  // The Actor chose the Terminal: a node set aside opens on its Conversation all the same.
  pinTerminalPanel();
  resetUnreadable();
  saveAppearance.mockClear();
  resumeRun.mockReset().mockResolvedValue(undefined);
  replyToNode.mockReset();
});
afterEach(() => {
  localStorage.clear();
  resetAppearance();
});

const tab = (mode: "conversation" | "terminal") => screen.getByTestId(`session-tab-${mode}`);

describe("a node of a Run set aside, in its panel (ADR-0133)", () => {
  it("opens on its Conversation, and a pick of the tabs leaves the Actor's choice alone", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside()} />);
    expect(tab("conversation")).toHaveAttribute("aria-selected", "true");
    expect(await screen.findByTestId("conversation-view")).toBeInTheDocument();
    fireEvent.click(tab("terminal"));
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
    fireEvent.click(tab("conversation"));
    expect(screen.getByTestId("conversation-view")).toBeInTheDocument();
    expect(saveAppearance).not.toHaveBeenCalled();
  });

  it("keeps the Actor's choice for a node that is not set aside", () => {
    render(<NodeDetailPanel node={node({ set_aside: false })} runId="r1" setAside={aside()} />);
    expect(tab("terminal")).toHaveAttribute("aria-selected", "true");
  });

  it("says it is set aside in its header and its banner, under the Question, with Resume", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside()} />);
    expect(screen.getByTestId("node-set-aside-chip")).toHaveTextContent("set aside");
    expect(screen.getByTestId("awaiting-banner")).toBeInTheDocument();
    const banner = screen.getByTestId("set-aside-banner");
    expect(banner).toHaveAttribute("data-phase", "set_aside");
    expect(screen.getByTestId("set-aside-banner-title")).toHaveTextContent("Set aside");
    expect(screen.getByTestId("set-aside-banner-message")).toHaveTextContent("gave its place on aws-1 back");
    fireEvent.click(screen.getByTestId("set-aside-resume"));
    await waitFor(() => expect(resumeRun).toHaveBeenCalledWith("r1"));
  });

  it("while it resumes, says where in place of the Question, its header without the mark", () => {
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside({ phase: "resuming", resuming_on: "aws-1" })} />);
    expect(screen.queryByTestId("awaiting-banner")).toBeNull();
    expect(screen.queryByTestId("node-set-aside-chip")).toBeNull();
    expect(screen.getByTestId("set-aside-banner-title")).toHaveTextContent("Resuming on aws-1");
    expect(screen.queryByTestId("set-aside-resume")).toBeNull();
  });

  it("while it waits for a Runner, says its place in line in place of the Question", () => {
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside({ phase: "waiting", queue_rank: 1 })} />);
    expect(screen.queryByTestId("awaiting-banner")).toBeNull();
    expect(screen.getByTestId("set-aside-banner-title")).toHaveTextContent("Waiting for a Runner to resume · 1st in line");
  });

  it("shows its terminal as its last screen, with the Réponse and Resume under it", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside()} />);
    fireEvent.click(tab("terminal"));
    expect(screen.getByTestId("tmux-terminal")).toHaveAttribute("data-held", "set aside");
    expect(screen.getByTestId("set-aside-terminal-foot")).toHaveTextContent(
      "Read-only: the last screen before it was set aside. Answer below, or resume to type here.",
    );
    expect(screen.getByTestId("reply-box")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("set-aside-terminal-resume"));
    await waitFor(() => expect(resumeRun).toHaveBeenCalledWith("r1"));
  });

  it("says, once an answer is sent, where its Reprise stands", async () => {
    replyToNode.mockResolvedValue({
      ok: true,
      iter: 1,
      resumed: false,
      pilot_elsewhere: false,
      set_aside: { iter: 1, phase: "resuming", runner_name: "aws-1" },
    });
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside()} />);
    fireEvent.change(screen.getByTestId("reply-input"), { target: { value: "Drained until Enable." } });
    fireEvent.click(screen.getByTestId("reply-send"));
    expect(await screen.findByTestId("reply-status")).toHaveTextContent("Sent · it resumes on aws-1, the answer follows");
  });

  it("says a kept answer when no Runner has a place, and a refused Reprise as an alert", async () => {
    replyToNode.mockResolvedValueOnce({ ok: true, iter: 1, resumed: false, pilot_elsewhere: false, set_aside: { iter: 1, phase: "waiting" } });
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside()} />);
    fireEvent.change(screen.getByTestId("reply-input"), { target: { value: "blue" } });
    fireEvent.click(screen.getByTestId("reply-send"));
    expect(await screen.findByTestId("reply-status")).toHaveTextContent("Kept · delivered when it resumes");
    replyToNode.mockResolvedValueOnce({
      ok: true,
      iter: 1,
      resumed: false,
      pilot_elsewhere: false,
      set_aside: { iter: 1, phase: "set_aside", refusal: "no Runner carries it" },
    });
    fireEvent.change(screen.getByTestId("reply-input"), { target: { value: "green" } });
    fireEvent.click(screen.getByTestId("reply-send"));
    await waitFor(() => expect(screen.getByTestId("reply-status")).toHaveTextContent("Kept · no Runner carries it"));
    expect(screen.getByTestId("reply-status")).toHaveAttribute("role", "alert");
  });

  it("adds PDO's set-aside line at the end of its Conversation", async () => {
    render(<NodeDetailPanel node={node()} runId="r1" setAside={aside()} />);
    const rows = await screen.findAllByTestId("conversation-runtime");
    expect(rows.at(-1)).toHaveTextContent("its place on aws-1 is free · your answer resumes it");
  });
});
