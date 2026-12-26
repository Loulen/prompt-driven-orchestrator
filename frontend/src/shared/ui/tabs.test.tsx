// The strip of open documents: what a tab tells of itself, and its place, changed by a drag.
import { cleanup, createEvent, fireEvent, render, screen } from "@testing-library/react";
import { Workflow } from "lucide-react";
import { useState } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { seen } from "../../test/seen";
import { DocTab } from "./DocTab";
import { useTabDrag } from "./useTabDrag";

afterEach(cleanup);
const tab = (name: string) => screen.getByRole("tab", { name: new RegExp(name) });

it("a tab says what it is, what is unsaved, and closes by its cross or the middle button without being opened", () => {
  const log: string[] = [];
  const doc = (name: string, more: object = {}) => (
    <DocTab active={false} kind={<Workflow />} label={name} title={`${name}.yaml, in ~/work`} closeLabel={`Close ${name}`} onActivate={() => log.push(`open ${name}`)} onClose={() => log.push(`close ${name}`)} onContextMenu={() => log.push(`menu of ${name}`)} {...more} />
  );
  const { container } = render(<div role="tablist">{[doc("ship", { active: true }), doc("plan", { dirty: true }), doc("review", { external: true }), doc("both", { dirty: true, external: true })].map((el, i) => <p key={i}>{el}</p>)}</div>);
  expect(seen(container, { titles: true })).toEqual([
    "[on <workflow> ship <x>‹Close›]‹ship.yaml, in ~/work›",
    "[<workflow> plan <x>‹Close›]‹plan.yaml, in ~/work›",
    "[<workflow> review <x>‹Close›]‹review.yaml, in ~/work›",
    "[<workflow> both <x>‹Close›]‹both.yaml, in ~/work›",
  ]);
  expect(screen.getAllByRole("tab").map((el) => [...el.querySelectorAll('[role="img"], [role="button"]')].map((part) => part.getAttribute("aria-label")).join())).toEqual(["Close ship", "Unsaved,Close plan", "Changed on disk,Close review", "Unsaved,Close both"]);
  fireEvent.click(tab("plan"));
  fireEvent.click(screen.getByRole("button", { name: "Close plan" }));
  // `false`: the browser does not start its own scroll.
  const middle = [fireEvent(tab("ship"), new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 })), fireEvent(tab("ship"), new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 2 }))];
  fireEvent.contextMenu(tab("review"));
  expect([middle, log]).toEqual([[false, true], ["open plan", "close plan", "close ship", "menu of review"]]);
});

it("a tab dragged over another shows the side it will land on, and only goes within its own group", () => {
  const moved = vi.fn();
  function Strip() {
    const [groups, setGroups] = useState<Record<string, string[]>>({ runs: ["a", "b", "c", "d"], pages: ["x"] });
    const drag = useTabDrag((group, id, index) => {
      moved(group, id, index);
      setGroups((all) => {
        const rest = all[group].filter((other) => other !== id);
        return { ...all, [group]: [...rest.slice(0, index), id, ...rest.slice(index)] };
      });
    });
    return Object.entries(groups).flatMap(([group, ids]) => ids.map((id, i) => <DocTab key={id} active={false} kind={null} label={`tab ${id}`} title={id} closeLabel="Close" onActivate={() => {}} onClose={() => {}} drag={drag.props(group, id, i)} />));
  }
  render(<Strip />);
  const strip = () => screen.getAllByRole("tab").map((el) => `${el.dataset.dragging ? "~" : ""}${el.dataset.drop === "before" ? "|" : ""}${el.title}${el.dataset.drop === "after" ? "|" : ""}`).join(" ");
  const held: Record<string, string> = {};
  const transfer = { setData: (kind: string, value: string) => (held[kind] = value), effectAllowed: "", dropEffect: "" };
  /** `false` when the tab takes the drag; `at` is the pointer, each tab 100 px wide. */
  const drag = (kind: "dragStart" | "dragOver" | "dragLeave" | "drop" | "dragEnd", id: string, at = 0) => {
    const el = tab(`tab ${id}`);
    el.getBoundingClientRect = () => new DOMRect(200, 0, 100, 30);
    const event = createEvent[kind](el, { dataTransfer: transfer });
    Object.defineProperty(event, "clientX", { value: 200 + at });
    return fireEvent(el, event);
  };
  const steps: [string, () => unknown, string][] = [
    ["nothing is dragged yet", () => drag("dragOver", "b", 80), "a b c d x"],
    ["b is taken", () => drag("dragStart", "b"), "a ~b c d x"],
    ["over itself", () => drag("dragOver", "b", 80), "a ~b c d x"],
    ["over the left half of d", () => drag("dragOver", "d", 49), "a ~b c |d x"],
    ["its right half", () => drag("dragOver", "d", 50), "a ~b c d| x"],
    ["it leaves d", () => drag("dragLeave", "d"), "a ~b c d x"],
    ["over a page", () => drag("dragOver", "x", 10), "a ~b c d x"],
    ["dropped on a page", () => drag("drop", "x", 10), "a ~b c d x"],
    ["dropped after d", () => (drag("dragOver", "d", 80), drag("drop", "d", 80)), "a c d b x"],
    ["back before a", () => (drag("dragStart", "b"), drag("dragOver", "a", 10), drag("drop", "a", 10)), "b a c d x"],
    ["after a, from the right", () => (drag("dragStart", "d"), drag("drop", "a", 90)), "b a d c x"],
    ["before d, from the left", () => (drag("dragStart", "b"), drag("drop", "d", 10)), "a b d c x"],
    ["dropped on itself", () => (drag("dragStart", "b"), drag("drop", "b", 90)), "a b d c x"],
    ["given up", () => (drag("dragStart", "b"), drag("dragOver", "c", 10), drag("dragEnd", "b")), "a b d c x"],
  ];
  const got = steps.map(([name, gesture]) => {
    gesture();
    return [name, strip()];
  });
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  expect([moved.mock.calls, held, transfer.effectAllowed, transfer.dropEffect]).toEqual([[["runs", "b", 3], ["runs", "b", 0], ["runs", "d", 2], ["runs", "b", 1]], { "text/plain": "b" }, "move", "move"]);
  drag("dragStart", "a");
  expect([drag("dragOver", "b"), drag("dragOver", "x"), drag("drop", "x"), drag("drop", "b")]).toEqual([false, true, true, false]);
});
