import { cleanup, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import type { Actor } from "../shared/generated/Actor";
import { later, settle, Status } from "../test/daemon";
import { serve } from "../test/runsList";
import { aroundEachTrigger, at, choice, copied, hint, inRow, key, look, menu, on, open, part, press, row, rows, said, sent, settled, toasts, trigger, triggers } from "../test/triggersPage";
import type { Project } from "../workspace/model/project";

/** The Triggers list: what each row says of its Trigger, the gestures on one or on many, the pause of all. */
aroundEachTrigger();

const PROJECTS = [{ id: "P1", name: "Shop", members: ["/home/me/shop"] }, { id: "P2", name: "Blog", members: ["/home/me/blog"] }] as Project[];
const dialog = () => look(screen.getByRole("dialog"));
const answer = async (name: string) => (fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name })), await settled(), settled());
const switches = () => screen.getAllByRole("switch", { name: /able trigger$/ }).map((el) => `${el.getAttribute("aria-label")} ${el.getAttribute("aria-checked")}`);

it("says of each Trigger its Pipeline, when it fires next and how its last fire ended, or why it does not fire", async () => {
  const suspension = { reason: "No budget left this month", extension: "budget" };
  await open({
    elements: { last: true, overlap: true },
    triggers: [
      trigger("Nightly", { next_fire_at: on(2, "09:00"), last_fired_at: at("09:00"), last_outcome: "fired", guard_command: "test -s inbox" }),
      trigger("Every quarter", { cron: "*/15 * * * *", next_fire_at: at("10:00:20"), last_fired_at: at("09:45"), last_outcome: "guard-exit-nonzero", overlap_policy: "allow", max_concurrent: 2 }),
      trigger("Weekly", { cron: "0 9 * * 1", next_fire_at: on(7), last_fired_at: on(-1), last_outcome: "error", overlap_policy: "allow" }),
      trigger("Refused", { cron: "0 * * * *", next_fire_at: at("11:00"), last_fired_at: at("09:00"), last_outcome: "refused" }),
      trigger("Asleep", { last_outcome: "skipped-overlap" }),
      trigger("New", { next_fire_at: at("10:30") }),
      trigger("Off", { enabled: false, next_fire_at: at("11:00") }),
      trigger("Suspended", { suspension, next_fire_at: at("11:00") }),
      trigger("Suspended and off", { suspension, enabled: false }),
    ],
  });
  expect([rows(true), switches(), [...document.querySelectorAll<HTMLElement>("[data-trigger-row]")].map((el) => JSON.stringify(el.dataset))]).toEqual([
    [
      "[on Disable trigger]‹Disable trigger› Nightly‹Nightly› <shield-question-mark> <skip-forward> <circle-check: Last outcome: Fired",
      "Last fired Dec 1, 09:00 UTC> ‹Last outcome: Fired⏎Last fired Dec 1, 09:00 UTC⏎Click to select, Shift+click for a range› ship‹ship› 1h <calendar-clock> 23h‹Next fire in 23h⏎daily at 09:00 UTC›",
      "[on Disable trigger]‹Disable trigger› Every quarter‹Every quarter› <layers> <triangle-alert: Last outcome: Guard skip",
      "Last fired Dec 1, 09:45 UTC> ‹Last outcome: Guard skip⏎Last fired Dec 1, 09:45 UTC⏎Click to select, Shift+click for a range› ship‹ship› 15m <calendar-clock> now‹Next fire now⏎every 15 min›",
      "[on Disable trigger]‹Disable trigger› Weekly‹Weekly› <layers> <circle-x: Last outcome: Error",
      "Last fired Nov 29, 10:00 UTC> ‹Last outcome: Error⏎Last fired Nov 29, 10:00 UTC⏎Click to select, Shift+click for a range› ship‹ship› Sun <calendar-clock> 6d‹Next fire in 6d⏎0 9 * * 1 UTC›",
      "[on Disable trigger]‹Disable trigger› Refused‹Refused› <skip-forward> <circle-x: Last outcome: Refused",
      "Last fired Dec 1, 09:00 UTC> ‹Last outcome: Refused⏎Last fired Dec 1, 09:00 UTC⏎Click to select, Shift+click for a range› ship‹ship› 1h <calendar-clock> 1h‹Next fire in 1h⏎hourly›",
      "[on Disable trigger]‹Disable trigger› Asleep‹Asleep› <skip-forward> <triangle-alert: Last outcome: Skipped, overlap",
      "Never fired> ‹Last outcome: Skipped, overlap⏎Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Not scheduled: Run now or disable and enable it to resume⏎daily at 09:00 UTC›",
      "[on Disable trigger]‹Disable trigger› New‹New› <skip-forward> <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> 30m‹Next fire in 30m⏎daily at 09:00 UTC›",
      "[ Enable trigger]‹Enable trigger› Off‹Off› <skip-forward> <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> off‹Disabled⏎daily at 09:00 UTC›",
      "[ Disable trigger]‹Suspended: No budget left this month⏎Suspended by the extension budget.› Suspended‹Suspended› <pause> suspended <skip-forward> <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Suspended: No budget left this month⏎Suspended by the extension budget.›",
      "[ Enable trigger]‹Suspended: No budget left this month⏎Suspended by the extension budget.› Suspended and off‹Suspended and off› <pause> suspended <skip-forward> <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Suspended: No budget left this month⏎Suspended by the extension budget.›",
    ],
    [
      "Disable trigger true",
      "Disable trigger true",
      "Disable trigger true",
      "Disable trigger true",
      "Disable trigger true",
      "Disable trigger true",
      "Enable trigger false",
      "Disable trigger false",
      "Enable trigger false",
    ],
    [
      "{\"lines\":\"2\",\"testid\":\"trigger-row\",\"triggerRow\":\"Nightly\"}",
      "{\"lines\":\"2\",\"testid\":\"trigger-row\",\"triggerRow\":\"Every quarter\"}",
      "{\"lines\":\"2\",\"testid\":\"trigger-row\",\"triggerRow\":\"Weekly\"}",
      "{\"lines\":\"2\",\"testid\":\"trigger-row\",\"triggerRow\":\"Refused\"}",
      "{\"lines\":\"2\",\"testid\":\"trigger-row\",\"triggerRow\":\"Asleep\"}",
      "{\"lines\":\"2\",\"testid\":\"trigger-row\",\"triggerRow\":\"New\"}",
      "{\"lines\":\"2\",\"off\":\"true\",\"testid\":\"trigger-row\",\"triggerRow\":\"Off\"}",
      "{\"lines\":\"2\",\"suspended\":\"true\",\"testid\":\"trigger-row\",\"triggerRow\":\"Suspended\"}",
      "{\"lines\":\"2\",\"off\":\"true\",\"suspended\":\"true\",\"testid\":\"trigger-row\",\"triggerRow\":\"Suspended and off\"}",
    ],
  ]);
  const hints = [];
  for (const [id, mark] of [["Nightly", "guard"], ["Every quarter", "overlap"], ["Weekly", "overlap"], ["Nightly", "overlap"], ["Suspended", "suspended"]]) hints.push(await hint(within(row(id)).getByTestId(`trigger-${mark}`)));
  // Long, the name and the pill are both cut by an ellipsis.
  expect(["name", "suspended"].map((part) => within(row("Suspended")).getByTestId(`trigger-${part}`).className)).toEqual(["lp-name", "lp-suspended"]);
  // Its last fire is dated in the reader's own time.
  hints.push((await hint(within(row("Nightly")).getByTestId("trigger-last-fired"))).map((l) => l.replace(/\d/g, "0")));
  expect([hints, within(row("Suspended")).getByRole("note").getAttribute("aria-label")]).toEqual([
    [
      ["Guard: test -s inbox"],
      ["Overlap: allow (max 2 concurrent)"],
      ["Overlap: allow (unlimited concurrent fires)"],
      ["Overlap: skip (default)"],
      ["No budget left this monthSuspended by the extension budget."],
      ["Last firedTue 0 Dec 0000, 00:00:00"],
    ],
    "Suspended: No budget left this month",
  ]);
  // The time passes: the next fire nears.
  await settle(60_000 * 31);
  expect(rows().filter((l) => /Nightly|New|<calendar/.test(l))).toEqual([
    "[on Disable trigger] Nightly <shield-question-mark> <skip-forward> <circle-check: Last outcome: Fired",
    "Last fired Dec 1, 09:00 UTC> ship 1h <calendar-clock> 22h",
    "Last fired Dec 1, 09:45 UTC> ship 46m <calendar-clock> now",
    "Last fired Nov 29, 10:00 UTC> ship Sun <calendar-clock> 6d",
    "Last fired Dec 1, 09:00 UTC> ship 1h <calendar-clock> 29m",
    "Never fired> ship <calendar-clock> —",
    "[on Disable trigger] New <skip-forward> <circle: Never fired> ship <calendar-clock> now",
    "[ Enable trigger] Off <skip-forward> <circle: Never fired> ship <calendar-clock> off",
    "[ Disable trigger] Suspended <pause> suspended <skip-forward> <circle: Never fired> ship <calendar-clock> —",
    "[ Enable trigger] Suspended and off <pause> suspended <skip-forward> <circle: Never fired> ship <calendar-clock> —",
  ]);
});

it("shows what this person chose to see, on one line when nothing of the second is left", async () => {
  const one = [trigger("Nightly", { next_fire_at: at("11:00"), last_fired_at: at("09:00"), last_outcome: "fired", guard_command: "true" }), trigger("New")];
  const shown: Record<string, unknown> = {};
  const all = { pipeline: true, last: true, next: true, guard: true, overlap: true };
  const cases: Record<string, Record<string, boolean> | undefined> = {
    "as it comes": undefined, "all of it": all, "no Pipeline": { ...all, pipeline: false }, "no last fire": { ...all, last: false }, "no next fire": { ...all, next: false },
    "no guard": { ...all, guard: false }, "no overlap": { ...all, overlap: false }, "one line": { ...all, pipeline: false, last: false, next: false },
  };
  for (const [name, elements] of Object.entries(cases)) {
    await open({ triggers: one, elements });
    shown[name] = [rows(), row("New").dataset.lines, row("New").querySelectorAll(".lp-l2").length];
  }
  expect(shown).toEqual({
    "as it comes": [
      [
        "[on Disable trigger] Nightly <shield-question-mark> <circle-check: Last outcome: Fired",
        "Last fired Dec 1, 09:00 UTC> ship <calendar-clock> 1h",
        "[on Disable trigger] New <circle: Never fired> ship <calendar-clock> —",
      ],
      "2",
      1,
    ],
    "all of it": [
      [
        "[on Disable trigger] Nightly <shield-question-mark> <skip-forward> <circle-check: Last outcome: Fired",
        "Last fired Dec 1, 09:00 UTC> ship 1h <calendar-clock> 1h",
        "[on Disable trigger] New <skip-forward> <circle: Never fired> ship <calendar-clock> —",
      ],
      "2",
      1,
    ],
    "no Pipeline": [
      [
        "[on Disable trigger] Nightly <shield-question-mark> <skip-forward> <circle-check: Last outcome: Fired",
        "Last fired Dec 1, 09:00 UTC> 1h <calendar-clock> 1h",
        "[on Disable trigger] New <skip-forward> <circle: Never fired> <calendar-clock> —",
      ],
      "2",
      1,
    ],
    "no last fire": [
      [
        "[on Disable trigger] Nightly <shield-question-mark> <skip-forward> <circle-check: Last outcome: Fired",
        "Last fired Dec 1, 09:00 UTC> ship <calendar-clock> 1h",
        "[on Disable trigger] New <skip-forward> <circle: Never fired> ship <calendar-clock> —",
      ],
      "2",
      1,
    ],
    "no next fire": [
      [
        "[on Disable trigger] Nightly <shield-question-mark> <skip-forward> <circle-check: Last outcome: Fired",
        "Last fired Dec 1, 09:00 UTC> ship 1h",
        "[on Disable trigger] New <skip-forward> <circle: Never fired> ship",
      ],
      "2",
      1,
    ],
    "no guard": [
      [
        "[on Disable trigger] Nightly <skip-forward> <circle-check: Last outcome: Fired",
        "Last fired Dec 1, 09:00 UTC> ship 1h <calendar-clock> 1h",
        "[on Disable trigger] New <skip-forward> <circle: Never fired> ship <calendar-clock> —",
      ],
      "2",
      1,
    ],
    "no overlap": [
      [
        "[on Disable trigger] Nightly <shield-question-mark> <circle-check: Last outcome: Fired",
        "Last fired Dec 1, 09:00 UTC> ship 1h <calendar-clock> 1h",
        "[on Disable trigger] New <circle: Never fired> ship <calendar-clock> —",
      ],
      "2",
      1,
    ],
    "one line": [
      ["[on Disable trigger] <circle-check: Last outcome: Fired", "Last fired Dec 1, 09:00 UTC> Nightly <shield-question-mark> <skip-forward>", "[on Disable trigger] <circle: Never fired> New <skip-forward>"],
      "1",
      0,
    ],
  });
  // On one line it does the same.
  await inRow("Nightly", "Select Nightly", "checkbox");
  await inRow("New", "Disable trigger", "switch");
  await inRow("Nightly", "Run now");
  fireEvent.click(row("New"));
  await settled();
  expect([rows(), sent(), said]).toEqual([
    ["* [on Disable trigger] <circle-check: Last outcome: Fired", "Last fired Dec 1, 09:00 UTC> <check> Nightly <shield-question-mark> <skip-forward>", "> [ Enable trigger] <circle: Never fired> New <skip-forward>"],
    ["PATCH /triggers/New {\"enabled\":false}"],
    ["run Nightly"],
  ]);
});

it("a Trigger is chosen by a click, Enter or Space; each of its gestures is on its row and in its menu", async () => {
  await open({ triggers: [trigger("t1", { name: "Nightly" }), trigger("t2", { name: "Hourly", enabled: false })] });
  const steps: unknown[] = [];
  const step = async (name: string, act: () => unknown) => {
    const [before, said_] = [sent().length, said.length];
    await act();
    await settled();
    steps.push([name, sent().slice(before), said.slice(said_), rows().filter((l) => l.includes("> ")).join()]);
  };
  await step("a click", () => fireEvent.click(row("t1")));
  await step("Enter", () => key({ key: "Enter" }, row("t2")));
  await step("Space", () => key({ key: " " }, row("t1")));
  await step("another key", () => key({ key: "a" }, row("t2")));
  await step("Enter on its switch", () => key({ key: "Enter" }, within(row("t2")).getByRole("switch")));
  await step("Run now", () => inRow("t1", "Run now"));
  await step("Edit", () => inRow("t1", "Edit trigger"));
  await step("its switch", () => inRow("t1", "Disable trigger", "switch"));
  await step("its switch again", () => inRow("t1", "Enable trigger", "switch"));
  steps.push([await menu("t1"), await hint(within(row("t2")).getByTestId("trigger-run-now"))]);
  await key({ key: "Escape" });
  steps.push(await menu("t2"));
  await key({ key: "Escape" });
  await step("menu, Run now", () => choice("t1", "Run now"));
  await step("menu, Edit", () => choice("t2", "Edit"));
  await step("menu, Enable", () => choice("t2", "Enable"));
  await step("menu, Copy trigger id", () => choice("t2", "Copy trigger id"));
  steps.push([copied, toasts()]);
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async () => Promise.reject(new Error("no")) }, configurable: true });
  document.execCommand = () => false;
  await choice("t2", "Copy trigger id");
  steps.push(toasts());
  // Suspended by an extension, a Trigger is still switched off, or back on, by hand.
  await open({ triggers: [trigger("t3", { suspension: { reason: "No budget left", extension: "budget" } })] });
  await step("a suspended one, its switch", () => inRow("t3", "Disable trigger", "switch"));
  await step("its switch again", () => inRow("t3", "Enable trigger", "switch"));
  expect(steps).toEqual([
    ["a click", [], [], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["Enter", [], [], "[on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,> [ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["Space", [], [], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["another key", [], [], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["Enter on its switch", [], [], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["Run now", [], ["run t1"], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["Edit", [], ["edit t1"], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["its switch", ["PATCH /triggers/t1 {\"enabled\":false}"], [], "> [ Enable trigger] Nightly <circle: Never fired> ship <calendar-clock> off,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    [
      "its switch again",
      ["PATCH /triggers/t1 {\"enabled\":true}"],
      [],
      "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off",
    ],
    [["[<play> Run now]", "[<pencil> Edit]", "[<power> Disable]", "[<copy> Copy trigger id]", "---", "[<trash2> Delete]"], ["Run nowDisabled: enable it first"]],
    ["[off <play> Run now]", "[<pencil> Edit]", "[<power> Enable]", "[<copy> Copy trigger id]", "---", "[<trash2> Delete]", "<lock> Disabled: enable it first"],
    ["menu, Run now", [], ["run t1"], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    ["menu, Edit", [], ["edit t2"], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[ Enable trigger] Hourly <circle: Never fired> ship <calendar-clock> off"],
    [
      "menu, Enable",
      ["PATCH /triggers/t2 {\"enabled\":true}"],
      [],
      "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[on Disable trigger] Hourly <circle: Never fired> ship <calendar-clock> —",
    ],
    ["menu, Copy trigger id", [], [], "> [on Disable trigger] Nightly <circle: Never fired> ship <calendar-clock> —,[on Disable trigger] Hourly <circle: Never fired> ship <calendar-clock> —"],
    [["t2"], ["<info> Trigger id copied [<x> Dismiss]"]],
    ["<info> Trigger id copied [<x> Dismiss]", "<circle-alert> The clipboard is not available [<x> Dismiss]"],
    ["a suspended one, its switch", ["PATCH /triggers/t3 {\"enabled\":false}"], [], "[ Enable trigger] t3 <pause> suspended <circle: Never fired> ship <calendar-clock> —"],
    ["its switch again", ["PATCH /triggers/t3 {\"enabled\":true}"], [], "[ Disable trigger] t3 <pause> suspended <circle: Never fired> ship <calendar-clock> —"],
  ]);
});

it("a Trigger is deleted once confirmed; what the daemon refuses is said, and nothing changes", async () => {
  await open({ triggers: [trigger("t1", { name: "Nightly" }), trigger("t2", { name: "Hourly" })], refuses: { "t1 DELETE": new Status(409, { error: "a Run of it is starting" }), "t2 PATCH": new Status(409, { error: "its Pipeline is gone" }) } });
  await inRow("t1", "Delete trigger");
  const steps: unknown[] = [dialog()];
  await answer("Cancel");
  steps.push([screen.queryByRole("dialog"), sent()]);
  await choice("t1", "Delete");
  await answer("Delete");
  steps.push([dialog(), rows().length]);
  triggers.state.refuses = { "t2 PATCH": triggers.state.refuses["t2 PATCH"] };
  await answer("Retry");
  steps.push([screen.queryByRole("dialog"), rows(), sent()]);
  await inRow("t2", "Disable trigger", "switch");
  steps.push([toasts(), switches()]);
  // Gone meanwhile, a Trigger is deleted all the same.
  triggers.state.refuses = { "t2 DELETE": new Status(404, { error: "no such trigger" }) };
  await inRow("t2", "Delete trigger");
  await answer("Delete");
  steps.push([screen.queryByRole("dialog")]);
  expect(steps).toEqual([
    ["Delete this trigger?", "[100%] [<maximize2> Expand] [<x> Close]", "Its schedule and fire history go", "Nightly", "[Cancel] [Delete]"],
    [null, []],
    [["Delete this trigger?", "[100%] [<maximize2> Expand] [<x> Close]", "<circle-x> Deleting failed a Run of it is starting", "Its schedule and fire history go", "Nightly", "[Cancel] [Retry]"], 2],
    [null, ["[on Disable trigger] Hourly <circle: Never fired> ship <calendar-clock> —"], ["DELETE /triggers/t1", "DELETE /triggers/t1"]],
    [["<circle-alert> Saving trigger failed: its Pipeline is gone [<x> Dismiss]"], ["Disable trigger true"]],
    [null],
  ]);
});

it("groups the Triggers by Projet, else by repository; a group folds, is selected whole, and leads to its settings", async () => {
  const all = [
    trigger("shop 1", { project_id: "P1" }), trigger("blog", { project_id: "P2", effective_repo: "/home/me/blog" }), trigger("shop 2", { project_id: "P1" }),
    trigger("a tool", { effective_repo: "/home/me/tool" }), trigger("its fork", { effective_repo: "/home/you/tool" }),
  ];
  await open({ triggers: all, projects: PROJECTS });
  const steps: unknown[] = [rows(true)];
  await press("Collapse Shop");
  steps.push(rows());
  await press("Expand Shop");
  for (const name of ["Edit project", "Name project"]) {
    fireEvent.click(screen.getAllByRole("button", { name })[0]);
    await settled();
  }
  steps.push(said);
  fireEvent.click(screen.getAllByTestId("trigger-group-select-all")[1]);
  await settled();
  steps.push(rows().filter((l) => l.startsWith("* ")));
  fireEvent.click(screen.getAllByTestId("trigger-group-select-all")[1]);
  await settled();
  steps.push(rows().filter((l) => l.startsWith("* ")).length);
  await open({ triggers: [trigger("one", { effective_repo: "/home/me/tool" }), trigger("two", { effective_repo: "/home/me/tool" })] });
  steps.push(rows());
  expect(steps).toEqual([
    [
      "<chevron-down> Blog [<pencil> Edit project] ‹Select all› 1‹/home/me/blog›",
      "[on Disable trigger]‹Disable trigger› blog‹blog› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Not scheduled: Run now or disable and enable it to resume⏎daily at 09:00 UTC›",
      "<chevron-down> Shop [<pencil> Edit project] ‹Select all› 2‹/home/me/shop›",
      "[on Disable trigger]‹Disable trigger› shop 1‹shop 1› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Not scheduled: Run now or disable and enable it to resume⏎daily at 09:00 UTC›",
      "[on Disable trigger]‹Disable trigger› shop 2‹shop 2› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Not scheduled: Run now or disable and enable it to resume⏎daily at 09:00 UTC›",
      "<chevron-down> me/tool [<pencil> Name project] ‹Select all› 1‹/home/me/tool›",
      "[on Disable trigger]‹Disable trigger› a tool‹a tool› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Not scheduled: Run now or disable and enable it to resume⏎daily at 09:00 UTC›",
      "<chevron-down> you/tool [<pencil> Name project] ‹Select all› 1‹/home/you/tool›",
      "[on Disable trigger]‹Disable trigger› its fork‹its fork› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Not scheduled: Run now or disable and enable it to resume⏎daily at 09:00 UTC›",
    ],
    [
      "<chevron-down> Blog [<pencil> Edit project] 1",
      "[on Disable trigger] blog <circle: Never fired> ship <calendar-clock> —",
      "<chevron-right> Shop [<pencil> Edit project] 2",
      "<chevron-down> me/tool [<pencil> Name project] 1",
      "[on Disable trigger] a tool <circle: Never fired> ship <calendar-clock> —",
      "<chevron-down> you/tool [<pencil> Name project] 1",
      "[on Disable trigger] its fork <circle: Never fired> ship <calendar-clock> —",
    ],
    ["settings {\"projectId\":\"P2\"}", "settings {\"draft\":{\"name\":\"me/tool\",\"members\":[\"/home/me/tool\"]}}"],
    ["* [on Disable trigger] shop 1 <circle: Never fired> <check> ship <calendar-clock> —", "* [on Disable trigger] shop 2 <circle: Never fired> <check> ship <calendar-clock> —"],
    0,
    ["[on Disable trigger] one <circle: Never fired> ship <calendar-clock> —", "[on Disable trigger] two <circle: Never fired> ship <calendar-clock> —"],
  ]);
});

it("« Pause all » stops every schedule, from any browser, and leaves each Trigger as it is", async () => {
  await open({ triggers: [trigger("t1", { next_fire_at: at("11:00") }), trigger("t2", { enabled: false })] });
  const pause = () => screen.getByRole("switch", { name: /all triggers$/ });
  const state = () => [pause().getAttribute("aria-label"), pause().getAttribute("aria-checked"), part("triggers-paused-banner"), rows(true).filter((l) => l.includes("<calendar")), switches()];
  const steps: unknown[] = [state()];
  const slow = later({ ok: true, paused: true });
  triggers.on("POST /triggers/pause", slow.answer);
  fireEvent.click(pause());
  await settled();
  steps.push(state());
  slow.release();
  await settled();
  triggers.on("POST /triggers/pause", new Status(500, { error: "disk" }));
  await press("Resume");
  steps.push([state()[1], toasts()]);
  await triggers.emit({ type: "triggers_paused", paused: false });
  steps.push(state()[1]);
  steps.push(sent());
  await open({ paused: true });
  steps.push([pause().getAttribute("aria-checked"), part("triggers-list-panel")]);
  fireEvent.click(screen.getAllByRole("button", { name: "New trigger" })[1]);
  await press("Resume");
  steps.push([pause().getAttribute("aria-checked"), said, sent()]);
  expect(steps).toEqual([
    [
      "Pause all triggers",
      "false",
      ["(no triggers-paused-banner)"],
      [
        "[on Disable trigger]‹Disable trigger› t1‹t1› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> 1h‹Next fire in 1h⏎daily at 09:00 UTC›",
        "[ Enable trigger]‹Enable trigger› t2‹t2› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> off‹Disabled⏎daily at 09:00 UTC›",
      ],
      ["Disable trigger true", "Enable trigger false"],
    ],
    [
      "Resume all triggers",
      "true",
      ["<circle-question-mark> All triggers paused Scheduled fires are suppressed; Run now still works. [Resume]"],
      [
        "[on Disable trigger]‹Disable trigger› t1‹t1› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> paused‹All triggers paused⏎daily at 09:00 UTC›",
        "[ Enable trigger]‹Enable trigger› t2‹t2› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> off‹Disabled⏎daily at 09:00 UTC›",
      ],
      ["Disable trigger true", "Enable trigger false"],
    ],
    ["true", ["<circle-alert> Resuming triggers failed: disk [<x> Dismiss]"]],
    "false",
    ["POST /triggers/pause {\"paused\":true}", "POST /triggers/pause {\"paused\":false}"],
    [
      "true",
      [
        "Triggers",
        "[on <play> Resume all triggers] [<plus> New trigger]",
        "<circle-question-mark> All triggers paused Scheduled fires are suppressed; Run now still works. [Resume]",
        "<calendar-clock> No triggers [<plus>New trigger]",
      ],
    ],
    ["false", ["new trigger"], ["POST /triggers/pause {\"paused\":false}"]],
  ]);
});

it("several Triggers are selected, then switched on, off, or deleted together", async () => {
  const all = [trigger("a"), trigger("b", { enabled: false }), trigger("c"), trigger("d", { enabled: false })];
  await open({ triggers: all });
  const bar = () => (screen.queryByRole("toolbar") ? look(screen.getByRole("toolbar")) : null);
  const names = () => rows().filter((l) => l.startsWith("* ")).length;
  const steps: unknown[] = [];
  await inRow("a", "Select a", "checkbox");
  steps.push([names(), bar()]);
  fireEvent.click(within(row("c")).getByRole("checkbox", { name: "Select c" }), { shiftKey: true });
  await settled();
  steps.push([names(), bar()]);
  await press("Enable");
  steps.push([sent(), names(), switches(), screen.queryAllByRole("dialog").map((el) => look(el))]);
  triggers.state.refuses = { "c PATCH": new Status(409, { error: "its Pipeline is gone" }) };
  await press("Disable");
  await settled();
  steps.push([sent().slice(1), screen.queryAllByRole("dialog").map((el) => look(el)), names()]);
  await key({ key: "Escape" });
  await settled();
  const pane = document.querySelector(".lp-scroll")!;
  await key({ key: "a", ctrlKey: true }, pane);
  await settled();
  steps.push(names());
  await key({ key: "Delete" }, pane);
  await settled();
  steps.push(dialog());
  await answer("Delete");
  steps.push([sent().slice(-4), rows(), part("triggers-list-panel").slice(-2)]);
  expect(steps).toEqual([
    [1, ["1 selected [off <power> Enable] [<power-off> Disable] [<trash2> Delete] [<x> Clear selection]"]],
    [3, ["3 selected [<power> Enable] [<power-off> Disable] [<trash2> Delete] [<x> Clear selection]"]],
    [["PATCH /triggers/b {\"enabled\":true}"], 2, ["Disable trigger true", "Disable trigger true", "Disable trigger true", "Enable trigger false"], []],
    [["PATCH /triggers/a {\"enabled\":false}", "PATCH /triggers/c {\"enabled\":false}"], [["<triangle-alert>", "1 done, 1 failed", "[100%] [<maximize2> Expand] [<x> Close]", "c — its Pipeline is gone", "[Close]"]], 1],
    4,
    ["<triangle-alert>", "Delete 4 triggers?", "[100%] [<maximize2> Expand] [<x> Close]", "This permanently deletes the selected triggers and their schedules. This can't be undone.", "[Cancel] [Delete]"],
    [["DELETE /triggers/a", "DELETE /triggers/b", "DELETE /triggers/c", "DELETE /triggers/d"], [], ["[<pause> Pause all triggers] [<plus> New trigger]", "<calendar-clock> No triggers [<plus>New trigger]"]],
  ]);
});

it("greys each gesture refused to this person, and says why; the others stay", async () => {
  const denied = { "t1 update": "Only its editor changes it.", "t1 delete": "Only an administrator deletes.", "t1 fire": "Only a Developer runs it.", "t2 delete": "Only an administrator deletes.", pause: "Only an administrator pauses.", create: "Not outside a Project.", "create P1": "Not in Shop.", "create P2": "Not in Blog." };
  const both = [trigger("t1", { project_id: "P1" }), trigger("t2", { enabled: false })];
  await open({ triggers: both, projects: PROJECTS, denied });
  await settled();
  const greyed = () => [...document.querySelectorAll<HTMLElement>("[aria-disabled=true]")];
  const steps: unknown[] = [triggers.asked(/authorize/).map((l) => JSON.parse(l.slice(16)).operations.map((o: { resource: string; verb: string | { action: string }; target?: string; projects?: string[] }) => [o.resource, typeof o.verb === "string" ? o.verb : o.verb.action, o.target, o.projects?.join()].filter(Boolean).join(" ")))];
  for (const el of greyed()) {
    fireEvent.click(el);
    await settled();
    steps.push([look(el)[0] ?? el.getAttribute("aria-label"), await hint(el)]);
  }
  steps.push([await menu("t1")]);
  await key({ key: "Escape" });
  steps.push([await menu("t2")]);
  await key({ key: "Escape" });
  await choice("t2", "Enable");
  steps.push([sent(), said, screen.queryByRole("dialog")]);
  // Several at once: what none allows is greyed, else those that allow it alone.
  const bar = () => look(screen.getByRole("toolbar")).join();
  await inRow("t1", "Select t1", "checkbox");
  steps.push([bar(), await hint(within(screen.getByRole("toolbar")).getByRole("button", { name: "Delete" }))]);
  await key({ key: "Delete" }, document.querySelector(".lp-scroll")!);
  steps.push(screen.queryByRole("dialog"));
  await inRow("t2", "Select t2", "checkbox");
  steps.push(bar());
  await press("Disable");
  await settled();
  steps.push(sent().slice(1));
  expect(steps).toEqual([
    [
      ["trigger pause", "trigger create"],
      ["repository read", "run create", "run create P1", "run create P2"],
      ["trigger pause", "trigger create", "trigger create P1", "trigger create P2", "trigger update t1 P1", "trigger delete t1 P1", "trigger fire t1 P1", "trigger update t2", "trigger delete t2", "trigger fire t2"],
      ["repository read", "run create", "run create P1", "run create P2"],
    ],
    ["[off <pause> Pause all triggers]", ["Pause all triggersOnly an administrator pauses."]],
    ["[off <plus> New trigger]", ["New triggerNot outside a Project."]],
    ["[off on Disable trigger]", ["Disable triggerOnly its editor changes it."]],
    ["[off <play> Run now]", ["Run nowOnly a Developer runs it."]],
    ["[off <pencil> Edit trigger]", ["Edit triggerOnly its editor changes it."]],
    ["[off <trash2> Delete trigger]", ["Delete triggerOnly an administrator deletes."]],
    ["[off <play> Run now]", ["Run nowDisabled: enable it first"]],
    ["[off <trash2> Delete trigger]", ["Delete triggerOnly an administrator deletes."]],
    [
      [
        "[off <play> Run now]",
        "[off <pencil> Edit]",
        "[off <power> Disable]",
        "[<copy> Copy trigger id]",
        "---",
        "[off <trash2> Delete]",
        "<lock> Only a Developer runs it.",
        "<lock> Only its editor changes it.",
        "<lock> Only an administrator deletes.",
      ],
    ],
    [["[off <play> Run now]", "[<pencil> Edit]", "[<power> Enable]", "[<copy> Copy trigger id]", "---", "[off <trash2> Delete]", "<lock> Disabled: enable it first", "<lock> Only an administrator deletes."]],
    [["PATCH /triggers/t2 {\"enabled\":true}"], [], null],
    ["1 selected [off <power> Enable] [off <power-off> Disable] [off <trash2> Delete] [<x> Clear selection]", ["DeleteOnly an administrator deletes."]],
    null,
    "2 selected [off <power> Enable] [<power-off> Disable] [off <trash2> Delete] [<x> Clear selection]",
    ["PATCH /triggers/t2 {\"enabled\":false}"],
  ]);
  // Several to delete, one of them refused: the others go.
  await press("Clear selection");
  await open({ triggers: both, denied: { "t1 delete": "Only an administrator deletes." } });
  for (const id of ["t1", "t2"]) await inRow(id, `Select ${id}`, "checkbox");
  fireEvent.click(within(screen.getByRole("toolbar")).getByRole("button", { name: "Delete" }));
  await settled();
  const asks = look(screen.getByRole("dialog"));
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
  await settled();
  expect([asks, sent(), rows()]).toEqual([
    ["<triangle-alert>", "Delete 1 trigger?", "[100%] [<maximize2> Expand] [<x> Close]", "This permanently deletes the selected triggers and their schedules. This can't be undone.", "[Cancel] [Delete]"],
    ["DELETE /triggers/t2"],
    ["* [on Disable trigger] t1 <circle: Never fired> <check> ship <calendar-clock> —"],
  ]);
  // One Projet where it may be created is enough.
  await open({ projects: PROJECTS, denied: { create: "Not outside a Project.", "create P1": "Not in Shop." } });
  expect(greyed()).toEqual([]);
});

it("the extensions mark a Trigger, add to its menu, and filter the list on it or on its Projet", async () => {
  const ada = { kind: "identified", namespace: "iam", id: "ada" } as Actor;
  const button = (name: string, value: string) =>
    function Filter({ filter, setFilter, label }: { filter: Record<string, string>; setFilter: (next: Record<string, string>) => void; label: string }) {
      return <button type="button" onClick={() => setFilter({ ...filter, [name]: value })}>{`${label}: ${filter[name] ?? "any"}`}</button>;
    };
  const heard: object[] = [];
  const ext = () => serve([["trigger/item", "decoration", "owner", "Owner"], ["trigger/item/menu", "action", "hand", "Hand over"], ["triggers/filter", "list_filter", "by", "By"], ["projects/filter", "list_filter", "team", "Team"]], {
    Owner: ({ context }: { context: { entity: object } }) => <b>{JSON.stringify(context.entity)}</b>, By: button("demo/by", "ada"), Team: button("demo/team", "web"), hand: (context: { entity: object }) => void heard.push(context.entity),
  });
  const all = [trigger("t1", { attributes: { "demo/by": "ada" }, last_editor: ada, project_id: "P1" }), trigger("t2", { project_id: "P2", attributes: { "demo/by": "ada" }, suspension: { reason: "no", extension: "demo" } }), trigger("t3", { attributes: { "demo/by": "bob" } })];
  const projects = [{ ...PROJECTS[0], attributes: { "demo/team": "web" } }, PROJECTS[1]] as Project[];
  await open({ triggers: all, projects, ext: ext() });
  const names = () => [...document.querySelectorAll("[data-testid=trigger-name]")].map((el) => el.textContent).join();
  const steps: unknown[] = [[...document.querySelectorAll(".lp-deco")].map((el) => el.textContent), await menu("t1")];
  fireEvent.click(screen.getByRole("menuitem", { name: "Hand over" }));
  await settled();
  steps.push(heard, names());
  await press("By: any");
  steps.push(names());
  await press("Team: any");
  steps.push([names(), part("triggers-list-panel").filter((l) => /By|Team/.test(l))]);
  await triggers.emit({ type: "trigger_updated" });
  triggers.state.triggers = all.slice(1);
  await triggers.emit({ type: "trigger_deleted", trigger_id: "t1" });
  await settled();
  steps.push(part("triggers-list-panel").slice(-2));
  await press("Clear filters");
  steps.push(names());
  // Its mark is hidden on its own.
  cleanup();
  await open({ triggers: all, ext: ext(), elements: { "ext.demo:owner": false } });
  steps.push(document.querySelectorAll(".lp-deco b").length);
  expect(steps).toEqual([
    [
      "{\"kind\":\"trigger\",\"id\":\"t2\",\"name\":\"t2\",\"pipeline\":\"ship\",\"enabled\":true,\"attributes\":{\"demo/by\":\"ada\"},\"last_editor\":null,\"suspension\":{\"reason\":\"no\",\"extension\":\"demo\"}}",
      "{\"kind\":\"trigger\",\"id\":\"t1\",\"name\":\"t1\",\"pipeline\":\"ship\",\"enabled\":true,\"attributes\":{\"demo/by\":\"ada\"},\"last_editor\":{\"kind\":\"identified\",\"namespace\":\"iam\",\"id\":\"ada\"},\"suspension\":null}",
      "{\"kind\":\"trigger\",\"id\":\"t3\",\"name\":\"t3\",\"pipeline\":\"ship\",\"enabled\":true,\"attributes\":{\"demo/by\":\"bob\"},\"last_editor\":null,\"suspension\":null}",
    ],
    ["[<play> Run now]", "[<pencil> Edit]", "[<power> Disable]", "[<copy> Copy trigger id]", "---", "Demo", "[HHand over]", "---", "[<trash2> Delete]"],
    [{ "kind": "trigger", "id": "t1", "name": "t1", "pipeline": "ship", "enabled": true, "attributes": { "demo/by": "ada" }, "last_editor": { kind: "identified", namespace: "iam", id: "ada" }, "suspension": null }],
    "t2,t1,t3",
    "t2,t1",
    ["t1", ["[By: ada]", "Project [Team: web]"]],
    ["Project [Team: web]", "<funnel> No match [Clear filters]"],
    "t2,t3",
    0,
  ]);
});
