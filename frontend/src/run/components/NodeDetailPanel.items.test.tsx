/**
 * CORE-676: the items of a collection work side by side in one node. Its panel
 * opens on the first that asked a question; another item, put on screen, shows
 * and answers its own; the one on screen is never swapped while it is at work.
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";
import type { NodeStatus } from "../../shared/generated/NodeStatus";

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

const T0 = "2026-12-31T10:00:00Z";
const wait = (message: string) => ({ cause: "declared", message, since: T0 });

/** A node of three items, each at `laps[i]`: its question, else its status. */
function items(iter: number, laps: ({ asks: string } | NodeStatus)[]): NodeState {
  const iterations = laps.map((lap, index) => ({
    iter: index + 1,
    started_at: T0,
    completed_at: lap === "completed" ? T0 : null,
    ...(typeof lap === "string" ? { status: lap } : { status: "awaiting_user" as const, awaiting: wait(lap.asks) }),
  }));
  const waiting = iterations.filter((lap) => lap.status === "awaiting_user").length;
  const spoken = iterations[iter - 1];
  const others = waiting > 1 ? { others_waiting: waiting - 1 } : {};
  return {
    frontmatter_retries: 0,
    node_id: "paint",
    harness: "claude",
    status: spoken.status,
    iter,
    started_at: T0,
    completed_at: null,
    failure_reason: null,
    iterations,
    ...("awaiting" in spoken ? { awaiting: { ...spoken.awaiting, item: iter, ...others } } : {}),
  };
}

beforeEach(() => {
  localStorage.clear();
  pinConversationPanel();
  resetUnreadable();
  replyToNode.mockReset().mockResolvedValue({ ok: true, iter: 1, resumed: true, pilot_elsewhere: false });
});
afterEach(() => {
  localStorage.clear();
  resetAppearance();
});

const title = () => screen.getByTestId("awaiting-banner-title").textContent;
const panel = (node: NodeState) => <NodeDetailPanel node={node} runId="r1" runStatus="awaiting_user" perItem />;

async function reply(text: string) {
  const input = screen.getByTestId("reply-input");
  fireEvent.change(input, { target: { value: text } });
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(replyToNode).toHaveBeenCalled());
}

describe("the panel of a node whose items ask (CORE-676)", () => {
  it("opens on the item that asks, and answers it", async () => {
    render(panel(items(1, [{ asks: "Which colour?" }, "running", "running"])));
    expect(title()).toBe("Item 1 asks");
    expect(screen.queryByTestId("awaiting-banner-show-item")).toBeNull();
    expect(screen.getByTestId("reply-box")).toHaveAttribute("data-awaiting");
    await reply("red");
    expect(replyToNode).toHaveBeenCalledWith("r1", "paint", 1, "red");
  });

  it("keeps the item on screen while it is at work, and leads to the one that asks", async () => {
    const { rerender } = render(panel(items(3, ["running", "running", "running"])));
    expect(screen.queryByTestId("awaiting-banner")).toBeNull();

    rerender(panel(items(1, [{ asks: "Which colour?" }, "running", "running"])));
    expect(title()).toBe("Item 1 asks");
    // Item 3 is still the one on screen, and waits for nobody.
    expect(screen.getByTestId("reply-box")).not.toHaveAttribute("data-awaiting");
    await reply("go on");
    expect(replyToNode).toHaveBeenLastCalledWith("r1", "paint", 3, "go on");

    fireEvent.click(screen.getByTestId("awaiting-banner-show-item"));
    expect(screen.queryByTestId("awaiting-banner-show-item")).toBeNull();
    expect(screen.getByTestId("reply-box")).toHaveAttribute("data-awaiting");
  });

  it("moves to the item that asks once the one on screen ended", () => {
    const { rerender } = render(panel(items(1, [{ asks: "Which colour?" }, { asks: "Which size?" }, "running"])));
    expect(screen.getByTestId("awaiting-banner-others")).toHaveTextContent("1 more item waits");

    // Answered, item 1 works on: its terminal stays on screen.
    rerender(panel(items(2, ["running", { asks: "Which size?" }, "running"])));
    expect(screen.getByTestId("awaiting-banner-show-item")).toHaveTextContent("Show item 2");

    rerender(panel(items(2, ["completed", { asks: "Which size?" }, "running"])));
    expect(screen.queryByTestId("awaiting-banner-show-item")).toBeNull();
    expect(screen.getByTestId("awaiting-banner-message")).toHaveTextContent("Which size?");
    expect(screen.getByTestId("reply-box")).toHaveAttribute("data-awaiting");
  });

  it("shows the question of the item put on screen, not the first one", async () => {
    const { rerender } = render(panel(items(2, ["running", { asks: "Which size?" }, "running"])));
    // Item 1 asked before it, as the daemon tells it; item 2 is still at work.
    rerender(panel(items(1, [{ asks: "Which colour?" }, { asks: "Which size?" }, "running"])));
    expect(title()).toBe("Item 2 asks");
    expect(screen.getByTestId("awaiting-banner-message")).toHaveTextContent("Which size?");
    expect(screen.getByTestId("awaiting-banner-others")).toHaveTextContent("1 more item waits");
    await reply("large");
    expect(replyToNode).toHaveBeenCalledWith("r1", "paint", 2, "large");
  });
});
