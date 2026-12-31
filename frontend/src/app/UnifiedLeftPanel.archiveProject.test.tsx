/**
 * The archive of a Project (CORE-775), « Archive N completed runs » on its
 * header, played on the left panel over a fake daemon: what it takes, how it
 * counts, what the screen says at the end.
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { daemon, event, LOSS, openPage, release, row, run, sent, startDaemon, tick, ticked } from "../test/archivePage";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { Project } from "../workspace/model/project";

beforeEach(() => {
  startDaemon();
  daemon.projects = [
    { id: "shop", name: "Shop", members: ["/r"] },
    { id: "docs", name: "Docs", members: ["/r"] },
  ] as unknown as Project[];
});
afterEach(() => vi.unstubAllGlobals());

const shop = (id: string, over: Partial<RunListEntry> = {}) => run(id, { project_id: "shop", ...over });
const docs = (id: string, over: Partial<RunListEntry> = {}) => run(id, { project_id: "docs", ...over });

const group = (name: string) =>
  screen.queryAllByTestId("run-repo-group").find((g) => within(g).getByTestId("run-repo-label").textContent === name)!;
const header = (name: string) => within(group(name)).getByTestId("run-group-chevron");
const button = (name: string) => within(group(name)).queryByTestId("bulk-action-archive-group")!;
const count = (name: string) => within(group(name)).getByTestId("run-group-count").textContent;

const SHOP = [
  shop("a"),
  shop("flop", { status: "failed" }),
  shop("live", { status: "running" }),
  shop("l1", { parent_run_id: "live" }),
  shop("l2", { parent_run_id: "live" }),
  shop("epic"),
  shop("k1", { parent_run_id: "epic" }),
  shop("k2", { parent_run_id: "epic", status: "failed" }),
];

describe("« Archive N completed runs » on a Project's header", () => {
  it("takes the completed Runs and their families, counts them, and leaves the rest", async () => {
    daemon.hold = [];
    openPage([...SHOP, docs("d")]);
    expect(button("Shop")).toHaveAccessibleName("Archive 4 completed runs");
    expect(button("Shop")).toHaveTextContent(/^4$/);
    expect(button("Docs")).toHaveAccessibleName("Archive 1 completed run");
    await userEvent.hover(button("Shop"));
    const tip = await screen.findByRole("tooltip");
    expect(tip).toHaveTextContent("Archive 4 completed runs");
    expect(tip).toHaveTextContent("Includes 1 failed child run");

    await userEvent.click(button("Shop"));
    expect(group("Shop").dataset.collapsed).toBe("false");
    for (const id of ["a", "epic", "k1", "k2"]) expect(row(id)).toHaveAttribute("data-archiving");
    for (const id of ["flop", "live", "l1", "l2", "d"]) expect(row(id)).not.toHaveAttribute("data-archiving");
    expect(button("Shop")).toHaveTextContent("0/4");
    // Seen without the hover, inert, and a click on it folds nothing.
    expect(button("Shop").closest(".lp-hover-in")).toBeNull();
    await userEvent.click(button("Shop"));
    expect(group("Shop").dataset.collapsed).toBe("false");

    await release();
    expect(button("Shop")).toHaveAccessibleName("Archiving 1 of 4 runs");
    await event();
    expect(count("Shop")).toBe("7");
    await release();
    expect(screen.getByTestId("toast-success")).toHaveTextContent("4 runs archived");
    expect(button("Shop")).toBeNull();
    await event();
    expect(sent()).toEqual([["a", false], ["epic", false]]);
    for (const id of ["flop", "live", "l1", "l2", "d"]) expect(row(id)).toBeInTheDocument();
  });

  it("takes only what the search keeps, not a parent shown as the path to a child", async () => {
    openPage([shop("a", { name: "Blue one" }), shop("b"), shop("c", { name: "Blue two", parent_run_id: "b" }), docs("d")]);
    expect(button("Shop")).toHaveTextContent(/^3$/);
    await userEvent.click(screen.getByTestId("run-search-loupe"));
    await userEvent.type(screen.getByTestId("run-search-input"), "Blue");
    expect(row("b")).toBeInTheDocument();
    expect(button("Shop")).toHaveTextContent(/^2$/);
    await userEvent.click(button("Shop"));
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("2 runs archived");
    expect(sent()).toEqual([["a", false], ["c", false]]);
  });

  it("archives a folded Project, which stays folded", async () => {
    openPage(SHOP);
    fireEvent.click(header("Shop"));
    await userEvent.click(button("Shop"));
    expect(await screen.findByTestId("toast-success")).toHaveTextContent("4 runs archived");
    await event();
    expect(group("Shop").dataset.collapsed).toBe("true");
    expect(count("Shop")).toBe("4");
  });

  it("is absent without a completed Run to take, and on the section Archived", async () => {
    openPage([shop("flop", { status: "failed" }), shop("held"), shop("kid", { parent_run_id: "held", status: "paused" }), shop("old", { status: "archived" })]);
    expect(button("Shop")).toBeNull();
    const archived = await screen.findByTestId("run-archived-section");
    expect(within(archived).queryByTestId("bulk-action-archive-group")).toBeNull();
  });

  it("leaves a Run the caller may not archive", async () => {
    daemon.refused = { a: "Ask an administrator of Shop." };
    openPage([shop("a"), shop("b")]);
    await waitFor(() => expect(button("Shop")).toHaveTextContent(/^1$/));
    await userEvent.click(button("Shop"));
    await screen.findByTestId("toast-success");
    expect(sent()).toEqual([["b", false]]);
  });

  it("is greyed with the refusal's sentence when they are all refused", async () => {
    daemon.refused = { a: "Ask an administrator of Shop.", b: "Ask an administrator of Shop." };
    openPage([shop("a"), shop("b")]);
    await waitFor(() => expect(button("Shop")).toHaveAttribute("aria-disabled", "true"));
    act(() => button("Shop").focus());
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Ask an administrator of Shop.");
    fireEvent.click(button("Shop"));
    expect(sent()).toEqual([]);
    expect(group("Shop").dataset.collapsed).toBe("false");
  });

  it("counts two Projects archived at the same time apart, and adds up their messages", async () => {
    daemon.hold = [];
    openPage([shop("a"), shop("b"), docs("d"), docs("e"), docs("f")]);
    await userEvent.click(button("Shop"));
    await userEvent.click(button("Docs"));
    expect([button("Shop"), button("Docs")].map((b) => b.textContent)).toEqual(["0/2", "0/3"]);
    await release();
    expect([button("Shop"), button("Docs")].map((b) => b.textContent)).toEqual(["1/2", "1/3"]);
    await release();
    expect(screen.getByTestId("toast-success")).toHaveTextContent("2 runs archived");
    await release();
    expect(screen.getByTestId("toast-success")).toHaveTextContent("5 runs archived");
  });

  it("opens the dialog on the refused family only, and offers it again once closed", async () => {
    daemon.answer = (c) => (c.runId === "epic" ? LOSS("k1") : undefined);
    openPage(SHOP);
    await tick("k1");
    await userEvent.click(button("Shop"));
    await screen.findByRole("dialog", { name: "Archive this run and lose its work?" });
    expect(screen.getByTestId("toast-success")).toHaveTextContent("1 run archived");
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await event();
    expect(button("Shop")).toHaveTextContent(/^3$/);
    expect(row("epic")).not.toHaveAttribute("data-archiving");
    expect(ticked()).toEqual(["k1"]);
  });
});

describe("the focus after the archive of a Project", () => {
  it.each<[string, () => Promise<unknown>, () => Element | null]>([
    ["keyboard: the header", () => userEvent.keyboard("{Enter}"), () => header("Shop")],
    ["mouse: the list", () => userEvent.click(button("Shop")), () => document.querySelector(".lp-scroll")],
  ])("%s", async (_, archive, target) => {
    openPage(SHOP);
    act(() => button("Shop").focus());
    await archive();
    await screen.findByTestId("toast-success");
    await event();
    expect(target()).toHaveFocus();
    expect(group("Shop").dataset.collapsed).toBe("false");
  });

  it("goes to the list when the header leaves too", async () => {
    openPage([shop("a"), docs("d", { status: "running" })]);
    act(() => button("Shop").focus());
    await userEvent.keyboard("{Enter}");
    await screen.findByTestId("toast-success");
    await event();
    expect(group("Shop")).toBeUndefined();
    expect(document.querySelector(".lp-scroll")).toHaveFocus();
  });
});
