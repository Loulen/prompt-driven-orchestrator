/**
 * CORE-462: the gestures of the Mode Chat's thread: the « is working… » line
 * and Interrupt, the options of a wait, Approve, the live artifact preview and
 * its Expand. Fixtures of a transcript and of a RunState; the gestures are the
 * existing ones, mocked at their API.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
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
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchPrompt: async () => "",
  fetchNodeIO: async () => ({ inputs: [], outputs: [], live }),
}));
vi.mock("../../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchArtifact: async () => artifactText,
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
  entries = [
    { kind: "message", index: 0, speaker: "prompt", text: "Go", at: new Date(Date.now() - 65_000).toISOString() },
    { kind: "tool", index: 1, name: "Bash", summary: "ls -la", status: "pending" },
  ];
  live = [];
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
  it("a click on an option is the Réponse", async () => {
    renderPage(
      node({
        status: "awaiting_user",
        awaiting: { cause: "declared", since: "2026-01-01T00:00:00Z", message: "Which?", options: ["Staging", "Prod"] },
      } as Partial<NodeState>),
    );
    fireEvent.click(await screen.findByTestId("reply-option-1"));
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "b", 1, "Prod"));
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

describe("the live artifact", () => {
  it("previews in the thread, then Expand opens the enlarged panel", async () => {
    live = [artifact()];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-preview");
    expect(within(preview).getByTestId("chat-live-mark")).toHaveTextContent("live");
    await waitFor(() => expect(within(preview).getByTestId("chat-live-body")).toHaveTextContent("Report body"));
    fireEvent.click(within(preview).getByTestId("chat-live-expand"));
    expect(await screen.findByTestId("artifact-modal")).toBeInTheDocument();
  });

  it("renders a live artifact of a component by the catalogue, with no « injected » label", async () => {
    artifactText = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    live = [artifact({ name: "results" })];
    renderPage(node());
    const preview = await screen.findByTestId("chat-live-preview");
    expect(await within(preview).findByTestId("injected-table")).toBeInTheDocument();
    expect(within(preview).getByTestId("chat-live-component")).toBeInTheDocument();
    expect(preview.querySelector("header")).not.toHaveTextContent(/injected|graph/i);
  });

  it("shows nothing for an artifact not produced yet", async () => {
    live = [artifact({ files: [{ path: "p", exists: false, size: null, frontmatter: null }] })];
    renderPage(node());
    await screen.findByTestId("chat-working");
    expect(screen.queryByTestId("chat-live-preview")).toBeNull();
  });
});
