// The pieces of the left panel's lists: its bar, a group's head, the mark that selects a row, a
// row's actions, a long path.
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { Play, Workflow } from "lucide-react";
import { afterEach, expect, it, vi } from "vitest";
import { seen } from "../../../test/seen";
import { table } from "../../../test/table";
import LeftPaneBar from "../LeftPaneBar";
import { LeftTabsProvider } from "../leftTabs";
import MidPath from "../MidPath";
import { PanelRail } from "../PanelRail";
import SelectControl from "../SelectControl";
import GroupHeader from "./GroupHeader";
import { RowAction } from "./HoverBar";
import ListEmpty from "./ListEmpty";
import StatusMark from "./StatusMark";

afterEach(cleanup);
const button = (name: string) => screen.getByRole("button", { name });

it("the panel's bar holds the tabs, a dot on the one that has ticked rows, and ends on the button that collapses it", () => {
  const log: string[] = [];
  const tabs = [
    { id: "runs", label: "Runs", icon: Play, selected: 2 },
    { id: "pipelines", label: "Pipelines", icon: Workflow, selected: 3 },
    { id: "triggers", label: "Triggers", icon: Play, selected: 0 },
  ];
  const bar = (
    <LeftPaneBar title="Runs" testId="bar">
      <button type="button">New run</button>
    </LeftPaneBar>
  );
  const inPanel = (onCollapse?: () => void) => (
    <LeftTabsProvider value={{ tabs, active: "runs", onChange: (id) => log.push(id), onCollapse }}>{bar}</LeftTabsProvider>
  );
  const { rerender } = render(inPanel(() => log.push("collapsed")));
  expect(seen(screen.getByTestId("bar"))).toEqual(["[on <play> Runs] [<workflow> Pipelines] [<play> Triggers]", "Runs", "[New run] [<panel-left-close> Collapse the Runs list]"]);
  expect(screen.getAllByRole("tab").map((t) => [t.getAttribute("aria-label"), t.getAttribute("aria-selected"), t.querySelector("span")?.getAttribute("aria-label")])).toEqual([
    // The dot is for what another tab hides.
    ["Runs", "true", undefined],
    ["Pipelines", "false", "3 selected"],
    ["Triggers", "false", undefined],
  ]);
  const collapse = button("Collapse the Runs list");
  expect(collapse.parentElement!.lastElementChild).toBe(collapse);
  fireEvent.click(collapse);
  fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
  // No way to collapse it, or no panel at all.
  rerender(inPanel());
  expect(screen.queryByRole("button", { name: /^Collapse/ })).toBeNull();
  rerender(bar);
  expect(seen(screen.getByTestId("bar"))).toEqual(["Runs", "[New run]"]);
  rerender(<LeftPaneBar title="Runs" testId="bar" />);
  expect(seen(screen.getByTestId("bar"))).toEqual(["Runs"]);
  cleanup();

  render(<PanelRail side="left" label="Runs" expandLabel="Expand the Runs list" onExpand={() => log.push("expanded")} testId="rail" />);
  fireEvent.click(screen.getByTestId("rail-expand"));
  fireEvent.click(screen.getByText("Runs"));
  expect(log).toEqual(["collapsed", "pipelines", "expanded", "expanded"]);
});

it("a group's head folds by itself, and keeps its own buttons' gestures to them", () => {
  const log: string[] = [];
  const head = (props: Partial<React.ComponentProps<typeof GroupHeader>>) => (
    <GroupHeader label="shop-web" title="~/work/shop-web" count={4} allSelected={false} testPrefix="group" onSelectAll={() => log.push("all")} {...props} />
  );
  const folds = { onToggle: () => log.push("folded"), onEdit: () => log.push("edit"), awaiting: 2, incomplete: { count: 1, label: "1 Run left files behind" } };
  const { container, rerender } = render(head(folds));
  const shows = () => seen(container, { titles: true });
  expect(shows()).toEqual(["<chevron-down> shop-web <triangle-alert>1 [<pencil> Edit project] ‹Select all› 4‹~/work/shop-web›"]);
  rerender(head({ ...folds, collapsed: true, allSelected: true, deleted: true }));
  expect(shows()).toEqual(["<chevron-right> shop-web <triangle-alert>1 [<pencil> Edit project] <check>‹Select all› 4‹~/work/shop-web›"]);
  const chevron = button("Expand shop-web");
  expect([chevron.getAttribute("aria-expanded"), screen.getByTestId("group-awaiting").getAttribute("aria-label"), screen.getByTestId("group-incomplete").getAttribute("aria-label")]).toEqual([
    "false",
    "2 awaiting you",
    "1 Run left files behind",
  ]);
  rerender(head({ ...folds, collapsed: true, awaiting: 0 }));
  expect(screen.queryByTestId("group-awaiting")).toBeNull();
  rerender(head({ ...folds, collapsed: true, allSelected: true, deleted: true }));
  const all = screen.getByRole("checkbox", { name: "Select all in shop-web" });
  expect(all).toHaveAttribute("aria-checked", "true");
  const gestures: [string, () => unknown, string[]][] = [
    ["a click", () => fireEvent.click(chevron), ["folded"]],
    ["Enter and Space", () => (fireEvent.keyDown(chevron, { key: "Enter" }), fireEvent.keyDown(chevron, { key: " " })), ["folded", "folded"]],
    ["another key", () => fireEvent.keyDown(chevron, { key: "a" }), []],
    ["its box", () => fireEvent.click(all), ["all"]],
    ["its box by the keys", () => (fireEvent.keyDown(all, { key: "Enter" }), fireEvent.keyDown(all, { key: " " }), fireEvent.keyDown(all, { key: "a" })), ["all", "all"]],
    ["its pencil", () => fireEvent.click(button("Edit project")), ["edit"]],
    ["its pencil's keys", () => fireEvent.keyDown(button("Edit project"), { key: "Enter" }), []],
  ];
  const got = gestures.map(([name, gesture]) => ((log.length = 0), gesture(), [name, [...log]]));
  expect(got).toEqual(gestures.map(([name, , did]) => [name, did]));
  // One that does not fold is no button.
  rerender(head({}));
  expect([shows(), screen.queryByRole("button")]).toEqual([["shop-web ‹Select all› 4‹~/work/shop-web›"], null]);
});

it("the mark of a row is a box: it selects without opening the row, tells Shift, and wears the row's status until it is ticked", () => {
  const row = vi.fn();
  const picked: string[] = [];
  const onSelect = (e: { shiftKey: boolean; type: string }) => picked.push(`${e.type}${e.shiftKey ? " with Shift" : ""}`);
  const marks: [string, (selected: boolean) => React.ReactElement][] = [
    ["StatusMark", (selected) => <StatusMark glyph={<i>glyph</i>} tone="failed" selected={selected} selecting label="Select a" onSelect={onSelect} />],
    ["SelectControl", (selected) => <SelectControl selected={selected} dotClass="bg-st-running" pulse dotTitle="still merging" dotTestId="dot" label="Select a" onSelect={onSelect} />],
  ];
  for (const [name, mark] of marks) {
    const { rerender } = render(<div onClick={row} onKeyDown={row}>{mark(false)}</div>);
    const box = screen.getByRole("checkbox", { name: "Select a" });
    const state = () => [box.getAttribute("aria-checked"), box.title, screen.queryByTestId("select-check") !== null];
    expect([name, ...state()]).toEqual([name, "false", "Select a", false]);
    if (name === "StatusMark") {
      expect([box.dataset.tone, box.style.getPropertyValue("--mark-tone"), box.dataset.selecting, box.tabIndex, box.textContent]).toEqual(["failed", "var(--color-st-failed)", "true", 0, "glyph"]);
      for (const key of [" ", "Enter"]) expect(fireEvent.keyDown(box, { key })).toBe(false);
    } else {
      const dot = screen.getByTestId("dot");
      expect([dot.title, dot.className.includes("bg-st-running"), dot.className.includes("animate-pulse")]).toEqual(["still merging", true, true]);
    }
    fireEvent.click(box);
    fireEvent.click(box, { shiftKey: true });
    rerender(<div onClick={row} onKeyDown={row}>{mark(true)}</div>);
    expect([name, ...state(), screen.queryByTestId("dot")]).toEqual([name, "true", "Select a", true, null]);
    cleanup();
  }
  expect([picked, row.mock.calls.length]).toEqual([["keydown", "keydown", "click", "click with Shift", "click", "click with Shift"], 0]);
  render(<StatusMark glyph={<i />} selected={false} label="Select a" title="Queued" onSelect={onSelect} />);
  const plain = screen.getByRole("checkbox");
  expect([plain.style.getPropertyValue("--mark-tone"), plain.title]).toEqual(["var(--text-3)", "Queued"]);

  // Round, a ring of that colour while the whole row is hovered, a full round of the accent once ticked.
  const css = readFileSync(join(import.meta.dirname, "../../../app/leftList.css"), "utf8");
  const rule = (selector: string) => css.slice(css.indexOf(`\n  ${selector} {`)).split("}")[0];
  expect(rule(".lp-mark__box")).toMatch(/width: 14px[^}]*border: 2px solid var\(--mark-tone[^}]*border-radius: 50%/);
  expect(rule(".lp-row:hover .lp-mark .lp-mark__box")).toContain("display: grid");
  expect(rule('.lp-mark[aria-checked="true"] .lp-mark__box')).toMatch(/width: 16px[^}]*background: var\(--primary\)/);
  expect(rule(".lp-box")).toContain("border-radius: 50%");
});

it("a row's action does not open the row, and an empty list offers what fills it, or says why it cannot", () => {
  const row = vi.fn();
  const did = vi.fn();
  const { rerender } = render(<div onClick={row} onKeyDown={row}><RowAction icon={Play} label="Run it" onClick={did} /></div>);
  fireEvent.click(button("Run it"));
  fireEvent.keyDown(button("Run it"), { key: "Enter" });
  rerender(<div onClick={row}><RowAction icon={Play} label="Run it" onClick={did} disabledReason="Not yours" /></div>);
  fireEvent.click(button("Run it"));
  expect([did.mock.calls.length, row.mock.calls.length]).toEqual([1, 0]);
  cleanup();

  const empty = (props: object) => <ListEmpty icon={Play} title="No Run yet" testId="empty" {...props} />;
  const { rerender: again } = render(empty({ actionLabel: "New run", onAction: did }));
  fireEvent.click(button("New run"));
  again(empty({ actionLabel: "New run", onAction: did, actionRefused: "Not yours" }));
  fireEvent.click(button("New run"));
  expect(seen(screen.getByTestId("empty"))).toEqual(["<play> No Run yet [off New run]"]);
  again(empty({ actionLabel: "New run", children: <p>Read the guide</p> }));
  expect(seen(screen.getByTestId("empty"))).toEqual(["<play> No Run yet", "Read the guide"]);
  expect(did).toHaveBeenCalledTimes(2);
});

it("a long path keeps its last folder whole, and the others never wider than they are", () => {
  // [the folders, the last one, the least room the folders keep]
  table<string, (string | null)[]>(
    {
      long: ["~/work/clients/shop-web", ["~/work/clients", "/shop-web", "3ch"]],
      "short folders": ["~/shop-web", ["~", "/shop-web", "1ch"]],
      "a trailing slash": ["/tmp/code/", ["/tmp", "/code", "3ch"]],
      "a bare name": ["shop-web", [null, "shop-web", ""]],
      "one folder at the root": ["/srv", [null, "/srv", ""]],
      "the root itself": ["/", [null, "/", ""]],
    },
    (path) => {
      const { unmount } = render(<MidPath path={path} testId="p" />);
      const el = screen.getByTestId("p");
      expect(el.title).toBe(path);
      const cut = [screen.queryByTestId("p-head")?.textContent ?? null, screen.getByTestId("p-tail").textContent, el.style.getPropertyValue("--ln-path-head")];
      unmount();
      return cut;
    },
  );
});
