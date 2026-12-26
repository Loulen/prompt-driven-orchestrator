import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { clickBackdrop } from "../test/clickBackdrop";
import { later, settle, Status } from "../test/daemon";
import { expectRememberedAs, forgetModalFrames } from "../test/modalFrame";
import { absorbed, aroundEachStats, at, choose, COST, crumbs, hint, key, look, onClose, openRow, openStats, OVERVIEW, part, PERFORMANCE, press, rank, ranked, ranking, reads, sent, settled, stats, table, tab} from "../test/statsWindow";

/** Combining the rows of Stats that are one thing under several names, and taking them apart again (ADR-0077, ADR-0078). */
aroundEachStats();
forgetModalFrames();

const windowOpen = () => document.querySelector<HTMLElement>(".sx-dlg-backdrop [role=dialog]");
/** The window of the combined rows, but what every window has: its zoom, its size. */
const dialog = (titles = false) => (windowOpen() ? look(titles, windowOpen()!).filter((l) => !/Zoom (in|out)|Expand/.test(l)) : null);
const bar = () => screen.queryByRole("button", { name: /^Combine \(\d\)…/ })?.textContent ?? null;
/** Select a row of the ranking, or of the table, by its ring. */
const ring = async (name: string, nth = 0, init: MouseEventInit = {}) => (fireEvent.click(screen.getAllByRole("checkbox", { name: `Select ${name}` })[nth], init), settled());
const refusal = () => part("stats-absorption-refusal");
const choice = () => screen.getAllByRole("radio").map((el) => `${el.getAttribute("aria-checked") === "true" ? "on " : ""}${el.textContent}`);

it("rows are selected by their ring, Ctrl, Shift or Space; from two of them, they may be combined", async () => {
  await openStats();
  await tab("Sessions");
  const steps: unknown[] = [];
  const step = async (name: string, act: () => unknown) => (await act(), await settled(), steps.push([name, ranking(), bar(), crumbs()]));
  await step("the ring", () => ring("triage"));
  await step("Ctrl and a click", () => fireEvent.click(ranked("ship"), { ctrlKey: true }));
  await step("the same again", () => fireEvent.click(ranked("ship"), { metaKey: true }));
  await step("Shift, further down", () => fireEvent.click(ranked("ship", 1), { shiftKey: true }));
  await step("Escape", () => key({ key: "Escape" }, document.body));
  expect(onClose).not.toHaveBeenCalled();
  await step("Ctrl on the total", () => fireEvent.click(ranked("Total"), { ctrlKey: true }));
  const listbox = screen.getByRole("listbox");
  const keys = async (...all: string[]) => { for (const k of all) await key({ key: k }, listbox); };
  await step("Space on the total", () => keys("ArrowUp", "ArrowDown", " "));
  await step("Space two rows down", () => keys("ArrowDown", "ArrowDown", " "));
  await step("Space on the row that has the focus", async () => (act(() => ranked("ship").focus()), await keys(" ")));
  await step("Space there again", () => keys(" "));
  await step("and once more", () => keys(" "));
  await step("Clear selection", () => press("Clear selection"));
  await step("Space on the third again", () => keys("ArrowDown", " "));
  await step("Shift on the ring", () => ring("ship", 1, { shiftKey: true }));
  await step("a plain click", () => fireEvent.click(ranked("triage")));
  await step("Enter", () => keys("ArrowUp", "Enter"));
  await step("another key", () => keys("x"));
  await step("Backspace", () => keys("Backspace"));
  await step("another tab, and back", async () => (await tab("Cost"), await tab("Sessions")));
  expect(steps).toEqual([
    ["the ring", ["on Total", "ship 9", "* <check> triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Ctrl and a click", ["on Total", "* <check> ship 9", "* <check> triage 5", "ship 2"], "Combine (2)…", "[off <arrow-up> Up a level] Total"],
    ["the same again", ["on Total", "ship 9", "* <check> triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Shift, further down", ["on Total", "* <check> ship 9", "* <check> triage 5", "* <check> ship 2"], "Combine (3)…", "[off <arrow-up> Up a level] Total"],
    ["Escape", ["on Total", "ship 9", "triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Ctrl on the total", ["on Total", "ship 9", "triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Space on the total", ["on Total", "ship 9", "triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Space two rows down", ["on Total", "ship 9", "* <check> triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Space on the row that has the focus", ["on Total", "* <check> ship 9", "* <check> triage 5", "ship 2"], "Combine (2)…", "[off <arrow-up> Up a level] Total"],
    ["Space there again", ["on Total", "ship 9", "* <check> triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["and once more", ["on Total", "* <check> ship 9", "* <check> triage 5", "ship 2"], "Combine (2)…", "[off <arrow-up> Up a level] Total"],
    ["Clear selection", ["on Total", "ship 9", "triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Space on the third again", ["on Total", "ship 9", "* <check> triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
    ["Shift on the ring", ["on Total", "ship 9", "* <check> triage 5", "* <check> ship 2"], "Combine (2)…", "[off <arrow-up> Up a level] Total"],
    ["a plain click", ["Total", "ship 9", "* on <check> triage 5", "* <check> ship 2"], "Combine (2)…", "[<arrow-up> Up a level] [Total] / triage"],
    ["Enter", ["Total", "on ship 9", "* <check> triage 5", "* <check> ship 2"], "Combine (2)…", "[<arrow-up> Up a level] [Total] / ship"],
    ["another key", ["Total", "on ship 9", "* <check> triage 5", "* <check> ship 2"], "Combine (2)…", "[<arrow-up> Up a level] [Total] / ship"],
    ["Backspace", ["on Total", "ship 9", "* <check> triage 5", "* <check> ship 2"], "Combine (2)…", "[off <arrow-up> Up a level] Total"],
    ["another tab, and back", ["on Total", "ship 9", "triage 5", "ship 2"], null, "[off <arrow-up> Up a level] Total"],
  ]);
});

it("combining keeps one name, the one that ran last unless another is chosen; the figures are read again", async () => {
  await openStats();
  await tab("Sessions");
  for (const [name, nth] of [["ship", 0], ["triage", 0], ["ship", 1]] as const) await ring(name, nth);
  await key({ key: "ArrowDown" }, screen.getByRole("listbox"));
  await press(/^Combine \(3\)/);
  expect([dialog(true), bar(), screen.getByRole("radiogroup").getAttribute("aria-label")]).toEqual([
    [
      "<combine>",
      "Combine 3 pipelines‹Combine 3 pipelines›",
      "Stats will read them as one pipeline, in every tab.",
      "Keep the name of",
      "[on <check> ship‹ship› 9 executions · last run 2026-12-01 · same name, other version keeps its name] [triage‹triage› 5 executions · last run 2026-12-01] [ship‹ship› 2 executions · last run 2026-12-01 · same name, other version]",
      "triage, ship will be counted under ship. Nothing is rewritten: undo it any time from the combined icon on its row.‹Nothing is rewritten: undo it any time from the combined icon on its row.›",
      "[Cancel] [Combine]‹Combine (Enter)›",
    ],
    null,
    "Keep the name of",
  ]);
  const chosen = [];
  for (const k of ["ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp"]) {
    await key({ key: k }, document.body);
    chosen.push([k, screen.getAllByRole("radio").findIndex((el) => el.getAttribute("aria-checked") === "true"), screen.getByTestId("stats-combine-consequence").textContent!.split(".")[0]]);
  }
  fireEvent.click(screen.getAllByRole("radio")[0]);
  await settled();
  expect(chosen).toEqual([
    ["ArrowDown", 1, "ship, ship will be counted under triage"],
    ["ArrowDown", 2, "ship, triage will be counted under ship"],
    ["ArrowDown", 0, "triage, ship will be counted under ship"],
    ["ArrowUp", 2, "ship, triage will be counted under ship"],
  ]);
  // Any other key combines nothing.
  await key({ key: "Tab" }, document.body);
  expect(sent()).toEqual([]);
  // Refused by the daemon, it says why in the window.
  const read = reads().length;
  stats.on("POST /stats/absorptions", new Status(409, { error: "« ship » is already combined into itself" }));
  await press("Combine");
  const failed = [part("stats-absorption-error"), ranking().filter((l) => l.startsWith("*")).length, reads().length - read];
  const slow = later({ absorptions: [] });
  stats.on("POST /stats/absorptions", slow.answer);
  // The window hears the key before the list behind it, which would open a row.
  await key({ key: "Enter" }, screen.getByRole("listbox", { hidden: true }));
  await key({ key: "Enter" }, document.body);
  await key({ key: "Escape" }, document.body);
  const during = [dialog()!.at(-1), part("stats-absorption-error"), sent().length, look(false, document.querySelector(".sx-filt")!)[0]];
  const [, ship2] = OVERVIEW.sessions_by_pipeline;
  stats.state.overview = { ...OVERVIEW, sessions_by_pipeline: [{ ...ship2, absorbed: absorbed({ key: "ship1", name: "ship", runs: 1, executions: 2, last_run: at("07:00") }, { key: "triage", runs: 5 }) }] };
  stats.on("GET /stats/absorptions", { absorptions: [{ dimension: "pipeline", scope: "", absorbent: { key: "ship2", name: "ship" }, members: [] }] });
  const uncombined = () => screen.queryByRole("checkbox", { name: "uncombined" }) !== null;
  const chip = [uncombined()];
  slow.release();
  await settled();
  const after = [dialog(), bar(), ranking(), reads().length - read];
  // Something is combined now: « uncombined » is offered.
  chip.push(uncombined());
  expect(chip).toEqual([false, true]);
  await settle(1_600);
  expect([failed, during, sent().at(-1), after, ranking()]).toEqual([
    [["« ship » is already combined into itself"], 3, 0],
    ["[Cancel] [off Combine]", ["(no stats-absorption-error)"], 2, "[off <arrow-up> Up a level] <layers> Total [completed runs only]"],
    "POST /stats/absorptions {\"dimension\":\"pipeline\",\"absorbent\":{\"key\":\"ship2\",\"name\":\"ship\"},\"members\":[{\"key\":\"triage\",\"name\":\"triage\"},{\"key\":\"ship1\",\"name\":\"ship\"}]}",
    [null, null, ["on Total", "! ship <combine>2 9"], 1],
    ["on Total", "ship <combine>2 9"],
  ]);
});

it("the name proposed is that of a row which already combines others, then the last one that ran, then the busiest", async () => {
  const rows = OVERVIEW.sessions_by_pipeline;
  const proposed: Record<string, unknown> = {};
  const propose = async (name: string, over: object[]) => {
    await openStats({ overview: { ...OVERVIEW, sessions_by_pipeline: rows.map((row, i) => ({ ...row, last_run: at("07:00"), ...over[i] })) } });
    await tab("Sessions");
    for (const [n, nth] of [["ship", 0], ["triage", 0], ["ship", 1]] as const) await ring(n, nth);
    await press(/^Combine \(3\)/);
    proposed[name] = [choice(), screen.getByTestId("stats-combine-consequence").textContent];
  };
  await propose("one combines others", [{}, {}, { absorbed: absorbed({ key: "old" }) }]);
  await propose("one ran last", [{}, {}, { last_run: at("07:01") }]);
  await propose("all ran at once", [{}, {}, {}]);
  await propose("one never ran in the period", [{ last_run: undefined, runs: undefined }, { last_run: undefined, executions: 1 }, { last_run: undefined, executions: 1 }]);
  expect(proposed).toEqual({
    "one combines others": [
      [
        "ship9 executions · last run 2026-12-01 · same name, other version",
        "on triage5 executions · last run 2026-12-01 · already combines 1keeps its name",
        "ship2 executions · last run 2026-12-01 · same name, other version",
      ],
      "ship, ship will be counted under triage, together with the 1 pipeline already combined into it. Nothing is rewritten: undo it any time from the combined icon on its row.",
    ],
    "one ran last": [
      ["ship9 executions · last run 2026-12-01 · same name, other version", "on triage5 executions · last run 2026-12-01keeps its name", "ship2 executions · last run 2026-12-01 · same name, other version"],
      "ship, ship will be counted under triage. Nothing is rewritten: undo it any time from the combined icon on its row.",
    ],
    "all ran at once": [
      ["on ship9 executions · last run 2026-12-01 · same name, other versionkeeps its name", "triage5 executions · last run 2026-12-01", "ship2 executions · last run 2026-12-01 · same name, other version"],
      "triage, ship will be counted under ship. Nothing is rewritten: undo it any time from the combined icon on its row.",
    ],
    "one never ran in the period": [
      ["on ship2 executions · no run in this period · same name, other versionkeeps its name", "triage1 execution · no run in this period", "ship1 execution · no run in this period · same name, other version"],
      "triage, ship will be counted under ship. Nothing is rewritten: undo it any time from the combined icon on its row.",
    ],
  });
  // Two rows of one name.
  await press("Cancel");
  await ring("triage");
  await press(/^Combine \(2\)/);
  expect(screen.getByTestId("stats-combine-consequence").textContent).toMatch(/^The other version will be counted under ship\./);
  clickBackdrop(document.querySelector(".sx-dlg-backdrop")!);
  await settled();
  expect([dialog(), bar()]).toEqual([null, "Combine (2)…"]);
  // Escape closes the window, and only then lets the rows go.
  await press(/^Combine \(2\)/);
  const escaped = [dialog() !== null];
  for (const left of [null, null]) {
    await key({ key: "Escape" }, document.body);
    escaped.push(dialog() !== left, bar() !== null);
  }
  expect([escaped, onClose.mock.calls.length]).toEqual([[true, false, true, false, false], 0]);
  // Several already combined, then three rows of one name.
  await propose("one combines two others", [{}, {}, { absorbed: absorbed({ key: "old" }, { key: "older" }) }]);
  expect((proposed["one combines two others"] as string[])[1]).toMatch(/^ship, ship will be counted under triage, together with the 2 pipelines already combined into it\./);
  await openStats({ overview: { ...OVERVIEW, sessions_by_pipeline: rows.map((row) => ({ ...row, name: "ship" })) } });
  await tab("Sessions");
  for (const nth of [0, 1, 2]) await ring("ship", nth);
  await press(/^Combine \(3\)/);
  expect(screen.getByTestId("stats-combine-consequence").textContent).toMatch(/^The other versions will be counted under ship\./);
});

const MEMBERS = absorbed({ key: "ship1", name: "ship", runs: 1, executions: 2, last_run: at("07:00") }, { key: "old-ship", runs: 3, executions: 4 });
const list = (...keys: string[]) => ({ absorptions: keys.length ? [{ dimension: "pipeline", scope: "", absorbent: { key: "ship2", name: "ship" }, members: keys.map((key) => ({ key, name: key, origin: "", created_at: at("08:00") })) }] : [] });
it("a row that combines others shows how many, and lists them; each may be taken out, the last one closes the list", async () => {
  const rows = OVERVIEW.sessions_by_pipeline;
  await openStats({ overview: { ...OVERVIEW, sessions_by_pipeline: [{ ...rows[1], absorbed: MEMBERS }, rows[2]] } });
  await tab("Sessions");
  const icons = () => screen.queryAllByRole("button", { name: /^Combined with/ }).map((el) => `${el.textContent} ${el.getAttribute("aria-label")} ${el.closest("table") ? "table" : "ranking"}`);
  expect([icons(), ranking(), table()]).toEqual([
    ["2 Combined with 2 other pipelines ranking", "2 Combined with 2 other pipelines table"],
    ["on Total", "ship <combine>2 9", "triage 5"],
    ["[Name] | [Total <arrow-down>] | [claude] | [pi]", "ship <combine>2 | 9 | 6 | 3", "triage | 5 | 5 | —"],
  ]);
  fireEvent.click(screen.getAllByRole("button", { name: /^Combined with/ })[1]);
  await settled();
  expect([dialog(true), crumbs()]).toEqual([
    [
      "<combine>",
      "ship",
      "Counts the runs of 2 other pipelines too.",
      "ship‹ship› keeps its name",
      "ship‹ship› 2 executions · last run 2026-12-01 [<x> Uncombine ship]‹Uncombine ship›",
      "old-ship‹old-ship› 4 executions · no run in this period [<x> Uncombine old-ship]‹Uncombine old-ship›",
      "[Close]",
    ],
    "[off <arrow-up> Up a level] Total",
  ]);
  // The same from the list, which stays where it is.
  await key({ key: "Escape" }, document.body);
  fireEvent.click(screen.getAllByRole("button", { name: /^Combined with/ })[0]);
  await settled();
  expect([dialog()!.slice(0, 2), crumbs()]).toEqual([["<combine>", "ship"], "[off <arrow-up> Up a level] Total"]);
  const read = reads().length;
  stats.on("DELETE /stats/absorptions/member", new Status(500, { error: "down" }));
  await press("Uncombine old-ship");
  const steps: unknown[] = [[part("stats-absorption-error"), dialog()!.length]];
  const slow = later(list("ship1"));
  stats.on("DELETE /stats/absorptions/member", slow.answer);
  await press("Uncombine old-ship");
  await key({ key: "Escape" }, document.body);
  steps.push([screen.getAllByRole("button", { name: /^Uncombine/ }).map((el) => (el as HTMLButtonElement).disabled), part("stats-absorption-error")]);
  slow.release();
  await settled();
  steps.push([dialog(), reads().length - read]);
  stats.on("DELETE /stats/absorptions/member", list());
  await press("Uncombine ship");
  steps.push([dialog(), reads().length - read, sent()]);
  // Opened again, it lists what the daemon holds now.
  fireEvent.click(screen.getAllByRole("button", { name: /^Combined with 2/ })[0]);
  await settled();
  steps.push(dialog()!.length);
  fireEvent.click(screen.getAllByRole("button", { name: "Close" }).at(-1)!);
  await settled();
  steps.push([dialog(), onClose.mock.calls.length]);
  // A press beside it closes it, not a selection of its text let go there.
  fireEvent.click(screen.getAllByRole("button", { name: /^Combined with 2/ })[0]);
  await settled();
  const beside = screen.getByTestId("stats-members-modal-backdrop");
  fireEvent.pointerDown(within(windowOpen()!).getByText(/^Counts the runs/));
  fireEvent.pointerUp(beside);
  fireEvent.click(beside);
  await settled();
  steps.push(dialog()?.length);
  expectRememberedAs(screen.getByTestId("stats-members-modal"), "stats-members-modal");
  clickBackdrop(beside);
  await settled();
  steps.push([dialog(), onClose.mock.calls.length]);
  expect(steps).toEqual([
    [["down"], 8],
    [[true, true], ["(no stats-absorption-error)"]],
    [["<combine>", "ship", "Counts the runs of 1 other pipeline too.", "ship keeps its name", "ship 2 executions · last run 2026-12-01 [<x> Uncombine ship]", "[Close]"], 1],
    [
      null,
      2,
      ["DELETE /stats/absorptions/member?dimension=pipeline&member=old-ship", "DELETE /stats/absorptions/member?dimension=pipeline&member=old-ship", "DELETE /stats/absorptions/member?dimension=pipeline&member=ship1"],
    ],
    7,
    [null, 0],
    7,
    [null, 0],
  ]);
  // With one other, it says so in the singular.
  const [, first] = OVERVIEW.sessions_by_pipeline;
  await openStats({ overview: { ...OVERVIEW, sessions_by_pipeline: [{ ...first, absorbed: absorbed({ key: "old-ship" }) }] } });
  await tab("Sessions");
  expect(screen.getAllByRole("button", { name: /^Combined with/ }).map((el) => el.getAttribute("aria-label"))).toEqual(["Combined with 1 other pipeline", "Combined with 1 other pipeline"]);
});

it("who may not combine or take apart reads why on the buttons", async () => {
  const rows = OVERVIEW.sessions_by_pipeline;
  await openStats({ overview: { ...OVERVIEW, sessions_by_pipeline: [{ ...rows[1], absorbed: MEMBERS }, rows[2]] }, denied: { "stats_absorption create": "Only an administrator combines.", "stats_absorption delete": "Only an administrator takes apart." } });
  await tab("Sessions");
  await ring("ship");
  await ring("triage");
  await settled();
  const combine = screen.getByRole("button", { name: /^Combine \(2\)/ });
  fireEvent.click(combine);
  await settled();
  const said = [stats.asked(/authorize/).at(-1), look().at(-1), await hint(combine), dialog()];
  await key({ key: "Escape" }, document.body);
  fireEvent.click(screen.getAllByRole("button", { name: /^Combined with/ })[0]);
  await settled();
  await settled();
  const [remove] = screen.getAllByRole("button", { name: /^Uncombine/ });
  fireEvent.click(remove);
  await settled();
  expect([said, stats.asked(/authorize/).at(-1), remove.getAttribute("aria-disabled"), await hint(remove), sent()]).toEqual([
    ["POST /authorize {\"operations\":[{\"resource\":\"stats_absorption\",\"verb\":\"create\"}]}", "2 selected [off <combine>Combine (2)…] [<x> Clear selection]", ["Combine (2)…Only an administrator combines."], null],
    "POST /authorize {\"operations\":[{\"resource\":\"stats_absorption\",\"verb\":\"delete\",\"target\":\"ship1\"},{\"resource\":\"stats_absorption\",\"verb\":\"delete\",\"target\":\"old-ship\"}]}",
    "true",
    ["Uncombine shipOnly an administrator takes apart."],
    [],
  ]);
});

it("nodes combine within their Pipeline alone; another level, or another Pipeline, is refused where one can see it", async () => {
  await openStats();
  await tab("Sessions");
  const steps: unknown[] = [];
  await rank("ship");
  await ring("build");
  await ring("review");
  steps.push([table(), bar()]);
  await press(/^Combine \(2\)/);
  steps.push(dialog()!.slice(1, 5));
  await press("Combine");
  steps.push(sent().at(-1), table());
  await settle(1_600);
  await ring("build");
  fireEvent.click(ranked("triage"), { ctrlKey: true });
  await settled();
  steps.push([refusal(), bar(), ranking().filter((l) => l.startsWith("*")).length]);
  await settle(3_500);
  steps.push(refusal());
  await openStats({ overview: { ...OVERVIEW, sessions_by_pipeline: OVERVIEW.sessions_by_pipeline.map((row) => (row.id === "triage" ? { ...row, nodes: OVERVIEW.sessions_by_pipeline[1].nodes.map((n) => ({ ...n, id: `t-${n.id}` })) } : row)) } });
  await tab("Sessions");
  await rank("ship");
  await ring("build");
  await rank("triage");
  await ring("review");
  steps.push(refusal());
  await key({ key: "Escape" }, document.body);
  await ring("review");
  await ring("build");
  steps.push([refusal(), bar()]);
  // On a row of the table: Ctrl, Shift, Space; a plain click does nothing.
  await key({ key: "Escape" }, document.body);
  const row = (name: string) => within(screen.getByRole("table")).getByText(name).closest("tr")!;
  const selected = async (act: () => unknown) => (await act(), await settled(), table().filter((l) => l.startsWith("*")).map((l) => l.split(" | ")[0]));
  steps.push([
    await selected(() => fireEvent.click(row("build"))),
    await selected(() => fireEvent.click(row("build"), { ctrlKey: true })),
    await selected(() => fireEvent.click(row("review"), { shiftKey: true })),
    await selected(() => key({ key: " " }, row("review"))),
    await selected(() => key({ key: " " }, within(row("build")).getByRole("checkbox"))),
    await selected(() => key({ key: "x" }, row("build"))),
  ]);
  expect(steps).toEqual([
    [["[Name] | [Total <arrow-down>] | [claude] | [pi]", "* <check> build | 6 | 6 | —", "* <check> review | 3 | — | 3"], "Combine (2)…"],
    ["Combine 2 nodes", "Stats will read them as one node of ship, in every tab.", "Keep the name of", "[build 6 executions · last run 2026-12-01] [on <check> review 3 executions · last run 2026-12-01 keeps its name]"],
    "POST /stats/absorptions {\"dimension\":\"node\",\"scope\":\"ship2\",\"scope_name\":\"ship\",\"absorbent\":{\"key\":\"review\",\"name\":\"review\",\"scope\":\"ship2\"},\"members\":[{\"key\":\"build\",\"name\":\"build\",\"scope\":\"ship2\"}]}",
    ["[Name] | [Total <arrow-down>] | [claude] | [pi]", "build | 6 | 6 | —", "! review | 3 | — | 3"],
    [["Nodes and pipelines can't be combined together. Clear the selection first."], null, 0],
    ["(no stats-absorption-refusal)"],
    ["Nodes of ship and nodes of triage can't be combined: only nodes of one pipeline combine."],
    [["(no stats-absorption-refusal)"], "Combine (2)…"],
    [[], ["* <check> build"], ["* <check> build", "* <check> review"], ["* <check> build"], ["* <check> build"], ["* <check> build"]],
  ]);
});

it("Cost and Performance combine Pipelines, nodes, models, efforts and the couples of one node, never what is none of them", async () => {
  await openStats();
  const steps: Record<string, unknown> = {};
  const rings = () => screen.queryAllByRole("checkbox", { name: /^Select/ }).map((el) => el.getAttribute("aria-label")!.replace("Select ", ""));
  const combine = async (name: string, ...rows: [string, number?][]) => {
    for (const [row, nth] of rows) await ring(row, nth);
    await press(/^Combine \(2\)/);
    const [window, read] = [dialog()!, reads().length];
    await press("Combine");
    steps[name] = [window.slice(1, 6), sent().at(-1)!.replace("POST /stats/absorptions ", ""), reads().slice(read).map((r) => r.replace(/from=[^&]*&to=[^&]*&?/, ""))];
  };
  for (const name of ["Cost", "Performance"]) {
    await tab(name);
    steps[`${name}, all`] = rings();
    await combine(`${name}, Pipelines`, ["ship"], ["triage"]);
    await rank("ship");
    steps[`${name}, in ship`] = rings();
    await combine(`${name}, nodes`, ["build"], ["review"]);
    await press("Expand build models");
    steps[`${name}, models of build`] = rings();
    await combine(`${name}, couples`, ["claude-opus-5 · not set"], ["claude-opus-5 · high"]);
    await choose(`${name} grouping`, "By model");
    steps[`${name}, by model`] = rings();
    await combine(`${name}, models`, ["gpt-5.2"], ["claude-opus-5"]);
    await rank("claude-opus-5");
    steps[`${name}, efforts`] = rings();
    await combine(`${name}, efforts of a model`, ["not set"], ["high"]);
    await openRow("high");
    steps[`${name}, Pipelines of an effort`] = rings();
    await openRow("ship");
    steps[`${name}, nodes of a model`] = rings();
  }
  await choose("Performance grouping", "By pipeline");
  await rank("Infrastructure");
  steps["Performance, infrastructure"] = rings();
  await tab("Cost");
  await choose("Cost grouping", "By pipeline");
  await rank("ship");
  await press("Expand Infrastructure models");
  steps["Cost, models of the infrastructure"] = rings();
  expect(steps).toEqual({
    "Cost, all": ["ship", "triage", "ship"],
    "Cost, Pipelines": [
      [
        "Combine 2 pipelines",
        "Stats will read them as one pipeline, in every tab.",
        "Keep the name of",
        "[on <check> ship 4 runs · last run 2026-12-01 keeps its name] [triage 5 runs · last run 2026-12-01]",
        "triage will be counted under ship. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"pipeline\",\"absorbent\":{\"key\":\"ship2\",\"name\":\"ship\"},\"members\":[{\"key\":\"triage\",\"name\":\"triage\"}]}",
      ["overview?bucket=day", "cost?bucket=day"],
    ],
    "Cost, in ship": ["ship", "triage", "ship", "build", "review"],
    "Cost, nodes": [
      [
        "Combine 2 nodes",
        "Stats will read them as one node of ship, in every tab.",
        "Keep the name of",
        "[build 4 runs · last run 2026-12-01] [on <check> review 3 runs · last run 2026-12-01 keeps its name]",
        "build will be counted under review. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"node\",\"scope\":\"ship2\",\"scope_name\":\"ship\",\"absorbent\":{\"key\":\"review\",\"name\":\"review\",\"scope\":\"ship2\"},\"members\":[{\"key\":\"build\",\"name\":\"build\",\"scope\":\"ship2\"}]}",
      ["overview?bucket=day", "cost?bucket=day"],
    ],
    "Cost, models of build": ["ship", "triage", "ship", "build", "claude-opus-5 · high", "claude-opus-5 · not set", "review"],
    "Cost, couples": [
      [
        "Combine 2 couples",
        "Stats will read them as one couple of build (ship) only, in Cost and Performance.",
        "Keep the name of",
        "[claude-opus-5 · not set 1 run · last run 2026-12-01] [on <check> claude-opus-5 · high 3 runs · last run 2026-12-01 keeps its name]",
        "claude-opus-5 · not set will be counted under claude-opus-5 · high. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"couple\",\"scope\":\"[\\\"ship2\\\",\\\"build\\\"]\",\"scope_name\":\"build (ship)\",\"absorbent\":{\"key\":\"[\\\"claude-opus-5\\\",\\\"high\\\"]\",\"name\":\"claude-opus-5 · high\",\"scope\":\"[\\\"ship2\\\",\\\"build\\\"]\"},\"members\":[{\"key\":\"[\\\"claude-opus-5\\\",null]\",\"name\":\"claude-opus-5 · not set\",\"scope\":\"[\\\"ship2\\\",\\\"build\\\"]\"}]}",
      ["overview?bucket=day", "cost?bucket=day"],
    ],
    "Cost, by model": ["claude-opus-5", "gpt-5.2"],
    "Cost, models": [
      [
        "Combine 2 models",
        "Stats will read them as one model in Cost and Performance, the couples of every node included.",
        "Keep the name of",
        "[gpt-5.2 3 runs · last run 2026-12-01] [on <check> claude-opus-5 9 runs · last run 2026-12-01 keeps its name]",
        "gpt-5.2 will be counted under claude-opus-5. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"model\",\"absorbent\":{\"key\":\"claude-opus-5\",\"name\":\"claude-opus-5\"},\"members\":[{\"key\":\"gpt-5.2\",\"name\":\"gpt-5.2\"}]}",
      ["overview?bucket=day", "cost?bucket=day"],
    ],
    "Cost, efforts": ["claude-opus-5", "gpt-5.2", "high", "low", "not set"],
    "Cost, efforts of a model": [
      [
        "Combine 2 efforts",
        "Stats will read them as one effort of claude-opus-5, in Cost and Performance, the couples of every node included.",
        "Keep the name of",
        "[not set 4 runs · last run 2026-12-01] [on <check> high 3 runs · last run 2026-12-01 keeps its name]",
        "not set will be counted under high. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"effort\",\"scope\":\"claude-opus-5\",\"scope_name\":\"claude-opus-5\",\"absorbent\":{\"key\":\"high\",\"name\":\"high\",\"scope\":\"claude-opus-5\"},\"members\":[{\"key\":\"\",\"name\":\"not set\",\"scope\":\"claude-opus-5\"}]}",
      ["overview?bucket=day", "cost?bucket=day"],
    ],
    "Cost, Pipelines of an effort": ["claude-opus-5", "gpt-5.2"],
    "Cost, nodes of a model": ["claude-opus-5", "gpt-5.2", "build"],
    "Performance, all": ["ship", "ship", "triage"],
    "Performance, Pipelines": [
      [
        "Combine 2 pipelines",
        "Stats will read them as one pipeline, in every tab.",
        "Keep the name of",
        "[on <check> ship 4 runs · last run 2026-12-01 keeps its name] [triage 5 runs · last run 2026-12-01]",
        "triage will be counted under ship. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"pipeline\",\"absorbent\":{\"key\":\"ship2\",\"name\":\"ship\"},\"members\":[{\"key\":\"triage\",\"name\":\"triage\"}]}",
      ["overview?bucket=day", "performance?completed_only=true"],
    ],
    "Performance, in ship": ["ship", "ship", "triage", "build", "review"],
    "Performance, nodes": [
      [
        "Combine 2 nodes",
        "Stats will read them as one node of ship, in every tab.",
        "Keep the name of",
        "[build 4 runs · last run 2026-12-01] [on <check> review 3 runs · last run 2026-12-01 keeps its name]",
        "build will be counted under review. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"node\",\"scope\":\"ship2\",\"scope_name\":\"ship\",\"absorbent\":{\"key\":\"review\",\"name\":\"review\",\"scope\":\"ship2\"},\"members\":[{\"key\":\"build\",\"name\":\"build\",\"scope\":\"ship2\"}]}",
      ["overview?bucket=day", "performance?completed_only=true"],
    ],
    "Performance, models of build": ["ship", "ship", "triage", "build", "claude-opus-5 · high", "claude-opus-5 · not set", "review"],
    "Performance, couples": [
      [
        "Combine 2 couples",
        "Stats will read them as one couple of build (ship) only, in Cost and Performance.",
        "Keep the name of",
        "[claude-opus-5 · not set 1 run · last run 2026-12-01] [on <check> claude-opus-5 · high 3 runs · last run 2026-12-01 keeps its name]",
        "claude-opus-5 · not set will be counted under claude-opus-5 · high. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"couple\",\"scope\":\"[\\\"ship2\\\",\\\"build\\\"]\",\"scope_name\":\"build (ship)\",\"absorbent\":{\"key\":\"[\\\"claude-opus-5\\\",\\\"high\\\"]\",\"name\":\"claude-opus-5 · high\",\"scope\":\"[\\\"ship2\\\",\\\"build\\\"]\"},\"members\":[{\"key\":\"[\\\"claude-opus-5\\\",null]\",\"name\":\"claude-opus-5 · not set\",\"scope\":\"[\\\"ship2\\\",\\\"build\\\"]\"}]}",
      ["overview?bucket=day", "performance?completed_only=true"],
    ],
    "Performance, by model": ["claude-opus-5", "gpt-5.2"],
    "Performance, models": [
      [
        "Combine 2 models",
        "Stats will read them as one model in Cost and Performance, the couples of every node included.",
        "Keep the name of",
        "[gpt-5.2 3 runs · last run 2026-12-01] [on <check> claude-opus-5 9 runs · last run 2026-12-01 keeps its name]",
        "gpt-5.2 will be counted under claude-opus-5. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"model\",\"absorbent\":{\"key\":\"claude-opus-5\",\"name\":\"claude-opus-5\"},\"members\":[{\"key\":\"gpt-5.2\",\"name\":\"gpt-5.2\"}]}",
      ["overview?bucket=day", "performance?completed_only=true"],
    ],
    "Performance, efforts": ["claude-opus-5", "gpt-5.2", "high", "not set"],
    "Performance, efforts of a model": [
      [
        "Combine 2 efforts",
        "Stats will read them as one effort of claude-opus-5, in Cost and Performance, the couples of every node included.",
        "Keep the name of",
        "[not set 5 runs · last run 2026-12-01] [on <check> high 3 runs · last run 2026-12-01 keeps its name]",
        "not set will be counted under high. Nothing is rewritten: undo it any time from the combined icon on its row.",
      ],
      "{\"dimension\":\"effort\",\"scope\":\"claude-opus-5\",\"scope_name\":\"claude-opus-5\",\"absorbent\":{\"key\":\"high\",\"name\":\"high\",\"scope\":\"claude-opus-5\"},\"members\":[{\"key\":\"\",\"name\":\"not set\",\"scope\":\"claude-opus-5\"}]}",
      ["overview?bucket=day", "performance?completed_only=true"],
    ],
    "Performance, Pipelines of an effort": ["claude-opus-5", "gpt-5.2"],
    "Performance, nodes of a model": ["claude-opus-5", "gpt-5.2", "build"],
    "Performance, infrastructure": ["ship", "ship", "triage"],
    "Cost, models of the infrastructure": ["ship", "triage", "ship", "build", "review"],
  });
});

it("a couple combined through its model says so, and leads to the model, where it is taken apart", async () => {
  const everywhere = absorbed({ key: "k", name: "claude-opus-4 · high", runs: 2, last_run: at("05:00") });
  const local = absorbed({ key: "l", name: "gpt-x · low", runs: 1, provenance: "requested", scopes: ["a", "b"] }, { key: "m", name: "gpt-y · low", runs: 1, provenance: "mixed", scopes: ["a"] });
  const [ship, ...rest] = COST.by_pipeline;
  const cost = { ...COST, by_pipeline: [{ ...ship, nodes: ship.nodes.map((node) => (node.id === "build" ? { ...node, models: [{ ...node.models![0], global_absorbed: everywhere }, { ...node.models![1], absorbed: local }] } : node)) }, ...rest] };
  await openStats({ cost });
  await tab("Cost");
  await rank("ship");
  await press("Expand build models");
  const steps: unknown[] = [table().slice(2, 4)];
  expect(screen.getAllByRole("button", { name: /^Global absorption/ }).map((el) => el.getAttribute("aria-label"))).toEqual(["Global absorption: counts 1 other couple"]);
  await press(/^Global absorption/);
  steps.push(dialog(true));
  expect(within(windowOpen()!).getByText("Global absorption")).toBeInTheDocument();
  await press(/By model/);
  steps.push([dialog(), crumbs()]);
  await choose("Cost grouping", "By pipeline");
  await rank("ship");
  await press("Expand build models");
  await press(/^Combined with 2 other couples/);
  steps.push(dialog());
  await press("Uncombine gpt-x · low");
  steps.push([sent(), dialog()!.length]);
  await press("Uncombine gpt-y · low");
  steps.push([sent().length, dialog()]);
  const performance = { ...PERFORMANCE, by_pipeline: PERFORMANCE.by_pipeline.map((p) => ({ ...p, nodes: p.nodes.map((n) => ({ ...n, models: n.models?.map((m, i) => ({ ...m, global_absorbed: i ? [...everywhere, ...local] : everywhere })) })) })) };
  await openStats({ performance });
  await tab("Performance");
  await rank("ship");
  await press("Expand build models");
  // Each couple opens its own.
  const titles = [];
  const marks = screen.getAllByRole("button", { name: /^Global absorption/ }).map((el) => el.getAttribute("aria-label"));
  for (const nth of [1, 0]) {
    fireEvent.click(screen.getAllByRole("button", { name: /^Global absorption/ })[nth]);
    await settled();
    titles.push(dialog()!.slice(1, 3).join(": ").split(",")[0]);
    if (nth) await key({ key: "Escape" }, document.body);
  }
  expect([marks, titles]).toEqual([
    ["Global absorption: counts 1 other couple", "Global absorption: counts 3 other couples"],
    ["claude-opus-5 · not set: Counts the runs of 3 other couples too", "claude-opus-5 · high: Counts the runs of 1 other couple too"],
  ]);
  await press(/By model/);
  steps.push(crumbs());
  expect(steps).toEqual([
    ["claude-opus-5 · high ? <combine>1 | ~$5.00 [~$1.67 median] | ~$5.00 [~$1.67 median] | — | —", "claude-opus-5 · not set <combine>2 | ~$1.00 [~$1.00 median] | ~$1.00 [~$1.00 median] | — | —"],
    [
      "<combine>",
      "claude-opus-5 · high",
      "Counts the runs of 1 other couple too, because models or efforts are combined on the « By model » axis. It applies to every node, and is undone there, not here.",
      "claude-opus-5 · high‹claude-opus-5 · high› keeps its name",
      "claude-opus-4 · high‹claude-opus-4 · high› 2 runs · last run 2026-12-01",
      "[Open the « By model » axis]",
      "[Close]",
    ],
    [null, "[<arrow-up> Up a level] [Total] / claude-opus-5"],
    [
      "<combine>",
      "claude-opus-5 · not set",
      "Counts the runs of 2 other couples too.",
      "claude-opus-5 · not set keeps its name",
      "gpt-x · low 1 run · no run in this period · requested id [<x> Uncombine gpt-x · low]",
      "gpt-y · low 1 run · no run in this period · observed and requested [<x> Uncombine gpt-y · low]",
      "[Close]",
    ],
    [["DELETE /stats/absorptions/member?dimension=couple&scope=a&member=l", "DELETE /stats/absorptions/member?dimension=couple&scope=b&member=l"], 6],
    [3, null],
    "[<arrow-up> Up a level] [Total] / claude-opus-5",
  ]);
});

it("the rows of a table that combine others open the same window, in Cost and in Performance; an effort leaves every model that holds it", async () => {
  const [ship, ...rest] = COST.by_pipeline;
  const both = absorbed({ key: "", name: "not set", runs: 4, last_run: at("08:00"), scopes: ["claude-opus-5", "claude-opus-4"] });
  const combining = <T extends { id: string; efforts: { name: string }[] }>(models: T[]) => models.map((model) => ({ ...model, efforts: model.efforts.filter((e) => e.name !== "not set").map((e) => (e.name === "high" ? { ...e, absorbed: both } : e)) }));
  const cost = { ...COST, by_pipeline: [{ ...ship, absorbed: MEMBERS }, ...rest], by_model: combining(COST.by_model).map((m) => (m.id === "gpt-5.2" ? { ...m, absorbed: absorbed({ key: "gpt-5.1" }) } : m)) } as typeof COST;
  const overview = { ...OVERVIEW, sessions_by_pipeline: OVERVIEW.sessions_by_pipeline.map((p) => ({ ...p, nodes: p.nodes.map((n) => (n.id === "build" ? { ...n, absorbed: absorbed({ key: "make" }) } : n)) })) };
  const performance = { ...PERFORMANCE, by_model: combining(PERFORMANCE.by_model), by_pipeline: PERFORMANCE.by_pipeline.map((p) => ({ ...p, nodes: p.nodes.map((n) => (n.id === "build" ? { ...n, absorbed: absorbed({ key: "make" }) } : n)) })) } as typeof PERFORMANCE;
  await openStats({ overview, cost, performance });
  await tab("Cost");
  const marked = () => table().map((l) => l.split(" | ")[0]).filter((l) => l.includes("<combine>"));
  const openMembers = async () => (fireEvent.click(within(screen.getByRole("table")).getAllByRole("button", { name: /^Combined with/ })[0]), settled());
  /** What each mark of the ranking says is combined. */
  const named = () => [...screen.getByRole("listbox").querySelectorAll("[aria-label^=Combined]")].map((el) => el.getAttribute("aria-label"));
  const names = [named()];
  const steps: unknown[] = [marked()];
  await openMembers();
  steps.push(dialog());
  // By the cross of its bar, as by its button.
  const closes = screen.getAllByRole("button", { name: "Close" });
  expect(closes).toHaveLength(2);
  fireEvent.click(closes[0]);
  await settled();
  expect(dialog()).toBeNull();
  await choose("Cost grouping", "By model");
  steps.push(marked());
  names.push(named());
  await rank("claude-opus-5");
  steps.push(marked());
  names.push(named());
  await openMembers();
  steps.push(dialog());
  await press("Uncombine not set");
  steps.push([sent(), dialog()]);
  await tab("Performance");
  await rank("ship");
  steps.push(marked());
  await openMembers();
  steps.push(dialog());
  fireEvent.click(screen.getAllByRole("button", { name: "Close" }).at(-1)!);
  await settled();
  await choose("Performance grouping", "By model");
  await rank("claude-opus-5");
  steps.push(marked());
  await tab("Sessions");
  await rank("ship");
  steps.push(marked());
  expect(names).toEqual([["Combined with 2 other pipelines"], ["Combined with 1 other model"], ["Combined with 1 other model"]]);
  expect(steps).toEqual([
    ["ship <combine>2"],
    [
      "<combine>",
      "ship",
      "Counts the runs of 2 other pipelines too.",
      "ship keeps its name",
      "ship 1 run · last run 2026-12-01 [<x> Uncombine ship]",
      "old-ship 3 runs · no run in this period [<x> Uncombine old-ship]",
      "[Close]",
    ],
    ["[gpt-5.2 ? <combine>1]"],
    ["[high ?] <combine>1"],
    ["<combine>", "high", "Counts the runs of 1 other effort too.", "high keeps its name", "not set 4 runs · last run 2026-12-01 [<x> Uncombine not set]", "[Close]"],
    [["DELETE /stats/absorptions/member?dimension=effort&scope=claude-opus-5&member=", "DELETE /stats/absorptions/member?dimension=effort&scope=claude-opus-4&member="], null],
    ["[<chevron-right> Expand build models] [<chevron-right> Expand build subagents] build <combine>1 interactive"],
    ["<combine>", "build", "Counts the runs of 1 other node too.", "build keeps its name", "make 1 run · no run in this period [<x> Uncombine make]", "[Close]"],
    ["[high ?] <combine>1"],
    ["build <combine>1"],
  ]);
});

it("« uncombined », no row may be selected, at any level", async () => {
  await openStats({ absorptions: [{ dimension: "pipeline", scope: "", absorbent: { key: "ship2", name: "ship" }, members: [] }] });
  const rings = () => screen.queryAllByRole("checkbox", { name: /^Select/ }).length;
  const steps: unknown[] = [];
  await tab("Sessions");
  for (let i = 0; i < 2; i++) {
    const all = [rings()];
    await rank("ship");
    steps.push(["Sessions", [...all, rings()]]);
    await press("Up a level");
    fireEvent.click(screen.getByRole("checkbox", { name: "uncombined" }));
    await settled();
  }
  for (const name of ["Cost", "Performance"]) {
    await tab(name);
    const levels = async () => {
      const all = [rings()];
      await rank("ship");
      await press("Expand build models");
      all.push(rings());
      await choose(`${name} grouping`, "By model");
      all.push(rings());
      await rank("claude-opus-5");
      all.push(rings());
      for (const row of screen.getAllByRole("row").slice(1, 3)) fireEvent.click(row, { ctrlKey: true });
      await settled();
      all.push(bar() === null ? 0 : 1);
      await key({ key: "Escape" }, document.body);
      await choose(`${name} grouping`, "By pipeline");
      return all;
    };
    const before = await levels();
    fireEvent.click(screen.getByRole("checkbox", { name: "uncombined" }));
    await settled();
    steps.push([name, before, await levels()]);
    fireEvent.click(screen.getByRole("checkbox", { name: "uncombined" }));
    await settled();
  }
  expect(steps).toEqual([["Sessions", [3, 5]], ["Sessions", [0, 0]], ["Cost", [3, 7, 2, 5, 1], [0, 0, 0, 0, 0]], ["Performance", [3, 7, 2, 4, 1], [0, 0, 0, 0, 0]]]);
});
