/**
 * The archive of a selection (CORE-774), « Archive N » and `Delete`, played on
 * the left panel over a fake daemon: what it takes, how it counts, what the
 * screen says at the end.
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  archiveButton, daemon, event, LOSS, openPage as open, release, row, run, sent, startDaemon, tick, ticked,
} from "../test/archivePage";
import { noteArchived } from "../run/store/runsList/archivedSinceLoad";
import { SHOW_AFTER_MS, useOperationsStore } from "../shared/http/operations";

beforeEach(startDaemon);
afterEach(() => vi.unstubAllGlobals());

const button = () => screen.getByTestId("bulk-action-archive");
const bar = () => screen.queryByTestId("bulk-action-bar");
const FAMILY = [run("epic"), run("k1", { parent_run_id: "epic" }), run("k2", { parent_run_id: "epic", status: "failed" })];

describe("« Archive N »", () => {
  it("takes the finished Runs, says what it leaves, and keeps the live ones ticked", async () => {
    daemon.hold = [];
    open([...FAMILY, run("a", { status: "halted" }), run("live", { status: "running" }), run("other")]);
    await tick("epic", "a", "live");
    expect(button()).toHaveAccessibleName("Archive 4 runs");
    expect(button()).toHaveTextContent(/^4$/);
    expect(screen.getByTestId("bulk-note")).toHaveAccessibleName("1 live run");
    await userEvent.hover(button());
    const tip = await screen.findByRole("tooltip");
    expect(tip).toHaveTextContent("Archive 4 runs (Del)");
    expect(tip).toHaveTextContent("Includes 2 child runs. Leaves 1 live run");

    await userEvent.click(button());
    expect(screen.queryByRole("dialog")).toBeNull();
    for (const id of ["epic", "k1", "k2", "a"]) expect(row(id)).toHaveAttribute("data-archiving");
    for (const id of ["live", "other"]) expect(row(id)).not.toHaveAttribute("data-archiving");
    expect(ticked()).toEqual(["live"]);
    expect(screen.getByTestId("bulk-count")).toHaveTextContent("1 selected");
    expect(button()).toHaveTextContent("0/4");
    expect(button()).toHaveAttribute("aria-busy", "true");
    // Inert meanwhile; the other actions are not.
    await userEvent.click(button());
    expect(screen.getByTestId("bulk-action-pause")).toBeEnabled();

    await release();
    expect(button()).toHaveTextContent("3/4");
    expect(sent()).toEqual([["epic", false], ["a", false]]);
    await release();
    expect(screen.getByTestId("toast-success")).toHaveTextContent("4 runs archived");
    await event();
    expect(row("epic")).toBeNull();
    expect(ticked()).toEqual(["live"]);
    expect(button()).toHaveAttribute("aria-disabled", "true");
    expect(screen.getAllByTestId("toast-success")).toHaveLength(1);
  });

  it("stays alone in the bar until the end once nothing is ticked, then leaves the focus to the list", async () => {
    daemon.hold = [];
    open([run("a"), run("b"), run("c")]);
    await tick("a", "b");
    await userEvent.click(button());
    expect(bar()).toHaveTextContent(/^0\/2$/);
    expect(within(bar()!).getAllByRole("button")).toEqual([button()]);
    expect(button()).toHaveFocus();
    await release();
    await release();
    expect(bar()).toBeNull();
    expect(document.querySelector(".lp-scroll")).toHaveFocus();
  });

  it.each<[string, () => Promise<void> | void, string]>([
    ["live ones", () => tick("live"), "Nothing to archive: 1 live run"],
    ["a live child", () => tick("held"), "Nothing to archive: 1 run with a live child run"],
  ])("is greyed with the reason when there is nothing to take: %s", async (_, choose, reason) => {
    open([run("live", { status: "running" }), run("held"), run("kid", { parent_run_id: "held", status: "paused" })]);
    await choose();
    expect(button()).toHaveAttribute("aria-disabled", "true");
    act(() => button().focus());
    expect(await screen.findByRole("tooltip")).toHaveTextContent(reason);
    fireEvent.click(button());
    await userEvent.keyboard("{Delete}");
    expect(sent()).toEqual([]);
  });

  it("is one operation of the status bar", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    daemon.hold = [];
    open(FAMILY);
    for (const id of ["epic", "k1"]) fireEvent.click(within(row(id)).getByTestId("run-select-control"));
    fireEvent.click(button());
    act(() => void vi.advanceTimersByTime(SHOW_AFTER_MS));
    expect(useOperationsStore.getState().operations).toEqual([expect.objectContaining({ label: "Archiving 3 runs", visible: true })]);
    vi.useRealTimers();
    await release();
    expect(useOperationsStore.getState().operations).toEqual([]);
  });

  it("fixes what it takes at the click, whatever is ticked meanwhile", async () => {
    daemon.hold = [];
    open([run("a"), run("b"), run("c")]);
    await tick("a", "b");
    await userEvent.click(button());
    // A waiting row cannot be ticked; the others can, and Delete waits its turn.
    await tick("b", "c");
    fireEvent.keyDown(row("c"), { key: "a", ctrlKey: true });
    expect(ticked()).toEqual(["c"]);
    fireEvent.keyDown(row("c"), { key: "Delete" });
    await release();
    await userEvent.click(screen.getByTestId("bulk-clear"));
    await release();
    await event();
    expect(sent()).toEqual([["a", false], ["b", false]]);
    expect(row("c")).toBeInTheDocument();
  });

  it("does not send a Run archived elsewhere before its turn", async () => {
    daemon.hold = [];
    open([run("a"), run("b")]);
    await tick("a", "b");
    await userEvent.click(button());
    noteArchived("b");
    await release();
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("2 runs archived");
    expect(sent()).toEqual([["a", false]]);
  });
});

describe("`Delete` on ticked Runs", () => {
  it("archives a parent and its children ticked together in one request, without a failure", async () => {
    open([...FAMILY, run("next")]);
    await tick("epic", "k1", "k2");
    expect(button()).toHaveAccessibleName("Archive 3 runs");
    await userEvent.keyboard("{Delete}");
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("3 runs archived");
    expect(screen.queryByTestId("toast-error")).toBeNull();
    expect(sent()).toEqual([["epic", false]]);
    await event();
    expect(row("next")).toHaveFocus();
  });

  it("held down, does not archive again what comes back ticked", async () => {
    daemon.answer = () => ({ status: 409, body: { error: "worktree is locked" } });
    open([run("a")]);
    await tick("a");
    fireEvent.keyDown(row("a"), { key: "Delete" });
    await screen.findByTestId("toast-error");
    fireEvent.keyDown(row("a"), { key: "Delete", repeat: true });
    expect(sent()).toHaveLength(1);
  });
});

describe("a batch that does not archive everything", () => {
  it("goes on after a failure, says it once with the reason, and gives the failed Run back ticked", async () => {
    daemon.answer = (c) => (c.runId === "b" ? { status: 409, body: { error: "worktree is locked" } } : undefined);
    open([run("a"), run("b"), run("c")]);
    await tick("a", "b", "c");
    await userEvent.click(button());
    expect(await screen.findByTestId("toast-error")).toHaveTextContent("2 runs archived, 1 failed: worktree is locked");
    expect(screen.queryByTestId("toast-success")).toBeNull();
    await event();
    expect(sent().map(([id]) => id)).toEqual(["a", "b", "c"]);
    expect(ticked()).toEqual(["b"]);
    expect(row("b")).not.toHaveAttribute("data-archiving");
    expect(button()).toHaveAccessibleName("Archive 1 run");
  });

  it("opens one dialog at the end, on the refused Runs only, and forces them only", async () => {
    daemon.answer = (c) => (["b", "c"].includes(c.runId) && !c.body.force ? LOSS(c.runId) : undefined);
    open([run("a"), run("b"), run("c"), run("d")]);
    await tick("a", "b", "c", "d");
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog", { name: "Archive 2 runs and lose their work?" });
    expect(screen.getByTestId("toast-success")).toHaveTextContent("2 runs archived");
    expect(within(dialog).getAllByTestId("unretained-run").map((r) => r.dataset.runId)).toEqual(["b", "c"]);
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await event();
    await userEvent.keyboard("{Enter}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(ticked()).toEqual(["b", "c"]);

    await userEvent.click(button());
    await userEvent.click(await screen.findByRole("button", { name: "Archive anyway (2)" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    // The previous message is still on screen: they add up.
    await waitFor(() => expect(screen.getByTestId("toast-success")).toHaveTextContent("4 runs archived"));
    expect(sent().filter(([, force]) => force)).toEqual([["b", true], ["c", true]]);
    await event();
    expect(bar()).toBeNull();
  });

  it("waits in one message while the person types, « Review » opens it on the refused Run only", async () => {
    daemon.hold = [];
    daemon.answer = (c) => (c.runId === "b" ? LOSS("b") : undefined);
    open([run("a"), run("b")]);
    await tick("a", "b");
    await userEvent.click(button());
    await userEvent.type(screen.getByLabelText("Terminal"), "Please al");
    await release();
    await release();
    const message = await screen.findByTestId("toast-warning");
    expect(message).toHaveTextContent("1 run archived, 1 would lose work");
    expect(screen.queryByTestId("toast-success")).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
    await userEvent.keyboard("so check");
    expect(screen.getByLabelText("Terminal")).toHaveValue("Please also check");
    await userEvent.click(within(message).getByRole("button", { name: "Review" }));
    expect((await screen.findAllByTestId("unretained-run")).map((r) => r.dataset.runId)).toEqual(["b"]);
  });

  it("gives back ticked a ticked Run archived from its own row and refused", async () => {
    daemon.answer = (c) => LOSS(c.runId);
    open([run("a"), run("b")]);
    await tick("a");
    await userEvent.click(archiveButton("a"));
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(ticked()).toEqual(["a"]);
  });
});
