// The two lists a value is picked from: one value, or several.
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Rocket } from "lucide-react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { settle } from "../../../test/daemon";
import { MultiSelect } from "./MultiSelect";
import { Select, type SelectOption } from "./index";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const trigger = () => screen.getByRole("button", { name: "Branch" });
/** The open list: a head as `# Remote`, a mark on the value (`*`) and on the line the keys are on (`>`). */
const list = () => {
  // The tick stands on the value the list tells of, and only there.
  for (const el of screen.queryAllByRole("option")) if (el.querySelector(".d-pop__mark")) expect([el.title, !!el.querySelector(".d-pop__mark svg")]).toEqual([el.title, el.getAttribute("aria-selected") === "true"]);
  const box = screen.queryByRole("listbox", { name: "Branch" });
  if (!box) return null;
  return [...box.children].map((el) => {
    if (el.getAttribute("role") !== "option") return `# ${el.textContent}`;
    const marks = [el.hasAttribute("data-hi") && ">", el.getAttribute("aria-selected") === "true" && "*", el.getAttribute("aria-disabled") && "off"];
    return [...marks.filter(Boolean), [...el.querySelectorAll("span")].map((s) => s.textContent).filter(Boolean).join(" ")].join(" ");
  });
};
/** What the list shows after each gesture. */
async function walk(steps: [string | (() => unknown), string[] | null][]) {
  const got = [];
  /** The keys the list left to the page. */
  const left: string[] = [];
  for (const [gesture] of steps) {
    if (typeof gesture === "string") {
      if (fireEvent.keyDown(document.activeElement!, { key: gesture })) left.push(gesture);
    }
    else await gesture();
    got.push(list());
  }
  expect(got).toEqual(steps.map(([, lines]) => lines));
  return left;
}

const BRANCHES: SelectOption[] = [
  { value: "main", label: "main", group: "Local" },
  { value: "old", label: "release/2.13", group: "Local", disabled: true, title: "Merged" },
  { value: "release", label: "release/2.14", group: "Local", hint: "2 ahead" },
  { value: "fix", label: "fix/login", group: "Remote" },
];

it("one value: the keys open the list on it, step over what is off, find a name as it is typed, and pick", async () => {
  const picked: string[] = [];
  function Branch({ options = BRANCHES }: { options?: SelectOption[] }) {
    const [value, set] = useState("main");
    return <Select label="Branch" value={value} options={options} onChange={(v) => (picked.push(v), set(v))} />;
  }
  const { unmount } = render(<Branch />);
  trigger().focus();
  const [main, old, release, fix] = ["main", "off release/2.13", "release/2.14 2 ahead", "fix/login"];
  const at = (line: string, value = "main") =>
    ["# Local", main, old, release, "# Remote", fix].map((l) => (l === line ? "> " : "") + (l.startsWith(value) && !l.startsWith("#") ? "* " : "") + l);
  const toThePage = await walk([
    ["x", null],
    ["ArrowDown", at(main)],
    ["ArrowDown", at(release)],
    ["ArrowDown", at(fix)],
    ["ArrowDown", at(main)],
    ["ArrowUp", at(fix)],
    ["Home", at(main)],
    ["End", at(fix)],
    // Letters typed quickly make a word; after a pause, a new one.
    ["r", at(release)],
    [() => settle(700), at(release)],
    ["f", at(fix)],
    ["r", at(fix)],
    [() => settle(700), at(fix)],
    ["m", at(main)],
    // With Ctrl, a letter is the browser's.
    [() => settle(700), at(main)],
    [() => void ["ctrlKey", "metaKey", "altKey"].forEach((held) => expect(fireEvent.keyDown(document.activeElement!, { key: "f", [held]: true })).toBe(true)), at(main)],
    ["Escape", null],
    [" ", at(main)],
    ["Enter", null],
    ["ArrowUp", at(main)],
    ["End", at(fix)],
    ["Tab", null],
    ["Enter", at(main)],
    ["End", at(fix)],
    [" ", null],
    ["Enter", at(fix, "fix")],
    [() => fireEvent.pointerMove(screen.getByRole("option", { name: /2\.13/ })), at(fix, "fix")],
    [() => fireEvent.click(screen.getByRole("option", { name: /2\.13/ })), at(fix, "fix")],
    [() => fireEvent.pointerMove(screen.getByRole("option", { name: /2\.14/ })), at(release, "fix")],
    [() => fireEvent.click(screen.getByRole("option", { name: /2\.14/ })), null],
  ]);
  expect(toThePage).toEqual(["x", "r", "f", "r", "m", "Tab"]);
  // Picking the value it already has says nothing.
  expect([picked, trigger().textContent, document.activeElement === trigger()]).toEqual([["fix", "release"], "release/2.14", true]);
  unmount();

  // Past 8 values, or when asked: a field to search, in the names and the hints.
  const many = ["main", "release/2.14", "release/2.13", "fix/login", "fix/logout", "docs", "ci", "perf", "tests"].map((v) => ({ value: v, label: v, hint: v === "ci" ? "login job" : undefined }));
  render(<Branch options={many} />);
  fireEvent.click(trigger());
  const type = (value: string) => () => fireEvent.change(screen.getByRole("textbox", { name: "Branch" }), { target: { value } });
  expect([list()!.length, document.activeElement]).toEqual([9, screen.getByRole("textbox", { name: "Branch" })]);
  const toTheField = await walk([
    [type("LOGIN"), ["> fix/login", "ci login job"]],
    // In the field, Home, End and a space belong to the text.
    ["End", ["> fix/login", "ci login job"]],
    [" ", ["> fix/login", "ci login job"]],
    ["ArrowUp", ["fix/login", "> ci login job"]],
    [type("nothing"), ["# No match"]],
    ["Enter", ["# No match"]],
    [type("ci"), ["> ci login job"]],
    ["Enter", null],
  ]);
  expect(toTheField).toEqual(["End", " "]);
  expect([picked.at(-1), trigger().textContent]).toEqual(["ci", "ci"]);
});

it("one value: what the closed list shows, says on hover and tells of itself", () => {
  const long = `feature/${"a-very-long-name-".repeat(8)}`;
  const options = [{ value: "all", label: "All" }, { value: "long", label: long, icon: Rocket }];
  const looks: [string, Partial<React.ComponentProps<typeof Select>>, Record<string, string | null>][] = [
    ["a value", { value: "all" }, { text: "All", title: "All" }],
    ["a filter in force, too long for its place", { value: "long", active: true, meta: "12" }, { text: `${long}12`, title: long, "data-active": "true" }],
    ["none yet", { value: null }, { text: "Branch", title: "Branch" }],
    ["none yet, refused", { value: null, placeholder: "Pick a run", invalid: true }, { text: "Pick a run", title: "Branch", "aria-invalid": "true" }],
    ["a hover of its own", { value: "all", title: "The pipeline's branch" }, { text: "All", title: "The pipeline's branch" }],
    ["off", { value: "all", disabled: true }, { text: "All", title: "All", disabled: "" }],
  ];
  const got = looks.map(([name, props]) => {
    const { unmount } = render(<Select label="Branch" options={options} value={null} onChange={() => {}} {...props} />);
    const el = trigger();
    const attrs = ["title", "data-active", "aria-invalid", "disabled"].flatMap((a) => (el.hasAttribute(a) ? [[a, el.getAttribute(a)]] : []));
    fireEvent.keyDown(el, { key: "ArrowDown" });
    expect([name, el.getAttribute("aria-expanded")]).toEqual([name, String(!props.disabled)]);
    unmount();
    return [name, { text: el.textContent, ...Object.fromEntries(attrs) }];
  });
  expect(got).toEqual(looks.map(([name, , look]) => [name, look]));
});

it("several values: the list stays open between choices, and the closed one sums them up", async () => {
  const names = ["auto-triage", "disk-janitor", "grill", "implement-loop", "plan", "review", "triage"];
  function Branches({ count = 7, initial = [] as string[] }) {
    const [values, set] = useState(initial);
    return (
      <>
        <MultiSelect
          label="Branch"
          plural="pipelines"
          values={values}
          onChange={set}
          options={names.slice(0, count).map((v) => ({ value: v, label: v, disabled: v === "plan", group: v === "grill" ? "Mine" : "Team" }))}
        />
        <output>{values.join()}</output>
      </>
    );
  }
  const says = () => [trigger().textContent, trigger().title, trigger().hasAttribute("data-active"), screen.queryByTestId("multi-select-count")?.textContent ?? null];
  const option = (name: string) => screen.getByRole("option", { name });
  const { unmount } = render(<Branches />);
  expect(says()).toEqual(["All", "All", false, null]);
  trigger().focus();
  fireEvent.keyDown(trigger(), { key: "ArrowDown" });
  const field = screen.getByRole("textbox", { name: "Branch" });
  expect(document.activeElement).toBe(field);
  const steps: [() => unknown, string, unknown[]][] = [
    [() => fireEvent.click(option("grill")), "grill", ["grill", "grill", true, "1 selected"]],
    [() => fireEvent.click(option("auto-triage")), "grill,auto-triage", ["2 pipelines", "grill, auto-triage", true, "2 selected"]],
    [() => fireEvent.click(option("plan")), "grill,auto-triage", ["2 pipelines", "grill, auto-triage", true, "2 selected"]],
    [() => fireEvent.click(option("grill")), "auto-triage", ["auto-triage", "auto-triage", true, "1 selected"]],
    [() => fireEvent.click(option("review").querySelector("button")!), "review", ["review", "review", true, "1 selected"]],
    [() => (fireEvent.keyDown(field, { key: "T" }), fireEvent.change(field, { target: { value: "TRI" } })), "review", ["review", "review", true, "1 selected"]],
    [() => (fireEvent.keyDown(field, { key: "ArrowUp" }), fireEvent.keyDown(field, { key: "Enter" })), "review,triage", ["2 pipelines", "review, triage", true, "2 selected"]],
    [() => (fireEvent.keyDown(field, { key: "ArrowDown" }), fireEvent.keyDown(field, { key: "Enter" })), "review,triage,auto-triage", ["3 pipelines", "review, triage, auto-triage", true, "3 selected"]],
    [() => fireEvent.click(screen.getByRole("button", { name: "All" })), "", ["All", "All", false, "0 selected"]],
    [() => fireEvent.keyDown(field, { key: "Tab" }), "", ["All", "All", false, null]],
  ];
  const listed: string[] = [];
  const got = steps.map(([gesture]) => {
    gesture();
    listed.push(screen.queryAllByRole("option").map((o) => `${o.hasAttribute("data-hi") ? "> " : ""}${o.title}`).join());
    return [screen.getByRole("status").textContent, says()];
  });
  expect(listed.slice(-6)).toEqual(["> auto-triage,disk-janitor,grill,implement-loop,plan,review,triage", "> auto-triage,triage", "auto-triage,> triage", "> auto-triage,triage", "> auto-triage,triage", ""]);
  expect(got).toEqual(steps.map(([, values, said]) => [values, said]));
  // Opened again, the search is empty.
  fireEvent.click(trigger());
  expect(screen.getAllByRole("option").map((o) => o.title)).toEqual(names);
  unmount();

  // Six values or fewer: no field, the list takes the keys itself. A value that is gone keeps its name.
  render(<Branches count={3} initial={["renamed"]} />);
  expect(says()).toEqual(["renamed", "renamed", true, null]);
  fireEvent.click(trigger());
  expect(screen.queryByRole("textbox")).toBeNull();
  const box = screen.getByRole("listbox", { name: "Branch" });
  expect([box.tabIndex, box.getAttribute("aria-multiselectable"), [...box.children].map((el) => el.textContent)]).toEqual([0, "true", ["Team", "auto-triageOnly", "disk-janitorOnly", "Mine", "grillOnly"]]);
  fireEvent.keyDown(box, { key: "ArrowUp" });
  fireEvent.keyDown(box, { key: " " });
  expect(says()).toEqual(["2 pipelines", "renamed, grill", true, "2 selected"]);
  // « All » clears a single value too.
  fireEvent.click(option("grill"));
  fireEvent.click(screen.getByRole("button", { name: "All" }));
  expect(says()).toEqual(["All", "All", false, "0 selected"]);
});
