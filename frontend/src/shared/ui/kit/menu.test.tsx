// Menus and popovers: their keys, their submenus, what they refuse, what closes them, and where they open.
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { Bell } from "lucide-react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { settle } from "../../../test/daemon";
import { seen } from "../../../test/seen";
import { resetToasts } from "../toast";
import Toaster from "../Toaster";
import { Menu, type MenuEntry, Popover, TextInput, toast } from "./index";
import { Floating, type Side } from "./layer";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  cleanup();
  resetToasts();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const opener = () => screen.getByRole("button", { name: "More" });
const more = ({ toggle }: { toggle: () => void }) => (
  <button type="button" onClick={toggle}>
    More
  </button>
);
const focused = () => document.activeElement?.textContent ?? null;
const menus = () => screen.queryAllByRole("menu").map((m) => m.getAttribute("aria-label")!);
/** A key where the focus is, and the click a browser makes of Enter or Space on a button. */
async function key(name: string) {
  const el = document.activeElement!;
  const left = fireEvent.keyDown(el, { key: name });
  if (left && (name === "Enter" || name === " ")) fireEvent.click(el);
  // The page behind does not scroll under the menu.
  if (/^(Arrow(Up|Down)|Home|End)$/.test(name)) expect([name, left]).toEqual([name, false]);
  await settle(50);
}

it("a menu from the keyboard: the arrows turn round, a letter finds its entry, a submenu opens beside and closes alone", async () => {
  const chosen: string[] = [];
  const pick = (label: string, props: object = {}): MenuEntry => ({ label, onSelect: () => chosen.push(label), ...props });
  const entries: MenuEntry[] = [
    pick("Deploy", { icon: Bell, kbd: "D" }),
    { kind: "separator" },
    { kind: "label", label: "History" },
    pick("Roll back", { hint: "to 2.13" }),
    pick("Delete", { danger: true, disabled: true }),
    { label: "Move to", submenu: [pick("Project A", { checked: true, radio: true }), { label: "Archive", submenu: [pick("2025"), pick("2026")] }] },
    pick("Rename", { checked: false }),
  ];
  const { container } = render(<Menu label="Environment" trigger={more} entries={entries} />);
  const steps: [string, string | null, string[]][] = [
    ["Enter", "DeployD", ["Environment"]],
    ["ArrowDown", "Roll backto 2.13", ["Environment"]],
    ["ArrowDown", "Move to", ["Environment"]],
    ["ArrowDown", "Rename", ["Environment"]],
    ["ArrowDown", "DeployD", ["Environment"]],
    ["ArrowUp", "Rename", ["Environment"]],
    ["r", "Roll backto 2.13", ["Environment"]],
    ["r", "Rename", ["Environment"]],
    ["Home", "DeployD", ["Environment"]],
    // An entry without a submenu has nothing to open; Tab does not leave the menu.
    ["ArrowRight", "DeployD", ["Environment"]],
    ["Tab", "DeployD", ["Environment"]],
    ["m", "Move to", ["Environment"]],
    ["ArrowRight", "Project A", ["Environment", "Move to"]],
    ["ArrowDown", "Archive", ["Environment", "Move to"]],
    ["ArrowRight", "2025", ["Environment", "Move to", "Archive"]],
    ["ArrowLeft", "Archive", ["Environment", "Move to"]],
    ["Escape", "Move to", ["Environment"]],
    ["ArrowRight", "Project A", ["Environment", "Move to"]],
    ["ArrowDown", "Archive", ["Environment", "Move to"]],
    ["ArrowRight", "2025", ["Environment", "Move to", "Archive"]],
    ["ArrowDown", "2026", ["Environment", "Move to", "Archive"]],
    ["Enter", "More", []],
    ["Enter", "DeployD", ["Environment"]],
    ["End", "Rename", ["Environment"]],
    ["Escape", "More", []],
  ];
  act(() => opener().focus());
  const got: typeof steps = [];
  for (const [name] of steps) {
    await key(name);
    got.push([name, focused(), menus()]);
  }
  expect(got).toEqual(steps);
  expect(chosen).toEqual(["2026"]);

  // The same with the pointer: a submenu opens under it, and closes when it moves on.
  fireEvent.click(opener());
  await settle(50);
  const menu = screen.getByRole("menu", { name: "Environment" });
  expect(seen(menu)).toEqual(["[<bell> Deploy D]", "---", "History", "[Roll back to 2.13]", "[off Delete]", "[Move to <chevron-right>]", "[Rename]"]);
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Delete" }));
  const hovered = ["Move to", "Rename", "Move to"].map((name) => {
    fireEvent.pointerEnter(within(menu).getByText(name).closest("button")!);
    return menus();
  });
  expect(hovered).toEqual([["Environment", "Move to"], ["Environment"], ["Environment", "Move to"]]);
  expect(within(menu).getByRole("menuitem", { name: "Move to" })).toHaveAttribute("aria-expanded", "true");
  // Escape closes one menu at a time, the one under the pointer first.
  within(menu).getByRole("menuitem", { name: "Move to" }).focus();
  await key("Escape");
  expect(menus()).toEqual(["Environment"]);
  fireEvent.pointerEnter(within(menu).getByText("Move to").closest("button")!);
  const radio = screen.getByRole("menuitemradio", { name: "Project A" });
  expect([radio.getAttribute("aria-checked"), within(menu).getByRole("menuitemcheckbox", { name: "Rename" }).getAttribute("aria-checked")]).toEqual(["true", "false"]);
  fireEvent.click(radio);
  expect([chosen, menus(), document.activeElement]).toEqual([["2026", "Project A"], [], opener()]);
  expect(container.querySelector("[role=menu]")).toBeNull();
});

it("an entry refused stays greyed and inert, its reason once at the foot, or on the entry itself", async () => {
  const chosen: string[] = [];
  const why = "You can't edit notes in Project P. Ask an administrator of P.";
  const entries: MenuEntry[] = [
    { label: "Open", onSelect: () => chosen.push("Open") },
    { label: "Edit", disabledReason: why, onSelect: () => chosen.push("Edit") },
    { label: "Delete", disabledReason: why, onSelect: () => chosen.push("Delete") },
    { label: "Copy", disabled: true, onSelect: () => chosen.push("Copy") },
  ];
  const reached = async () => {
    fireEvent.click(opener());
    await settle(50);
    const names = [];
    for (let i = 0; i < 3; i++) {
      names.push(focused());
      await key("Enter");
      if (!menus().length) {
        fireEvent.click(opener());
        await settle(50);
        for (let j = 0; j < i; j++) await key("ArrowDown");
      }
      await key("ArrowDown");
    }
    for (const name of ["Edit", "Delete", "Copy"]) {
      const item = screen.getByRole("menuitem", { name });
      expect(item).toHaveAttribute("aria-disabled", "true");
      fireEvent.click(item);
    }
    return names;
  };
  const feet = () => screen.queryAllByTestId("menu-disabled-reason").map((n) => n.textContent);
  const { unmount } = render(<Menu label="Task" trigger={more} entries={entries} />);
  expect([await reached(), feet(), chosen]).toEqual([["Open", "Open", "Open"], [why], ["Open", "Open", "Open"]]);
  unmount();
  chosen.length = 0;

  // Said on the entry: the arrows stop there, and its hover or its focus says why.
  render(<Menu label="Task" trigger={more} entries={entries} reasons="tooltip" />);
  expect([await reached(), feet(), chosen]).toEqual([["Open", "Edit", "Delete"], [], ["Open"]]);
  await key("Home");
  await settle(1000);
  await key("ArrowDown");
  await settle(1000);
  expect([focused(), screen.getByRole("tooltip").textContent]).toEqual(["Edit", why]);
  expect(document.activeElement).toHaveAttribute("aria-describedby", screen.getByRole("tooltip").id);
  cleanup();

  render(<Menu label="Task" trigger={more} entries={[entries[0], entries[3]]} />);
  fireEvent.click(opener());
  expect([menus(), feet()]).toEqual([["Task"], []]);
});

/** Where things are on the screen, by test id; jsdom lays nothing out. */
let boxes: Record<string, [top: number, bottom: number, left: number, right: number]> = {};
function laidOut() {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const panel = this.classList.contains("d-pop") || this.classList.contains("floating") ? "panel" : (this.dataset.testid ?? "");
    const [top, bottom, left, right] = boxes[panel] ?? [0, 0, 0, 0];
    return { top, bottom, left, right, x: left, y: top, width: right - left, height: bottom - top, toJSON() {} };
  });
}

it("a popover takes the focus, and closes on Escape, on a press elsewhere, on what moves its button; not on a toast or a list beside", async () => {
  const undone = vi.fn();
  function Page() {
    const [n, setN] = useState(0);
    return (
      <div data-testid="page">
        <div data-testid="beside" />
        <button type="button">Elsewhere</button>
        <Popover label="Inbox" trigger={({ toggle }) => <button type="button" data-testid="button" onClick={toggle}>More</button>}>
          {(close) => (
            <>
              <TextInput aria-label="Name" />
              <button type="button" onClick={() => toast("Deleted", "info", { actionLabel: "Undo", onAction: undone })}>
                Delete
              </button>
              <button type="button" onClick={() => setN(n + 1)}>{`Seen ${n}`}</button>
              <button type="button" onClick={close}>
                Done
              </button>
            </>
          )}
        </Popover>
        <Toaster />
      </div>
    );
  }
  laidOut();
  const shown = () => screen.queryByRole("dialog", { name: "Inbox" }) !== null;
  const click = (name: string) => () => {
    const el = screen.getByRole("button", { name });
    fireEvent.pointerDown(el);
    fireEvent.click(el);
  };
  const gestures: [string, () => unknown, boolean][] = [
    ["a press inside", click("Seen 0"), true],
    ["a toast's action", () => (click("Delete")(), click("Undo")()), true],
    ["a list beside it scrolls", () => fireEvent.scroll(screen.getByTestId("beside")), true],
    ["the page scrolls, its button where it was", () => fireEvent.scroll(screen.getByTestId("page")), true],
    ["a key that is not Escape", () => fireEvent.keyDown(document.activeElement!, { key: "a" }), true],
    ["the page scrolls, its button moves", () => ((top = -40), fireEvent.scroll(screen.getByTestId("page"))), false],
    ["the window is resized", () => fireEvent(window, new Event("resize")), false],
    ["a press elsewhere", click("Elsewhere"), false],
    ["its button again", click("More"), false],
    ["its own Done", click("Done"), false],
    ["Escape", () => fireEvent.keyDown(document.activeElement!, { key: "Escape" }), false],
  ];
  // The popover is anchored to the span around its button.
  let top = 40;
  render(<Page />);
  const anchor = opener().parentElement!;
  vi.spyOn(anchor, "getBoundingClientRect").mockImplementation(() => new DOMRect(10, top, 80, 20));
  const got: [string, boolean][] = [];
  for (const [name, gesture] of gestures) {
    top = 40;
    if (!shown()) {
      act(() => opener().focus());
      fireEvent.click(opener());
      await settle(50);
      expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Name" }));
    }
    gesture();
    got.push([name, shown()]);
    if (["Escape", "its own Done", "its button again"].includes(name)) expect([name, document.activeElement]).toEqual([name, opener()]);
  }
  expect(got).toEqual(gestures.map(([name, , open]) => [name, open]));
  expect(undone).toHaveBeenCalledOnce();
});

it("opens under its button, above it when the box or the window has no room below, and never out of the window", async () => {
  // The window is 1024 x 768. The scrolling body of a window ends at 600, its foot lies under it.
  laidOut();
  const body: [number, number, number, number] = [100, 600, 0, 800];
  const small: [number, number, number, number] = [0, 100, 0, 200];
  const cases: Record<string, [Record<string, typeof body>, "start" | "end", (string | undefined)[]]> = {
    "room below": [{ body, more: [200, 220, 100, 180], panel: small }, "start", ["bottom", "222px", "100px", ""]],
    "it would cover the window's foot": [{ body, more: [560, 580, 100, 180], panel: small }, "start", ["top", "458px", "100px", ""]],
    "no room in the box on either side": [{ body: [540, 600, 0, 800], more: [560, 580, 100, 180], panel: small }, "start", ["bottom", "582px", "100px", ""]],
    "aligned on its end": [{ body, more: [200, 220, 300, 380], panel: small }, "end", ["bottom", "222px", "180px", ""]],
    "too far right": [{ body, more: [200, 220, 950, 1000], panel: small }, "start", ["bottom", "222px", "816px", ""]],
    "too far left": [{ body, more: [200, 220, 10, 40], panel: small }, "end", ["bottom", "222px", "8px", ""]],
    "taller than what is left, more room below": [{ body: [0, 768, 0, 1024], more: [100, 120, 10, 40], panel: [0, 900, 0, 200] }, "start", ["bottom", "122px", "10px", "638px"]],
    "taller than what is left, more room above": [{ body: [0, 768, 0, 1024], more: [600, 620, 10, 40], panel: [0, 900, 0, 200] }, "start", ["top", "8px", "10px", "590px"]],
  };
  const got = Object.entries(cases).map(([name, [layout, align]]) => {
    boxes = layout;
    const { unmount } = render(
      <div data-testid="body" style={{ overflow: "auto" }}>
        <Menu label="Pick" align={align} entries={[{ label: "New" }]} trigger={({ toggle }) => <button type="button" onClick={toggle}>More</button>} />
      </div>,
    );
    opener().parentElement!.dataset.testid = "more";
    fireEvent.click(opener());
    const panel = screen.getByRole("menu").closest<HTMLElement>(".d-pop")!;
    const at = [panel.dataset.side, panel.style.top, panel.style.left, panel.style.maxHeight];
    unmount();
    return [name, at];
  });
  expect(Object.fromEntries(got)).toEqual(Object.fromEntries(Object.entries(cases).map(([name, [, , at]]) => [name, at])));

  // A bubble or a submenu: the side asked for, the other one when only that one has room.
  boxes = { panel: [0, 50, 0, 200] };
  const floats: [Side, number, number, "start" | "center", string[]][] = [
    ["right", 100, 100, "start", ["97px", "184px"]],
    ["right", 900, 100, "start", ["97px", "696px"]],
    ["left", 900, 100, "center", ["85px", "696px"]],
    ["left", 100, 100, "center", ["85px", "184px"]],
    ["right", 100, 760, "start", ["710px", "184px"]],
    ["bottom", 100, 100, "center", ["124px", "40px"]],
    ["bottom", 5, 100, "center", ["124px", "8px"]],
    ["bottom", 100, 740, "center", ["686px", "40px"]],
    ["top", 100, 100, "center", ["46px", "40px"]],
    ["top", 100, 30, "center", ["54px", "40px"]],
  ];
  const placed = floats.map(([side, x, y, align]) => {
    const anchor = document.createElement("i");
    anchor.getBoundingClientRect = () => new DOMRect(x, y, 80, 20);
    const { unmount } = render(<Floating anchor={anchor} open side={side} align={align} className="floating" data-testid="floating">text</Floating>);
    const { top, left } = screen.getByTestId("floating").style;
    unmount();
    return [side, x, y, align, [top, left]];
  });
  expect(placed).toEqual(floats);
});
