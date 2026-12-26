import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PAGE_MODE_STORAGE_KEY } from "../lib/pageMode";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { daemon, openEditor, startEditor, stopEditor, store, tab, toasts } from "../test/editor";
import { hint } from "../test/hands";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../test/modalFrame";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step as ran } from "../test/runs";
import { at, click, control, look, press, settle, shown, tap, type } from "../test/steps";
import { clickBackdrop } from "../test/clickBackdrop";
import { Refusal, refuse } from "../test/workspaceDaemon";
import { useEditStore } from "./store/editStore";

/** The bar of open tabs: what each one shows, how it closes and moves, and what is saved from there. */

forgetModalFrames();
const seen: unknown[] = [];
beforeEach(() => (startEditor(), void (seen.length = 0)));
afterEach(stopEditor);

const doc = (name = "p", over = {}) => flow([node("a")], [], { name, ...over });
const change = async (edit: () => unknown, ms = 0) => {
  await act(async () => void (await edit()));
  await settle(ms);
};
/** `a`, `b` and `c` open in this order, `a` in front. */
async function three(options: Parameters<typeof openEditor>[1] = {}) {
  await openEditor({ a: doc("a"), b: doc("b"), c: doc("c") }, options);
  for (const id of ["b", "c", "a"]) await change(() => store().openPipeline(id), 100);
}
const ids = () => store().openTabs.map((t) => t.id);
const button = (id: string) => at(`tab-title-${id}`).closest("button")!;
const patch = (id: string, over: object) => useEditStore.setState((s) => ({ openTabs: s.openTabs.map((t) => (t.id === id ? { ...t, ...over } : t)) }));
/** Changes that no shared draft holds: the tab loses them when it closes. */
const unsaved = (...lost: string[]) => change(() => lost.forEach((id) => patch(id, { dirty: true, draft: undefined })));
const dialog = () => look(screen.queryByRole("dialog") ?? "none");
const menu = async (id: string) => {
  fireEvent.contextMenu(button(id), { clientX: 40, clientY: 8 });
  await settle();
};

it("shows a tab per document, with its state, and brings one to the front", async () => {
  const runs = [{ run_id: "r1", name: "Add a search", status: "running", stalled: true }, { run_id: "r2", name: "Fix it", status: "completed", stalled: true }] as RunListEntry[];
  await three({ runs: { r1: doc("source"), r2: doc("source") }, bar: { runs } });
  // A tab opens with nothing picked, whatever was on the one before.
  await change(() => store().setSelection({ kind: "node", id: "a" }));
  await change(() => store().openRunPipeline("r1"), 100);
  seen.push(store().selection.kind);
  await change(() => store().openPipelineVersion("a", 1), 100);
  await unsaved("b");
  await change(() => patch("c", { externalDirty: true }));
  const bar = () => look("tab-list", { roles: true });
  // A tab with a dot keeps it where the others have their cross.
  seen.push(bar(), [...document.querySelectorAll<HTMLElement>(".sh-tab__end[data-dirty] > .sh-tab__dot")].map((dot) => (dot.dataset.external ? "changed on disk" : "unsaved")));
  // The extension is quieter than the name.
  expect([...document.querySelectorAll(".sh-tab__ext")].map((quiet) => quiet.textContent)).toEqual([".yaml", ".yaml", ".yaml", ".yaml @ v1"]);
  // A Run that stalled, then ended, is over.
  await change(() => store().openRunPipeline("r2"), 100);
  expect(look(button("__run__r2"))).toEqual(["[on <circle-check: Completed> Fix it <x>‹Close›]‹Fix it›"]);
  await change(() => store().closeTab("__run__r2"));
  await click(button("b"));
  seen.push(store().activeTabId, bar());
  expect(seen).toEqual([
    "none",
    [
      "(Open documents) [<file-code-corner> a.yaml (Close a.yaml) <x>‹Close›]‹a.yaml› [<file-code-corner> b.yaml (Unsaved) (Close b.yaml) <x>‹Close›]‹b.yaml› [<file-code-corner> c.yaml (Changed on disk) (Close c.yaml) <x>‹Close›]‹c.yaml› [<hourglass: Stalled> Add a search (Close Add a search) <x>‹Close›]‹Add a search› [on <file-code-corner> a.yaml @ v1 (Close a.yaml @ v1) <x>‹Close›]‹a.yaml @ v1›",
    ],
    ["unsaved", "changed on disk"],
    "b",
    [
      "(Open documents) [<file-code-corner> a.yaml (Close a.yaml) <x>‹Close›]‹a.yaml› [on <file-code-corner> b.yaml (Unsaved) (Close b.yaml) <x>‹Close›]‹b.yaml› [<file-code-corner> c.yaml (Changed on disk) (Close c.yaml) <x>‹Close›]‹c.yaml› [<hourglass: Stalled> Add a search (Close Add a search) <x>‹Close›]‹Add a search› [<file-code-corner> a.yaml @ v1 (Close a.yaml @ v1) <x>‹Close›]‹a.yaml @ v1›",
    ],
  ]);
});

it("closes a tab on its cross or with the middle button, and asks when its work would be lost", async () => {
  await three();
  await change(() => store().openPipeline("b"), 100);
  await change(() => store().updateNode("a", { name: "Again" }), 200);
  await click(control("button", "Close b.yaml"));
  seen.push(["a change its shared draft holds", ids(), dialog()]);
  await unsaved("c");
  fireEvent(button("c"), new MouseEvent("auxclick", { bubbles: true, button: 1 }));
  await settle();
  seen.push(["lost", ids(), dialog()]);
  expectModalFrame(screen.getByRole("dialog"), "s");
  await press("Enter", {}, at("close-tabs-body"));
  seen.push(["Enter is not a yes", ids()]);
  await press("Escape", {}, at("close-tabs-body"));
  seen.push(["Escape", ids(), dialog()]);
  await click(control("button", "Close c.yaml"));
  clickBackdrop(at("close-tabs-backdrop"));
  await settle();
  seen.push(["beside", ids(), dialog()]);
  await click(control("button", "Close c.yaml"));
  await click("close-tabs-cancel");
  seen.push(["Cancel", ids(), dialog()]);
  // Of all the tabs, only those with something to lose are named.
  await menu("a");
  await click("tab-ctx-close-all");
  seen.push(["all of them", at("close-tabs-body").textContent]);
  await click("close-tabs-cancel");
  await click(control("button", "Close c.yaml"));
  await click("close-tabs-confirm");
  seen.push(["yes", ids(), dialog()]);
  expect(seen).toEqual([
    ["a change its shared draft holds", ["a", "c"], null],
    [
      "lost",
      ["a", "c"],
      [
        "Discard unsaved changes?‹Discard unsaved changes?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Loses its changes",
        "c.yaml‹c.yaml›",
        "[Cancel] [Close tab anyway]",
      ],
    ],
    ["Enter is not a yes", ["a", "c"]],
    ["Escape", ["a", "c"], null],
    ["beside", ["a", "c"], null],
    ["Cancel", ["a", "c"], null],
    ["all of them", "Loses its changesc.yaml"],
    ["yes", ["a"], null],
  ]);
});

it("closes several tabs from the menu of one, and names what would be lost", async () => {
  await three();
  await menu("b");
  seen.push(look("tab-context-menu"));
  await press("Escape", {}, document.body);
  seen.push(shown("tab-context-menu"));
  await menu("c");
  seen.push(look("tab-context-menu"));
  await click("tab-ctx-close-right");
  seen.push(ids());
  await click(document.querySelector(".fixed.inset-0")!);
  seen.push(shown("tab-context-menu"));
  await unsaved("a", "c");
  await change(() => patch("b", { dirty: true }));
  await change(() => patch("b", { draft: { ...store().openTabs[1].draft!, synced: false, status: "offline" } }));
  await menu("b");
  await click("tab-ctx-close-all");
  seen.push(shown("tab-context-menu"), dialog(), ids());
  await click("close-tabs-cancel");
  await menu("a");
  await click("tab-ctx-close-right");
  seen.push(dialog());
  await click("close-tabs-confirm");
  seen.push(ids());
  await menu("a");
  seen.push(look("tab-context-menu"));
  await click("tab-ctx-close-others");
  seen.push(ids());
  await click("tab-ctx-close");
  await click("close-tabs-confirm");
  seen.push(ids(), look("tabs"));
  expect(seen).toEqual([
    ["[Close]", "[Close others]", "[Close to the right]", "[Close all]"],
    false,
    ["[Close]", "[Close others]", "[off Close to the right]", "[Close all]"],
    ["a", "b", "c"],
    false,
    false,
    [
      "Discard unsaved changes?‹Discard unsaved changes?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "2 tabs lose their changes",
      "a.yaml‹a.yaml› c.yaml‹c.yaml›",
      "Its draft keeps the sent changes · unsent edits are lost",
      "b.yaml‹b.yaml›",
      "[Cancel] [Close tabs anyway]",
    ],
    ["a", "b", "c"],
    [
      "Discard unsaved changes?‹Discard unsaved changes?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Loses its changes",
      "c.yaml‹c.yaml›",
      "Its draft keeps the sent changes · unsent edits are lost",
      "b.yaml‹b.yaml›",
      "[Cancel] [Close tabs anyway]",
    ],
    ["a"],
    ["[Close]", "[off Close others]", "[off Close to the right]", "[off Close all]"],
    ["a"],
    [],
    [],
  ]);
});

it("closes at once the tabs that lose nothing", async () => {
  await three();
  await menu("b");
  await click("tab-ctx-close-others");
  seen.push(ids(), dialog());
  await change(() => store().openPipeline("a"), 100);
  await change(() => patch("b", { dirty: true, draft: { ...store().openTabs[0].draft!, synced: false } }));
  await click(control("button", "Close b.yaml"));
  seen.push(dialog());
  await click("close-tabs-confirm");
  await menu("a");
  await click("tab-ctx-close");
  seen.push(ids());
  expect(seen).toEqual([
    ["b"],
    null,
    [
      "Close tab?‹Close tab?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Its draft keeps the sent changes · unsent edits are lost",
      "b.yaml‹b.yaml›",
      "[Cancel] [Close tab]",
    ],
    [],
  ]);
});

it("moves a tab where the hand drops it", async () => {
  await three();
  vi.stubGlobal("DragEvent", class extends MouseEvent {});
  const over = (id: string, side: "before" | "after") => {
    const x = ids().indexOf(id) * 100;
    Object.defineProperty(button(id), "getBoundingClientRect", { configurable: true, value: () => DOMRect.fromRect({ x, y: 0, width: 100, height: 32 }) });
    return { dataTransfer: { setData: () => {}, effectAllowed: "", dropEffect: "" }, clientX: x + (side === "before" ? 10 : 90) };
  };
  const marks = () => ids().map((id) => [id, button(id).dataset.dragging && "held", button(id).dataset.drop].filter(Boolean).join(" "));
  const drag = async (id: string, onto: string, side: "before" | "after") => {
    fireEvent.dragStart(button(id), over(id, side));
    fireEvent.dragOver(button(onto), over(onto, side));
    seen.push(marks());
    fireEvent.drop(button(onto), over(onto, side));
    await settle();
    seen.push(marks());
  };
  await drag("a", "c", "after");
  await drag("a", "b", "before");
  await drag("b", "c", "before");
  await drag("c", "c", "after");
  fireEvent.dragStart(button("a"), over("a", "after"));
  fireEvent.dragOver(button("b"), over("b", "after"));
  fireEvent.dragLeave(button("b"));
  seen.push(marks());
  fireEvent.dragEnd(button("a"));
  await settle();
  seen.push(marks(), store().activeTabId);
  expect(seen).toEqual([
    ["a held", "b", "c after"],
    ["b", "c", "a"],
    ["b before", "c", "a held"],
    ["a", "b", "c"],
    ["a", "b held", "c before"],
    ["a", "b", "c"],
    ["a", "b", "c held"],
    ["a", "b", "c"],
    ["a held", "b", "c"],
    ["a", "b", "c"],
    "a",
  ]);
});

const save = () => look(document.querySelector(".sh-tabs__actions")!);

it("saves a draft as a new version, the old one kept apart or replaced", async () => {
  await openEditor({ p: { pipeline: doc(), prompts: {}, versions: [{ number: 7, title: "Add a loop", pipeline: doc(), prompts: {}, saved_at: "2026-12-01T10:00:00Z" }] as never } });
  await change(() => store().loadPipelines());
  seen.push(save());
  await change(() => store().updateNode("a", { name: "Again" }), 200);
  seen.push(save());
  await click("save-button");
  const body = () => look("save-version-modal")!.slice(2);
  const title = () => at("save-version-title-input") as HTMLInputElement;
  seen.push(look("save-version-modal"), [title().selectionStart, title().selectionEnd]);
  expect(document.activeElement).toBe(title());
  expectModalFrame(at("save-version-modal"), "s");
  await press("ArrowRight", {}, control("radio", /New version/));
  seen.push(body());
  await press("ArrowRight", {}, control("radio", /Keep v7/));
  seen.push(body(), title().disabled);
  await press("Escape", {}, title());
  seen.push(shown("save-version-modal"));
  await click("save-button");
  await click("save-version-cancel");
  seen.push([shown("save-version-modal"), daemon.sent()]);
  await click("save-button");
  await type(title(), "With a name");
  fireEvent.keyDown(title(), { key: "Enter" });
  fireEvent.keyDown(title(), { key: "Enter" });
  await settle(200);
  const put = () => daemon.sent(/PUT/).map((l) => JSON.parse(l.slice(l.indexOf("{"))).version);
  seen.push(put(), shown("save-version-modal"), toasts(), save());
  await settle(120_000);
  await change(() => store().updateNode("a", { name: "Once more" }), 200);
  seen.push(save());
  await press("s", { ctrlKey: true });
  await click(control("radio", /Keep v8/));
  await press("Enter", { ctrlKey: true }, title());
  await settle(200);
  seen.push(put(), toasts(), [...daemon.pipelines.keys()]);
  await change(() => store().updateNode("a", { name: "At last" }), 200);
  await click("save-button");
  const red = () => at("save-version-confirm").matches(".d-btn--danger");
  seen.push(red());
  await click(control("radio", /Replace v9/));
  seen.push(body(), red());
  await click("save-version-confirm");
  await settle(200);
  seen.push(put(), toasts());
  expect(seen).toEqual([
    ["<globe> All [<badge-check>Validate] [off <save>Save…]"],
    ["<globe> All [<badge-check>Validate] [<save>Save…]"],
    [
      "Save p‹Save p›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "[on New version v8] [Keep v7 apart] [Replace v7]",
      "Title {Version title: v8}",
      "v7 stays in Versions",
      "[Cancel] [<save>Save v8Ctrl ↵]‹Save v8 (Ctrl+Enter)›",
    ],
    [0, 2],
    [
      "[New version v8] [on Keep v7 apart] [Replace v7]",
      "Title {Version title: v8}",
      "v7 also kept as p (v7)‹p (v7)›",
      "[Cancel] [<save>Save v8, keep v7Ctrl ↵]‹Save v8, keep v7 (Ctrl+Enter)›",
    ],
    [
      "[New version v8] [Keep v7 apart] [on Replace v7]",
      "Title {off Version title: Add a loop}‹Replace keeps the title of v7›",
      "Overwrites v7 « Add a loop », same number‹Add a loop›",
      "[Cancel] [<save>Replace v7Ctrl ↵]‹Replace v7 (Ctrl+Enter)›",
    ],
    true,
    false,
    [false, []],
    [{ new_version: true, title: "With a name", keep_old: false }],
    false,
    ["<circle-check> Saved p v8‹Saved p v8› [<x> Dismiss]‹Dismiss›"],
    ["Saved just now <globe> All [<badge-check>Validate] [off <save>Save…]"],
    ["<globe> All [<badge-check>Validate] [<save>Save…]"],
    [{ new_version: true, keep_old: true }],
    ["<circle-check> Saved v9 · kept p (v8)‹Saved v9 · kept p (v8)› [<x> Dismiss]‹Dismiss›"],
    ["p", "p-v8"],
    false,
    [
      "[New version v10] [Keep v9 apart] [on Replace v9]",
      "Title {off Version title: v9}‹Replace keeps the title of v9›",
      "Overwrites v9, same number",
      "[Cancel] [<save>Replace v9Ctrl ↵]‹Replace v9 (Ctrl+Enter)›",
    ],
    true,
    [{ new_version: false, keep_old: false }],
    [
      "<circle-check> Saved v9 · kept p (v8)‹Saved v9 · kept p (v8)› [<x> Dismiss]‹Dismiss›",
      "<circle-check> Replaced p v9‹Replaced p v9› [<x> Dismiss]‹Dismiss›",
    ],
  ]);
});

it("names the version the daemon gave, and says nothing of a save that failed", async () => {
  await openEditor({ p: doc() });
  await change(() => store().loadPipelines());
  await change(() => store().updateNode("a", { name: "Again" }), 200);
  daemon.on("PUT /pipelines/p", { ok: true, id: "p", renamed: false, version: { number: 12, title: "v2" } });
  await click("save-button");
  await click("save-version-confirm");
  await settle(200);
  seen.push(toasts(), daemon.sent(/PUT/).map((l) => JSON.parse(l.slice(l.indexOf("{"))).version));
  daemon.on("PUT /pipelines/p", new Refusal(422, { message: "bad" }));
  await change(() => store().updateNode("a", { name: "Once more" }), 200);
  await settle(10_000);
  await click("save-button");
  await click("save-version-confirm");
  await settle(200);
  seen.push(toasts(), dialog());
  expect(seen).toEqual([
    ["<circle-check> Saved p v12‹Saved p v12› [<x> Dismiss]‹Dismiss›"],
    [{ new_version: true, keep_old: false }],
    ["<circle-alert> Saving pipeline failed: bad‹Saving pipeline failed: bad› [<x> Dismiss]‹Dismiss›"],
    ["<circle-x>", "Save failed‹Save failed›", "[100%] [<maximize2> Expand] [<x> Close]", "bad", "[Close] [View YAML]"],
  ]);
  // Without a shared draft there is no version to name: it saves at once.
  await act(async () => daemon.draft("p").tell({ type: "unavailable", message: "the file no longer reads" }));
  await settle(200);
  expect(at("save-button").textContent).toBe("Save");
});

it("follows the versions that come while its window is open, and says what became of its own", async () => {
  const version = (number: number) => ({ number, title: `v${number}`, pipeline: doc(), prompts: {}, saved_at: "2026-10-14T10:00:00Z" });
  await openEditor({ p: { pipeline: doc(), prompts: {}, versions: [version(8)] } });
  const comes = async (number: number) => {
    daemon.pipelines.get("p")!.versions!.unshift(version(number));
    await change(() => store().loadPipelines());
  };
  const title = () => at("save-version-title-input") as HTMLInputElement;
  const window = () => [title().value, title().selectionStart, title().selectionEnd, at("save-version-confirm").textContent];
  await change(() => store().loadPipelines());
  await change(() => store().updateNode("a", { name: "Again" }), 200);
  await click("save-button");
  seen.push(window());
  // Someone saved v9: the title nobody typed is the next one, still selected whole.
  await comes(9);
  seen.push(window());
  await type(title(), "Split prompt");
  await comes(10);
  seen.push([title().value, at("save-version-confirm").textContent]);
  // A write outside PDO, which nobody has noticed, is not replaced: it is v11 and the save v12. What it brought is left to save.
  daemon.outside("p", ["prompt of a"], (file) => (file.prompts.a = "Read."));
  await click(control("radio", /Replace v10/));
  await click("save-version-confirm");
  await settle(200);
  seen.push(daemon.sent(/PUT/).map((l) => JSON.parse(l.slice(l.indexOf("{"))).version), toasts(), store().openTabs.map((t) => [t.draft!.changes, t.dirty]));
  expect(seen).toEqual([
    ["v9", 0, 2, "Save v9Ctrl ↵"],
    ["v10", 0, 3, "Save v10Ctrl ↵"],
    ["Split prompt", "Save v11Ctrl ↵"],
    [{ new_version: false, keep_old: false }],
    ["<circle-check> Saved p v12‹Saved p v12› [<x> Dismiss]‹Dismiss›"],
    [[1, true]],
  ]);
});

const projects = [{ id: "a", name: "Alpha", members: ["/x"] }, { id: "b", name: "Bravo", members: ["/y", "/z"] }];
it("offers a pipeline to the Projects ticked, and keeps those the reader cannot see", async () => {
  const seed = (validation: object) => ({ p: { pipeline: doc(), prompts: {}, entry: { validation } as never } });
  await openEditor(seed({ kind: "projects", project_ids: ["a", "hidden"] }), { bar: { projects } });
  seen.push(shown("validate-button"));
  await change(() => store().loadPipelines());
  const badge = () => [look("toolbar-validation-indicator"), at("toolbar-validation-indicator").getAttribute("aria-label")];
  const verdict = () => [at("validate-projects-heading").textContent, at("validate-verdict").textContent];
  const box = (id: string) => click(`validate-project-${id}`);
  seen.push(badge(), await hint(at("toolbar-validation-indicator")));
  await click("validate-button");
  seen.push(look("validate-pipeline-modal"), verdict());
  expectModalFrame(at("validate-pipeline-modal"), "s");
  await click("validate-all");
  seen.push(["all, the ticked ones first", ...verdict()]);
  await box("a");
  seen.push(["none of them", ...verdict()]);
  await click("validate-all");
  await box("b");
  seen.push(["another one", ...verdict()]);
  daemon.on("PUT /pipelines/p/validation", refuse("no such project"));
  await click("validate-save");
  await settle(50);
  seen.push(at("validate-error").textContent);
  daemon.on("PUT /pipelines/p/validation", undefined);
  daemon.sent();
  await click("validate-save");
  await settle(100);
  seen.push(shown("validate-pipeline-modal"), daemon.sent(), badge());
  for (const [what, gestures] of [["every Project", ["validate-all"]], ["none", ["validate-all", "validate-project-b"]]] as const) {
    await click("validate-button");
    for (const gesture of gestures) await click(gesture);
    seen.push([what, ...verdict()]);
    await click("validate-save");
    await settle(100);
    seen.push(daemon.sent(), badge());
  }
  await click("validate-button");
  await click("validate-all");
  await press("Escape", {}, document.body);
  seen.push(shown("validate-pipeline-modal"));
  await click("validate-button");
  seen.push([(at("validate-all") as HTMLInputElement).checked, daemon.sent()]);
  await tap("validate-pipeline-backdrop");
  seen.push(shown("validate-pipeline-modal"));
  await click("validate-button");
  await click("validate-cancel");
  seen.push(shown("validate-pipeline-modal"));
  // One already offered to all, by a daemon that names no first ones.
  await stopEditor();
  startEditor();
  await openEditor(seed({ kind: "all" }), { bar: { projects } });
  await change(() => store().loadPipelines());
  await click("validate-button");
  seen.push(["all, none first", ...verdict()]);
  await stopEditor();
  startEditor();
  await openEditor(seed({ kind: "none" }), { bar: { projects: projects.slice(0, 1) } });
  await change(() => store().loadPipelines());
  await click("validate-button");
  seen.push(["one Project", shown("validate-project-a"), shown("validate-no-project")]);
  await stopEditor();
  startEditor();
  // Nobody left to offer it to, seen or not: a test pipeline, its mark in another colour.
  await openEditor(seed({ kind: "projects", project_ids: ["a"] }), { bar: { projects } });
  await change(() => store().loadPipelines());
  const mark = () => at("toolbar-validation-indicator").dataset.validation;
  seen.push(mark());
  await click("validate-button");
  await box("a");
  seen.push(verdict());
  await click("validate-save");
  await settle(100);
  seen.push(badge(), mark());
  expect(seen).toEqual([
    false,
    [["<folders> 1"], "Validated for: Alpha"],
    ["Validated for: Alpha"],
    [
      "Validate p‹Validate p›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Choose the projects whose New Run and Trigger forms offer this pipeline, or list it first.",
      "{} <globe> All projects (current and future)",
      "Only offered to",
      "{on } Alpha 1 repo",
      "{} Bravo 2 repos",
      "Offered to 2 projects.",
      "[Cancel] [Save validation]",
    ],
    ["Only offered to", "Offered to 2 projects."],
    ["all, the ticked ones first", "Listed first for · already offered to every project", "Offered to every project, listed first for Alpha, 1 hidden."],
    ["none of them", "Listed first for · already offered to every project", "Offered to every project, listed first for 1 hidden."],
    ["another one", "Only offered to", "Offered to 2 projects."],
    "no such project",
    false,
    [`PUT /pipelines/p/validation {"kind":"projects","project_ids":["b","hidden"]}`],
    [["<folders> 1"], "Validated for: Bravo"],
    ["every Project", "Listed first for · already offered to every project", "Offered to every project, listed first for Bravo, 1 hidden."],
    [`PUT /pipelines/p/validation {"kind":"all","project_ids":["b","hidden"]}`],
    [["<globe> All"], "Validated for all projects (current and future), listed first for: Bravo"],
    ["none", "Only offered to", "Offered to 1 project."],
    [`PUT /pipelines/p/validation {"kind":"projects","project_ids":["hidden"]}`],
    [["<flask-conical> 0"], "Test pipeline: not validated for any project"],
    false,
    [false, []],
    false,
    false,
    ["all, none first", "Listed first for · already offered to every project", "Offered to every project, including the ones created later."],
    ["one Project", true, false],
    "projects",
    ["Only offered to", "Nothing ticked: a test pipeline, offered only behind « Show test pipelines »."],
    [["<flask-conical> 0"], "Test pipeline: not validated for any project"],
    "none",
  ]);
});

it("saves a Run for itself, or makes its version everyone's after a warning", async () => {
  const run = runOf({ a: ran("running") });
  await openEditor({ source: doc("source") }, { runs: { r1: { pipeline: doc("source"), prompts: {}, run: { pipeline_id: "source" } } }, run });
  await change(() => store().loadPipelines());
  seen.push(["followed", save()]);
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  seen.push(["edited", save()]);
  await change(() => store().updateNode("a", { name: "Again" }), 200);
  await click("save-button");
  await settle(200);
  seen.push([daemon.sent().map((l) => l.split(" ").slice(0, 2).join(" ")), tab().dirty]);
  const preview = (over: object) => daemon.on("GET /runs/r1/pipeline/overwrite-preview", { pipeline_id: "source", pipeline_exists: true, modified_since_launch: false, triggers: [], ...over });
  const openModal = async () => {
    await click("save-menu");
    await click("save-menu-overwrite");
    await settle(100);
    return look("overwrite-default-modal");
  };
  await click("save-menu");
  seen.push(look(screen.getByRole("menu")));
  await press("Escape", {}, screen.getByRole("menu"));
  await settle(300);
  for (const over of [
    { modified_since_launch: true, triggers: [{ id: "t1", name: "Nightly", enabled: true }, { id: "t2", name: "Weekly", enabled: false }] },
    { modified_since_launch: null, triggers: [{ id: "t1", name: "Nightly", enabled: true }] },
    { pipeline_exists: false },
  ]) {
    preview(over);
    seen.push(await openModal());
    await click("overwrite-default-cancel");
  }
  daemon.on("GET /runs/r1/pipeline/overwrite-preview", refuse("the disk is gone", 500));
  seen.push(await openModal());
  await press("Escape", {}, document.body);
  preview({});
  await change(() => store().updateNode("a", { name: "Dirty" }), 200);
  seen.push(shown("overwrite-default-modal"), await openModal());
  expectModalFrame(at("overwrite-default-modal"), "m");
  expectRememberedAs(at("overwrite-default-modal"), "overwrite-default-pipeline");
  daemon.sent();
  daemon.on("POST /runs/r1/pipeline/overwrite-default", refuse("the default pipeline no longer exists"));
  await click("overwrite-default-confirm");
  await settle(200);
  seen.push(at("overwrite-default-error").textContent, daemon.sent().map((l) => l.split(" ").slice(0, 2).join(" ")));
  daemon.on("POST /runs/r1/pipeline/overwrite-default", undefined);
  await click("overwrite-default-confirm");
  await settle(200);
  seen.push(shown("overwrite-default-modal"), daemon.pipelines.get("source")!.pipeline.nodes[0].name);
  expect(seen).toEqual([
    ["followed", ["[<messages-square> Chat view]"]],
    ["edited", ["[off <save>Save for this run] [<chevron-down> More save options]", "[<messages-square> Chat view]"]],
    [["PUT /runs/r1/pipeline"], false],
    ["[Overwrite default pipeline…]"],
    [
      "Overwrite the default pipeline?‹Overwrite the default pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This run's version (graph and prompts) replaces source. All future runs will use it. Runs already started keep their own copy.",
      "2 triggers launch this pipeline and will use the new version:",
      "Nightly",
      "Weekly (disabled)",
      "<triangle-alert> The default pipeline was changed since this run was launched. Overwriting replaces those changes.",
      "[Cancel] [Overwrite default pipeline]",
    ],
    [
      "Overwrite the default pipeline?‹Overwrite the default pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This run's version (graph and prompts) replaces source. All future runs will use it. Runs already started keep their own copy.",
      "1 trigger launches this pipeline and will use the new version:",
      "Nightly",
      "There is no telling whether the default pipeline changed since this run was launched.",
      "[Cancel] [Overwrite default pipeline]",
    ],
    [
      "Overwrite the default pipeline?‹Overwrite the default pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This run's version (graph and prompts) replaces source. All future runs will use it. Runs already started keep their own copy.",
      "The default pipeline no longer exists (renamed or deleted): there is nothing to overwrite.",
      "[Cancel] [off Overwrite default pipeline]",
    ],
    [
      "Overwrite the default pipeline?‹Overwrite the default pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This run's version (graph and prompts) replaces source. All future runs will use it. Runs already started keep their own copy.",
      "Could not read what the overwrite would touch: the disk is gone",
      "[Cancel] [off Overwrite default pipeline]",
    ],
    false,
    [
      "Overwrite the default pipeline?‹Overwrite the default pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This run's version (graph and prompts) replaces source. All future runs will use it. Runs already started keep their own copy.",
      "No trigger launches this pipeline.",
      "Your unsaved changes are saved for this run first.",
      "[Cancel] [Overwrite default pipeline]",
    ],
    "the default pipeline no longer exists",
    ["PUT /runs/r1/pipeline", "POST /runs/r1/pipeline/overwrite-default"],
    false,
    "Dirty",
  ]);
});

it("switches the Run shown to its chat, and offers it on no other tab", async () => {
  await openEditor({ p: doc() }, { runs: { r1: doc("source"), r2: doc("other") }, run: runOf() });
  await click("run-chat-mode");
  seen.push(localStorage.getItem(PAGE_MODE_STORAGE_KEY));
  await change(() => store().openRunPipeline("r2"), 100);
  seen.push(shown("run-chat-mode"));
  await change(() => store().openPipeline("p"), 100);
  seen.push(shown("run-chat-mode"));
  await change(() => useEditStore.setState({ activeTabId: null }));
  seen.push(look("tabs"));
  expect(seen).toEqual(["chat", false, false, ["[<file-code-corner> source <x>‹Close›]‹source› [<file-code-corner> other <x>‹Close›]‹other› [<file-code-corner> p.yaml <x>‹Close›]‹p.yaml›"]]);
});

it("lists them all in a menu once they do not fit", async () => {
  vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(() => 5000);
  await three();
  await settle(100);
  await click("tab-overflow");
  seen.push(look(screen.getByRole("menu")));
  await click(control("menuitemcheckbox", /c\.yaml/));
  seen.push(store().activeTabId);
  const list = at("tab-list");
  fireEvent.wheel(list, { deltaY: 40 });
  seen.push(list.scrollLeft);
  expect(seen).toEqual([["[on <check> a.yaml] [b.yaml] [c.yaml]"], "c", 40]);
});

it("remembers the size of each of its windows apart", async () => {
  await openEditor({ p: doc() }, { bar: { projects } });
  await change(() => store().loadPipelines());
  await click("validate-button");
  expectRememberedAs(at("validate-pipeline-modal"), "validate-pipeline");
});
