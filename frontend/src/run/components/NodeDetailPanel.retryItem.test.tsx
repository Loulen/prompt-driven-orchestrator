/**
 * CORE-644: on a node that runs once per item of a list, the panel's Retry
 * replays the item on screen, says what happens to that one, and stays on it.
 */
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi, afterEach } from "vitest";
import { pinTerminalPanel } from "../../test/appearance";
import { resetAppearance } from "../../hooks/useAppearance";
import type { NodeState } from "../../shared/generated/NodeState";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(),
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
vi.mock("../api/commands", () => ({ killNode: vi.fn(), recoverNode: vi.fn(), restartNode: vi.fn() }));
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

const { default: NodeDetailPanel } = await import("./NodeDetailPanel");
const { killNode, recoverNode, restartNode } = await import("../api/commands");
const { stopNode, retryNode, retryNodePreview } = await import("../api/nodes");
const { useGestureRightsStore } = await import("../store/gestureRightsStore");
const { NOTHING_REFUSED } = await import("../model/runGestures");

function node(overrides: Partial<NodeState> = {}): NodeState {
  return {
    frontmatter_retries: 0,
    node_id: "implement",
    status: "running",
    iter: 1,
    started_at: "2026-01-01T00:00:00Z",
    completed_at: null,
    failure_reason: null,
    iterations: [],
    ...overrides,
  };
}

const dialog = (name: string) => screen.getByRole("dialog", { name });
const noDialog = () => expect(screen.queryByRole("dialog")).toBeNull();
const click = (el: Element) => act(async () => void fireEvent.click(el));
const preview = (affected: number) =>
  vi.mocked(retryNodePreview).mockReset().mockResolvedValue({ downstream: [], affected_count: affected, with_artifacts: [], sessions_ended: [] });
const lines = (d: HTMLElement) => within(d).getAllByTestId("gesture-confirm-line").map((l) => l.textContent);

beforeEach(() => {
  vi.mocked(stopNode).mockReset().mockResolvedValue(undefined as never);
  vi.mocked(killNode).mockReset().mockResolvedValue(undefined as never);
  vi.mocked(restartNode).mockReset().mockResolvedValue(undefined as never);
  vi.mocked(recoverNode).mockReset().mockResolvedValue({ ok: true, mechanism: "reattach" });
  vi.mocked(retryNode).mockReset().mockResolvedValue({ ok: true, iter: 2, invalidated: [] });
  preview(0);
  useGestureRightsStore.setState({ rights: NOTHING_REFUSED, viewed: null, listed: new Set() });
});

// CORE-363: these tests are about the terminal: the panel opens on it.
beforeEach(pinTerminalPanel);
afterEach(() => {
  localStorage.clear();
  resetAppearance();
});


type Lap = NodeState["iterations"][number]["status"];

/** `implement`, one lap per status, the node reading `status`. */
const items = (status: Lap, ...laps: Lap[]) =>
  node({
    status,
    iter: laps.length,
    iterations: laps.map((lap, i) => ({ iter: i + 1, status: lap, started_at: "2026-01-01T00:00:00Z", completed_at: null })),
  });

/** The panel of `n`, item `iter` picked. */
async function show(n: NodeState, iter: number, perItem = true) {
  render(<NodeDetailPanel node={n} runId="r1" nodeName="implement" perItem={perItem} />);
  await userEvent.click(screen.getByRole("button", { name: /^Iteration / }));
  await userEvent.click(await screen.findByTestId(`iter-option-${iter}`));
  shown(iter);
}
const shown = (iter: number) => expect(screen.getByRole("button", { name: /^Iteration / })).toHaveAccessibleName(new RegExp(`^Iteration ${iter} of`));

describe("the Retry of an item (CORE-644)", () => {
  it("names the item on screen, in its preview too, and stays on it", async () => {
    await show(items("completed", "completed", "completed"), 1);
    await click(screen.getByTestId("play-retry-btn"));
    expect(retryNodePreview).toHaveBeenCalledExactlyOnceWith("r1", "implement", 1);
    expect(retryNode).toHaveBeenCalledExactlyOnceWith("r1", "implement", 1);
    shown(1);
  });

  it("speaks of no live session on a finished item, another one being at work", async () => {
    await show(items("running", "completed", "running"), 1);
    await click(screen.getByTestId("retry-btn"));
    noDialog();
    expect(retryNode).toHaveBeenCalledExactlyOnceWith("r1", "implement", 1);
  });

  it("asks on the item at work, and retries the one it asked about", async () => {
    preview(1);
    await show(items("running", "running", "running"), 1);
    await click(screen.getByTestId("retry-btn"));
    const d = dialog("Retry node implement?");
    expect(lines(d)).toEqual(["Ends its live session", "Resets 1 downstream node"]);
    await click(within(d).getByRole("button", { name: "Retry" }));
    expect(retryNode).toHaveBeenCalledExactlyOnceWith("r1", "implement", 1);
  });

  it("the Reopen of the interrupted banner is that of the dead item when another one is on screen", async () => {
    await show(items("interrupted", "interrupted", "completed"), 2);
    await click(screen.getByTestId("interrupted-reopen-btn"));
    expect(recoverNode).toHaveBeenCalledExactlyOnceWith("r1", "implement", 1);
    expect(retryNode).not.toHaveBeenCalled();
    shown(1);
  });

  it("names no lap outside a collection, and shows the one it starts", async () => {
    await show(items("completed", "completed", "completed"), 1, false);
    await click(screen.getByTestId("play-retry-btn"));
    expect(retryNodePreview).toHaveBeenCalledExactlyOnceWith("r1", "implement", undefined);
    expect(retryNode).toHaveBeenCalledExactlyOnceWith("r1", "implement", undefined);
    shown(2);
  });
});
