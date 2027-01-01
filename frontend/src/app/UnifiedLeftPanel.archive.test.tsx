/**
 * The archive from a Run's row (CORE-773), played on the left panel over a fake
 * daemon: the gesture, the requests sent, what the screen says at the end.
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  archiveButton, closeSurfaces, daemon, event, LOSS, openMenu, openPage as open, Page, row, run, sent, startDaemon,
} from "../test/archivePage";
import { usePalette } from "./palette/paletteStore";

beforeEach(startDaemon);
afterEach(() => vi.unstubAllGlobals());

describe("the archive of a finished Run, from its row", () => {
  it.each(["completed", "failed", "halted", "skipped"] as const)("a %s Run offers Archive, Retry all in its menu", async (status) => {
    open([run("a", { status })]);
    expect(archiveButton("a")).toHaveAccessibleName("Archive");
    expect(screen.queryByTestId("retry-all-button")).toBeNull();
    const menu = await openMenu("a");
    expect(within(menu).getByTestId("run-menu-retry-all")).toBeInTheDocument();
    const entry = within(menu).getByTestId("run-menu-cleanup");
    expect(entry).toHaveTextContent(/^\s*Archive$/);
    expect(entry).not.toHaveAttribute("data-variant", "destructive");
  });

  it("waits at the click with its finished children, sends one request, says the end once", async () => {
    daemon.hold = [];
    open([run("epic"), run("k1", { parent_run_id: "epic" }), run("k2", { parent_run_id: "epic", status: "failed" }), run("other")]);
    await userEvent.click(archiveButton("epic"));
    for (const id of ["epic", "k1", "k2"]) {
      expect(row(id)).toHaveAttribute("data-archiving");
      expect(within(row(id)).getByTestId("run-archiving")).toHaveTextContent("archiving");
    }
    expect(row("other")).not.toHaveAttribute("data-archiving");
    // The button waits too, and a second click sends nothing.
    expect(archiveButton("epic")).toHaveAccessibleName("Archiving…");
    expect(archiveButton("epic")).toHaveAttribute("aria-busy", "true");
    await userEvent.click(archiveButton("epic"));
    await userEvent.click(archiveButton("k1"));
    expect(sent()).toEqual([["epic", false]]);
    expect(screen.queryByTestId("toast-success")).toBeNull();

    await act(async () => daemon.hold!.forEach((go) => go()));
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("3 runs archived");
    await event();
    expect(row("epic")).toBeNull();
    expect(screen.getAllByTestId("toast-success")).toHaveLength(1);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("leaves the shortcuts to the person while the row waits, the focus still on its button", async () => {
    daemon.hold = [];
    open([run("a")]);
    await userEvent.click(archiveButton("a"));
    expect(archiveButton("a")).toHaveFocus();
    expect(archiveButton("a")).toHaveAttribute("aria-busy", "true");
    await userEvent.keyboard("{Control>}k{/Control}");
    expect(usePalette.getState().open).toBe(true);
    act(() => usePalette.setState({ open: false }));
    await act(async () => daemon.hold!.forEach((go) => go()));
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("1 run archived");
  });

  it("does the same from the menu, without a dialog", async () => {
    open([run("a")]);
    await openMenu("a");
    await userEvent.click(screen.getByTestId("run-menu-cleanup"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("1 run archived");
    expect(sent()).toEqual([["a", false]]);
  });

  it("says a slow success once too, never « Run archived (10 s) »", async () => {
    daemon.hold = [];
    const clock = vi.spyOn(Date, "now");
    const start = Date.now();
    open([run("a")]);
    await userEvent.click(archiveButton("a"));
    clock.mockReturnValue(start + 10_000);
    await act(async () => daemon.hold!.forEach((go) => go()));
    clock.mockRestore();
    expect((await screen.findAllByTestId("toast-success")).map((t) => t.querySelector(".d-toast__text")?.textContent)).toEqual([
      "1 run archived",
    ]);
  });

  it("adds up the messages while the previous one is on screen, starts again after a dismissal", async () => {
    open([run("a"), run("b"), run("c")]);
    await userEvent.click(archiveButton("a"));
    expect(await screen.findByText("1 run archived")).toBeInTheDocument();
    await userEvent.click(archiveButton("b"));
    expect(await screen.findByText("2 runs archived")).toBeInTheDocument();
    expect(screen.getAllByTestId("toast-success")).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await userEvent.click(archiveButton("c"));
    expect(await screen.findByText("1 run archived")).toBeInTheDocument();
  });

  it("gives the row back on another failure, with the daemon's reason", async () => {
    daemon.answer = () => ({ status: 409, body: { error: "worktree is locked" } });
    open([run("a")]);
    await userEvent.click(archiveButton("a"));
    expect(await screen.findByTestId("toast-error")).toHaveTextContent("Archiving run failed: worktree is locked");
    expect(screen.getByTestId("toast-error").querySelector("[data-testid=toast-action]")).toBeNull();
    expect(row("a")).not.toHaveAttribute("data-archiving");
    expect(archiveButton("a")).toHaveAccessibleName("Archive");
  });

  it("greys a Run with live children, those a filter hides included, with the reason", async () => {
    open([run("epic"), run("k1", { parent_run_id: "epic", status: "running" }), run("k2", { parent_run_id: "epic", status: "paused" })]);
    expect(archiveButton("epic")).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(archiveButton("epic"));
    expect(sent()).toEqual([]);
    const menu = await openMenu("epic");
    expect(within(menu).getByTestId("run-menu-cleanup")).toHaveAttribute("aria-disabled", "true");
    expect(menu).toHaveTextContent("2 child runs still running");
  });

  it("« Stop and archive » keeps its confirmation, then waits and says the end the same way", async () => {
    open([run("abc1234", { status: "running" })]);
    expect(screen.queryByTestId("archive-run-button")).toBeNull();
    await openMenu("abc1234");
    expect(screen.getByTestId("run-menu-cleanup")).toHaveTextContent("Stop and archive");
    await userEvent.click(screen.getByTestId("run-menu-cleanup"));
    await screen.findByTestId("cleanup-retained");
    expect(sent()).toEqual([]);
    await userEvent.type(screen.getByTestId("cleanup-confirm-input"), "abc1234");
    await userEvent.click(screen.getByTestId("cleanup-confirm-button"));
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("1 run archived");
    expect(sent()).toEqual([["abc1234", false]]);
  });
});

describe("« Show »", () => {
  it("opens Archived and scrolls to it, from another tab too", async () => {
    open([run("a"), run("b")]);
    await userEvent.click(archiveButton("a"));
    await screen.findByTestId("toast-success");
    await event();
    await userEvent.click(screen.getByRole("tab", { name: "Triggers" }));
    await userEvent.click(screen.getByRole("button", { name: "Show" }));
    expect(await screen.findByText("Run a")).toBeInTheDocument();
    expect(screen.getByTestId("run-archived-chevron")).toHaveAttribute("aria-expanded", "true");
    await waitFor(() =>
      expect(vi.mocked(Element.prototype.scrollIntoView).mock.contexts).toContain(screen.getByTestId("run-archived-section")),
    );
    expect(closeSurfaces).toHaveBeenCalled();
    expect(screen.queryByTestId("toast-success")).toBeNull();
    // Answered: folded by hand, it stays folded.
    await userEvent.click(screen.getByTestId("run-archived-chevron"));
    await event();
    expect(screen.getByTestId("run-archived-chevron")).toHaveAttribute("aria-expanded", "false");
  });

  it("brings back a collapsed list", async () => {
    open([run("a"), run("b")]);
    await userEvent.click(archiveButton("a"));
    await screen.findByTestId("toast-success");
    localStorage.setItem("pdo.ui.collapsed.runs", "1");
    act(() => void window.dispatchEvent(new StorageEvent("storage", { key: null })));
    expect(row("b")).toBeNull();
    await event();
    await userEvent.click(screen.getByRole("button", { name: "Show" }));
    expect(await screen.findByText("Run a")).toBeInTheDocument();
  });
});

describe("a work that would be lost", () => {
  beforeEach(() => {
    daemon.answer = (c) => (c.body.force ? undefined : LOSS(c.runId));
  });

  it("opens the dialog on it, the focus on Cancel; only « Archive anyway » forces", async () => {
    open([run("a"), run("b")]);
    await userEvent.click(archiveButton("a"));
    const dialog = await screen.findByRole("dialog", { name: "Archive this run and lose its work?" });
    expect(dialog).toHaveTextContent("This run holds work no other branch keeps (1 commit). Archive anyway archives it and deletes that work.");
    expect(within(dialog).getByTestId("unretained-run")).toHaveTextContent("Run a");
    expect(within(dialog).getByTestId("unretained-commit")).toHaveTextContent("7c1e09a");
    expect(dialog).toHaveTextContent("To keep it, merge or push its branch first, then archive.");
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    expect(screen.queryByTestId("toast-error")).toBeNull();
    // A reflex Enter destroys nothing, and gives the row back.
    await userEvent.keyboard("{Enter}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(row("a")).not.toHaveAttribute("data-archiving");
    expect(archiveButton("a")).toHaveFocus();
    expect(sent()).toEqual([["a", false]]);

    await userEvent.click(archiveButton("a"));
    await userEvent.click(await screen.findByRole("button", { name: "Archive anyway" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("1 run archived");
    expect(sent()).toEqual([["a", false], ["a", false], ["a", true]]);
  });

  it.each(["Reply", "Terminal"])("waits in a message while the person types (%s), « Review » opens it", async (field) => {
    daemon.hold = [];
    open([run("a")]);
    await userEvent.click(archiveButton("a"));
    await userEvent.type(screen.getByLabelText(field), "Please al");
    await act(async () => daemon.hold!.forEach((go) => go()));
    const message = await screen.findByTestId("toast-warning");
    expect(message).toHaveTextContent("1 run would lose work");
    expect(screen.queryByRole("dialog")).toBeNull();
    await userEvent.keyboard("so check");
    expect(screen.getByLabelText(field)).toHaveValue("Please also check");
    await userEvent.click(within(message).getByRole("button", { name: "Review" }));
    expect(await screen.findByRole("dialog", { name: "Archive this run and lose its work?" })).toBeInTheDocument();
    expect(screen.queryByTestId("toast-warning")).toBeNull();
  });

  it("waits in a message while another dialog is open; archived again, that message goes", async () => {
    daemon.hold = [];
    open([run("a"), run("b")]);
    await userEvent.click(archiveButton("a"));
    await userEvent.click(archiveButton("b"));
    await act(async () => daemon.hold!.forEach((go) => go()));
    expect(await screen.findAllByRole("dialog")).toHaveLength(1);
    expect(await screen.findByTestId("toast-warning")).toHaveTextContent("1 run would lose work");
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    daemon.hold = null;
    await userEvent.click(archiveButton("b"));
    expect(await screen.findByRole("dialog")).toHaveTextContent("Run b");
    expect(screen.queryByTestId("toast-warning")).toBeNull();
  });
});

describe("the list as a Run leaves it", () => {
  it("gives the focus to the next row after a keyboard gesture, to the list after the mouse", async () => {
    open([run("a"), run("b"), run("c"), run("d")]);
    act(() => archiveButton("b").focus());
    await userEvent.keyboard("{Enter}");
    await screen.findByTestId("toast-success");
    await event();
    expect(row("c")).toHaveFocus();

    await userEvent.click(archiveButton("c"));
    await screen.findByText("2 runs archived");
    await event();
    expect(document.querySelector(".lp-scroll")).toHaveFocus();
  });

  it("falls back to the row before after the last one, and never takes a focus moved elsewhere", async () => {
    open([run("a"), run("b"), run("c")]);
    act(() => archiveButton("c").focus());
    await userEvent.keyboard("{Enter}");
    await screen.findByTestId("toast-success");
    await event();
    expect(row("b")).toHaveFocus();

    act(() => archiveButton("b").focus());
    await userEvent.keyboard("{Enter}");
    screen.getByLabelText("Reply").focus();
    await screen.findByText("2 runs archived");
    await event();
    expect(screen.getByLabelText("Reply")).toHaveFocus();
  });

  it("keeps the place of a keyboard user who archives from the menu", async () => {
    open([run("a"), run("b")]);
    act(() => within(row("a")).getByTestId("run-row-menu").focus());
    await userEvent.keyboard("{Enter}");
    (await screen.findByTestId("run-menu-cleanup")).focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByTestId("toast-success");
    await waitFor(() => expect(row("a")).toHaveFocus());
    await event();
    expect(row("b")).toHaveFocus();
  });

  it("does not open Archived nor scroll for the Run on screen; opened later by a link, it does", async () => {
    const { rerender } = open([run("a"), run("b"), run("old", { status: "archived" })], "a");
    await screen.findByTestId("run-archived-chevron");
    vi.mocked(Element.prototype.scrollIntoView).mockClear();
    await userEvent.click(archiveButton("a"));
    await screen.findByTestId("toast-success");
    await event();
    await waitFor(() => expect(screen.getByTestId("run-archived-count")).toHaveTextContent("2"));
    expect(screen.getByTestId("run-archived-chevron")).toHaveAttribute("aria-expanded", "false");
    expect(Element.prototype.scrollIntoView).not.toHaveBeenCalled();

    rerender(<Page selected="b" />);
    rerender(<Page selected="a" />);
    expect(screen.getByTestId("run-archived-chevron")).toHaveAttribute("aria-expanded", "true");
    expect(await screen.findByText("Run a")).toBeInTheDocument();
  });
});
