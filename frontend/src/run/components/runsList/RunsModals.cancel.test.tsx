/** CORE-753: « Cancel run » in the menu of a live Run, and its confirmation. */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { resetToasts, useToasts } from "../../../shared/ui/toast";
import { useRunsPane } from "../../store/runsList/useRunsPane";
import { cancelRun } from "../../api/commands";
import RunRowMenu from "./RunRowMenu";
import RunsModals from "./RunsModals";

vi.mock("../../api/commands", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/commands")>()),
  cancelRun: vi.fn(),
}));

function entry(status: RunStatus): RunListEntry {
  const nodes = [
    { id: "a", name: "Docs", status: "running" },
    { id: "b", name: "Review", status: "running" },
    { id: "c", name: "Ship", status: "completed" },
  ];
  return { run_id: "r1", name: "Run 1", pipeline_name: "p", status, stalled: false, started_at: null, attributes: {}, nodes } as unknown as RunListEntry;
}

function List({ status }: { status: RunStatus }) {
  const runs = [entry(status)];
  const pane = useRunsPane({ runs, selectedRunId: null, onSelectRun: vi.fn(), projects: [] });
  const can = { canPause: false, canResume: false, canRetryAll: false, canCleanup: false, canForget: false };
  return (
    <>
      <RunRowMenu run={runs[0]} pane={pane} isRenaming={false} {...can} refused={{}} />
      <RunsModals pane={pane} runs={runs} />
    </>
  );
}

beforeEach(() => {
  vi.mocked(cancelRun).mockReset().mockResolvedValue(undefined);
  vi.stubGlobal("fetch", vi.fn(async () => new Response("[]", { status: 200, headers: { "Content-Type": "application/json" } })));
});
afterEach(resetToasts);

async function openMenu() {
  fireEvent.click(screen.getByTestId("run-row-menu"));
  await screen.findByTestId("run-row-menu-content");
}

it("asks before it stops the Run, naming its agents at work", async () => {
  render(<List status="running" />);
  await openMenu();
  fireEvent.click(screen.getByTestId("run-menu-cancel"));
  expect(await screen.findByTestId("cancel-run-dialog")).toHaveTextContent("Stops 2 agents at work: Docs and Review.");
  expect(cancelRun).not.toHaveBeenCalled();
  fireEvent.click(screen.getByTestId("cancel-run-confirm"));
  await waitFor(() => expect(cancelRun).toHaveBeenCalledWith("r1"));
  await waitFor(() => expect(screen.queryByTestId("cancel-run-dialog")).toBeNull());
  expect(useToasts.getState().toasts.map((t) => t.message)).toEqual(["Run cancelled"]);
});

it("closes a confirmation whose Run finished meanwhile", async () => {
  const { rerender } = render(<List status="running" />);
  await openMenu();
  fireEvent.click(screen.getByTestId("run-menu-cancel"));
  await screen.findByTestId("cancel-run-dialog");
  rerender(<List status="completed" />);
  expect(screen.queryByTestId("cancel-run-dialog")).toBeNull();
});

it.each(["running", "awaiting_user", "paused", "preparing", "waiting_for_runner"] as const)("is offered on a %s Run", async (status) => {
  render(<List status={status} />);
  await openMenu();
  expect(screen.getByTestId("run-menu-cancel")).toBeInTheDocument();
});

it.each(["completed", "failed", "halted", "skipped", "archived"] as const)("is not on a %s Run", async (status) => {
  render(<List status={status} />);
  await openMenu();
  expect(screen.queryByTestId("run-menu-cancel")).toBeNull();
});
