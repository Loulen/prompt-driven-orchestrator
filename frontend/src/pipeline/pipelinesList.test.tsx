import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import Toaster from "../shared/ui/Toaster";
import { ELEMENTS_STORAGE_KEY } from "../lib/appearance";
import { resetAppearance } from "../hooks/useAppearance";
import { useSelectionStore } from "../stores/selectionStore";
import { SKILLS_CHANGED } from "../skill/store/useSkillBank";
import { startEditor, stopEditor, store, toasts } from "../test/editor";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../test/modalFrame";
import { flow, node } from "../test/pipelineDoc";
import { pipelineDaemon, type PipelineDaemon } from "../test/pipelineDaemon";
import { at, click, control, give, look, press, settle, shown, tap, type, why } from "../test/steps";
import { forbid, refuse } from "../test/workspaceDaemon";
import { useStarterSetup } from "./store/starterSetup";
import PipelinesPane from "./components/PipelinesPane";

/** The Pipelines tab of the left panel: the list, its gestures, and the windows it opens. */

forgetModalFrames();
let daemon: PipelineDaemon;
const seen: unknown[] = [];
beforeEach(() => (startEditor(), void (seen.length = 0)));
afterEach(async () => {
  await stopEditor();
  useSelectionStore.setState(useSelectionStore.getInitialState(), true);
  useStarterSetup.setState({ open: false });
});

const doc = (name: string) => flow([node("a")], [], { name });
const projects = [{ id: "s", name: "Shop", members: ["/code/shop"] }, { id: "b", name: "Bank", members: [] }];
/** The list over the daemon's pipelines; `entries` is what each row says besides. */
async function open(entries: Record<string, object> = {}, { props = {}, before }: { props?: object; before?: (d: PipelineDaemon) => void } = {}) {
  daemon = pipelineDaemon(Object.fromEntries(Object.entries(entries).map(([id, entry]) => [id, { pipeline: doc(id), prompts: {}, entry }])) as never);
  before?.(daemon);
  const view = render(
    <ExtensionContextProvider selectedRun={null} runs={[]} projects={[]}>
      <PipelinesPane projects={projects} {...props} />
      <Toaster />
    </ExtensionContextProvider>,
  );
  await act(() => store().loadPipelines());
  await settle(100);
  daemon.sent();
  return view;
}
/** An extension that draws a mark on each row. */
const marking = (d: PipelineDaemon) => d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "pipeline/item", id: "m", label: "Mark", type: "decoration", component: "Mark" }] } }]);
const row = (id: string) => at(`library-row-${id}`);
const list = () => [...document.querySelectorAll<HTMLElement>("[data-testid^=library-row-][role=button]")].map((r) => [r.dataset.open && "open", r.matches("[data-checked]") && (r.querySelector("[data-testid=select-check]") ? "ticked" : "drawn as ticked"), r.matches("[data-invalid]") && "in red", look(r, { roles: true })!.join(" / ").replace(/ ?\[<pencil>.*$/, "")].filter(Boolean).join(" "));
const names = () => screen.queryAllByTestId("library-row-name").map((n) => n.textContent);
const inRow = (id: string, name: RegExp | string) => control("button", name, row(id));
const front = () => store().activeTabId;
const window_ = () => look(screen.queryByRole("dialog") ?? "none");

it("lists the pipelines with their version, their draft, who is on it, and where they are offered", async () => {
  const person = { connection: "c1", actor: { kind: "identified", namespace: "t", id: "ada" }, display: { name: "Ada Lovelace", avatar_url: null }, can_write: true, assistant: false, selection: null, typing: null };
  setBundleLoader(async () => ({ Mark: () => <i>mark</i> }));
  await open({
    alone: { validation: { kind: "none" }, modified: "2026-12-22T10:00:00Z" },
    broken: { invalid: "line 3: no such node", modified: "2026-12-22T10:00:00Z" },
    drafted: { draft: { changes: 1, nodes: 3, participants: [person] } },
    shared: { validation: { kind: "projects", project_ids: ["s"] }, draft: { changes: 2, nodes: 3, participants: [] } },
    same: { draft: { changes: 0, nodes: 1, participants: [] }, version: undefined },
  }, {
    before: marking,
  });
  seen.push(look(document.querySelector(".lp-pane")!)![0], list());
  expect(seen).toEqual([
    "Pipelines‹Pipelines›",
    [
      "(Select alone) <workflow> ‹Select alone⏎Shift+click for a range› alone‹alone› (Test pipeline: not validated for any project) <flask-conical> 0 v1‹Version 1› mark 22 Dec‹Edited 12/22/2026, 10:00:00 AM›",
      "in red (Select broken) <workflow> ‹Select broken⏎Shift+click for a range› broken‹broken› (Invalid: line 3: no such node) <circle-alert> (Validated for all projects (current and future)) <globe> All v1‹Version 1› mark 22 Dec‹Edited 12/22/2026, 10:00:00 AM›",
      "(Select drafted) <workflow> ‹Select drafted⏎Shift+click for a range› drafted‹drafted› (Ada Lovelace) AL‹Ada Lovelace› (Validated for all projects (current and future)) <globe> All v1‹Version 1› draft: 1 change mark",
      "(Select same) <workflow> ‹Select same⏎Shift+click for a range› same‹same› (Validated for all projects (current and future)) <globe> All mark",
      "(Select shared) <workflow> ‹Select shared⏎Shift+click for a range› shared‹shared› (Validated for: Shop) <folders> 1 v1‹Version 1› draft: 2 changes mark",
    ],
  ]);
});

it("draws a pipeline on one line once all of the second is hidden", async () => {
  const most = ["version", "modified", "draft"];
  for (const names of [[], ["version", "modified"], most, [...most, "validation"], [...most, "marked"], [...most, "marked", "ext.demo:m"]]) {
    setBundleLoader(async () => ({ Mark: () => <i>mark</i> }));
    localStorage.setItem(ELEMENTS_STORAGE_KEY, JSON.stringify(Object.fromEntries(names.map((name) => [`pipelines.list.${name}`, false]))));
    resetAppearance();
    await open({ ship: { version: { number: 3, title: "" }, modified: "2026-12-20T10:00:00Z", draft: { changes: 2, nodes: 1, participants: [] } } }, names.includes("marked") ? { before: marking } : {});
    seen.push([names.join(" "), row("ship").dataset.lines, shown("library-row-meta"), look(row("ship"))]);
    await stopEditor();
    startEditor();
  }
  localStorage.removeItem(ELEMENTS_STORAGE_KEY);
  resetAppearance();
  expect(seen).toEqual([
    [
      "",
      "2",
      true,
      [
        "<workflow> ‹Select ship⏎Shift+click for a range› ship‹ship› <globe> All v3‹Version 3› draft: 2 changes 20 Dec‹Edited 12/20/2026, 10:00:00 AM› [<pencil> Rename pipeline] [<copy> Duplicate pipeline] [<trash2> Delete pipeline] [<ellipsis> More actions for ship]‹More actions›",
      ],
    ],
    [
      "version modified",
      "2",
      true,
      [
        "<workflow> ‹Select ship⏎Shift+click for a range› ship‹ship› <globe> All draft: 2 changes [<pencil> Rename pipeline] [<copy> Duplicate pipeline] [<trash2> Delete pipeline] [<ellipsis> More actions for ship]‹More actions›",
      ],
    ],
    [
      "version modified draft",
      "1",
      false,
      [
        "<workflow> ‹Select ship⏎Shift+click for a range› ship‹ship› <globe> All [<pencil> Rename pipeline] [<copy> Duplicate pipeline] [<trash2> Delete pipeline] [<ellipsis> More actions for ship]‹More actions›",
      ],
    ],
    [
      "version modified draft validation",
      "1",
      false,
      [
        "<workflow> ‹Select ship⏎Shift+click for a range› ship‹ship› [<pencil> Rename pipeline] [<copy> Duplicate pipeline] [<trash2> Delete pipeline] [<ellipsis> More actions for ship]‹More actions›",
      ],
    ],
    [
      "version modified draft marked",
      "2",
      true,
      [
        "<workflow> ‹Select ship⏎Shift+click for a range› ship‹ship› <globe> All mark [<pencil> Rename pipeline] [<copy> Duplicate pipeline] [<trash2> Delete pipeline] [<ellipsis> More actions for ship]‹More actions›",
      ],
    ],
    [
      "version modified draft marked ext.demo:m",
      "1",
      false,
      [
        "<workflow> ‹Select ship⏎Shift+click for a range› ship‹ship› <globe> All [<pencil> Rename pipeline] [<copy> Duplicate pipeline] [<trash2> Delete pipeline] [<ellipsis> More actions for ship]‹More actions›",
      ],
    ],
  ]);
});

it("opens a pipeline from its row, its menu or the keyboard", async () => {
  await open({ a: {}, b: {} });
  await click(row("a"));
  await settle(100);
  seen.push([front(), list()]);
  row("b").focus();
  seen.push(await press("Enter"));
  await settle(100);
  seen.push(front());
  await press(" ", {}, row("a"));
  await settle(100);
  seen.push(front());
  await click(inRow("b", "More actions for b"));
  seen.push(look(screen.getByRole("menu")));
  await click("pipeline-menu-open");
  await settle(100);
  seen.push([front(), store().openTabs.map((t) => t.id)]);
  expect(seen).toEqual([
    [
      "a",
      [
        "open (Select a) <workflow> ‹Select a⏎Shift+click for a range› a‹a› (Validated for all projects (current and future)) <globe> All v1‹Version 1›",
        "(Select b) <workflow> ‹Select b⏎Shift+click for a range› b‹b› (Validated for all projects (current and future)) <globe> All v1‹Version 1›",
      ],
    ],
    false,
    "b",
    "a",
    ["[<folder-open> Open]", "[<pencil> Rename]", "[<copy> Duplicate]", "---", "[<trash2> Delete pipeline]"],
    ["b", ["a", "b"]],
  ]);
});

it("keeps the row of what is selected elsewhere, rather than the tab in front", async () => {
  await open({ a: {}, b: {} }, { props: { selectedPipelineId: "b" } });
  await act(() => store().openPipeline("a"));
  seen.push(list().map((l) => l.slice(0, 6)), row("b").getAttribute("aria-current"));
  expect(seen).toEqual([["(Selec", "open ("], "true"]);
});

it("renames a pipeline in its row", async () => {
  await open({ a: {}, b: {} });
  await act(() => store().openPipeline("a"));
  const field = () => screen.queryByTestId("library-rename-input") as HTMLInputElement | null;
  await click(inRow("a", "Rename pipeline"));
  seen.push([field()!.value, document.activeElement === field(), front(), row("a").querySelector("[data-testid=library-row-actions]")]);
  await click(field()!);
  await press("s", {}, field()!);
  await type(field()!, " ship ");
  await press("Enter", {}, field()!);
  await settle(200);
  seen.push([names(), daemon.sent(), store().openTabs.map((t) => t.id)]);
  row("b").focus();
  await press("F2");
  // A click in the field is for the field: the row does not open.
  await click(field()!);
  await type(field()!, "dropped");
  await press("Escape", {}, field()!);
  seen.push([names(), field(), front()]);
  await press("F2", {}, row("b"));
  await type(field()!, "ship");
  fireEvent.blur(field()!);
  await settle(200);
  seen.push(["a name taken", names(), daemon.sent()]);
  await click(inRow("b", "More actions for b"));
  await click("pipeline-menu-rename");
  await type(field()!, "  ");
  await press("Enter", {}, field()!);
  seen.push(["no name", names(), daemon.sent()]);
  expect(seen).toEqual([
    ["a", true, "a", null],
    [["b", "ship"], [`PUT /pipelines/a/rename {"name":"ship"}`], ["ship"]],
    [["b", "ship"], null, "ship"],
    ["a name taken", ["b", "ship"], [`PUT /pipelines/b/rename {"name":"ship"}`]],
    ["no name", ["b", "ship"], []],
  ]);
});

it("duplicates a pipeline once, and opens the copy", async () => {
  await open({ a: {} });
  const copy = inRow("a", "Duplicate pipeline");
  fireEvent.click(copy);
  fireEvent.click(copy);
  await settle(300);
  seen.push([names(), front(), daemon.sent()]);
  daemon.on("POST /pipelines/a/duplicate", refuse("the disk is full", 500));
  await click(inRow("a", "More actions for a"));
  await click("pipeline-menu-duplicate");
  await settle(300);
  seen.push([names(), front()]);
  expect(seen).toEqual([[["a", "a (2)"], "a-2", ["POST /pipelines/a/duplicate"]], [["a", "a (2)"], "a-2"]]);
});

it("deletes a pipeline once confirmed, or says why it cannot", async () => {
  await open({ a: {}, b: {} });
  await act(() => store().openPipeline("a"));
  await click(inRow("a", "Delete pipeline"));
  seen.push(window_());
  daemon.on("DELETE /pipelines/a", refuse("2 Runs use it"));
  await click(control("button", /^Delete/, screen.getByRole("dialog")));
  await settle(100);
  seen.push(window_(), names());
  daemon.on("DELETE /pipelines/a", undefined);
  daemon.sent();
  await click(control("button", /^(Delete|Retry|Try again)/, screen.getByRole("dialog")));
  await settle(200);
  seen.push([window_(), names(), store().openTabs.length, daemon.sent()]);
  await click(inRow("b", "More actions for b"));
  await click("pipeline-menu-delete");
  await click(control("button", "Cancel", screen.getByRole("dialog")));
  seen.push([names(), daemon.sent()]);
  expect(seen).toEqual([
    [
      "Delete this pipeline?‹Delete this pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Removes its YAML and prompts",
      "a‹a›",
      "[Cancel] [Delete]",
    ],
    [
      "Delete this pipeline?‹Delete this pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "<circle-x> Deleting failed Pipeline has active runs‹Pipeline has active runs›",
      "Removes its YAML and prompts",
      "a‹a›",
      "[Cancel] [Retry]",
    ],
    ["a", "b"],
    [null, ["b"], 0, ["DELETE /pipelines/a"]],
    [["b"], []],
  ]);
});

const bar = () => look("bulk-action-bar");
it("ticks several pipelines, with a range, everything or nothing from the keyboard", async () => {
  await open({ a: {}, b: {}, c: {}, d: {} });
  const tick = (id: string, init = {}) => click(control("checkbox", new RegExp(`(Select|Deselect) ${id}$`), row(id)), init);
  const ticked = () => list().map((l, i) => (l.startsWith("ticked") ? names()[i] : "-")).join("");
  await tick("b");
  seen.push([ticked(), front(), bar(), at("bulk-count").textContent]);
  await tick("d", { shiftKey: true });
  seen.push(ticked());
  await tick("c");
  seen.push(ticked());
  const area = document.querySelector<HTMLElement>(".lp-scroll")!;
  await press("a", { ctrlKey: true }, area);
  seen.push(ticked());
  await press("Escape", {}, area);
  seen.push([ticked(), bar()]);
  await tick("a");
  await click("bulk-clear");
  seen.push(ticked());
  await tick("a");
  await press("Delete", {}, area);
  seen.push(window_());
  expect(seen).toEqual([
    ["-b--", null, ["1 [<trash2> Delete] [<copy> Duplicate] [<x> Clear selection]"], "1 selected"],
    "-bcd",
    "-b-d",
    "abcd",
    ["----", null],
    "----",
    [
      "<triangle-alert>",
      "Delete 1 pipeline?‹Delete 1 pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This permanently removes the selected pipelines' files (YAML + prompts) from disk. This can't be undone.",
      "[Cancel] [Delete]",
    ],
  ]);
});

it("deletes or duplicates the ones ticked, and keeps ticked those that failed", async () => {
  await open({ a: {}, b: {}, c: {} });
  const tick = (id: string) => click(control("checkbox", new RegExp(`(Select|Deselect) ${id}$`), row(id)));
  await tick("a");
  await tick("b");
  await click("bulk-action-delete");
  seen.push(window_());
  expectModalFrame(at("bulk-action-modal"), "s");
  expect(at("bulk-action-modal")).toHaveAccessibleName("Delete 2 pipelines?");
  await click("bulk-cancel");
  seen.push([shown("bulk-action-modal"), daemon.sent(), bar()]);
  let go = () => {};
  daemon.on("DELETE /pipelines/a", () => new Promise((done) => (go = () => done(null))));
  daemon.on("DELETE /pipelines/b", refuse("2 Runs use it"));
  await click("bulk-action-delete");
  const confirm = at("bulk-confirm");
  fireEvent.click(confirm);
  fireEvent.click(confirm);
  await settle(50);
  seen.push(window_());
  await press("Escape", {}, document.body);
  await tap("bulk-action-backdrop");
  seen.push(shown("bulk-action-modal"));
  daemon.pipelines.delete("a");
  await act(async () => go());
  await settle(200);
  seen.push([window_(), at("bulk-count").textContent, daemon.sent()]);
  await click("bulk-result-close");
  seen.push([shown("bulk-action-modal"), names()]);
  await tick("c");
  await click("bulk-action-duplicate");
  await settle(300);
  seen.push([shown("bulk-action-modal"), names(), daemon.sent(), bar()]);
  await tick("c");
  await click("bulk-action-delete");
  expectRememberedAs(at("bulk-action-modal"), "bulk-action");
  expect(seen).toEqual([
    [
      "<triangle-alert>",
      "Delete 2 pipelines?‹Delete 2 pipelines?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This permanently removes the selected pipelines' files (YAML + prompts) from disk. This can't be undone.",
      "[Cancel] [Delete]",
    ],
    [false, [], ["2 [<trash2> Delete] [<copy> Duplicate] [<x> Clear selection]"]],
    ["Deleting…‹Deleting…›", "[100%] [<maximize2> Expand] [off <x> Close]", "<loader-circle>", "Deleting… 0/2"],
    true,
    [
      ["<triangle-alert>", "1 done, 1 failed‹1 done, 1 failed›", "[100%] [<maximize2> Expand] [<x> Close]", "b — Pipeline has active runs", "[Close]"],
      "1 selected",
      ["DELETE /pipelines/a", "DELETE /pipelines/b"],
    ],
    [false, ["b", "c"]],
    [false, ["b", "b (2)", "c", "c (2)"], ["POST /pipelines/b/duplicate", "POST /pipelines/c/duplicate"], null],
  ]);
});

it("creates a pipeline under a name nobody has", async () => {
  await open({ taken: {} });
  await click("new-pipeline-button");
  const name = () => at("new-pipeline-name");
  seen.push(window_(), document.activeElement === name());
  expectModalFrame(at("new-pipeline-dialog"), "s");
  await type(name(), "  ");
  await press("Enter", {}, name());
  await type(name(), " taken ");
  await click("new-pipeline-create");
  await settle(100);
  seen.push([at("new-pipeline-error").textContent, daemon.sent()]);
  await type(name(), "taken2");
  seen.push(shown("new-pipeline-error"));
  daemon.on("POST /pipelines", refuse("a name has no slash", 400));
  await press("Enter", {}, name());
  await settle(100);
  seen.push(at("new-pipeline-error").textContent);
  daemon.on("POST /pipelines", undefined);
  await press("Enter", {}, name());
  await settle(300);
  seen.push([window_(), front(), names()]);
  await click("new-pipeline-button");
  expectRememberedAs(at("new-pipeline-dialog"), "new-pipeline");
  await click(control("button", "Cancel", screen.getByRole("dialog")));
  seen.push(window_());
  expect(seen).toEqual([
    ["New Pipeline‹New Pipeline›", "[100%] [<maximize2> Expand] [<x> Close]", "Name", "{my-pipeline: (my-pipeline)}", "[Cancel] [off Create]"],
    true,
    ["A pipeline named taken already exists. Open it from the list, or pick another name.", [`POST /pipelines {"name":"taken"}`]],
    false,
    "a name has no slash",
    [null, "taken2", ["taken", "taken2"]],
    null,
  ]);
});

it("imports a pipeline document, its skills beside it", async () => {
  let heard = 0;
  const hear = () => void heard++;
  window.addEventListener(SKILLS_CHANGED, hear);
  await open({ made: {} });
  await click("import-workflow-button");
  const modal = () => look("import-workflow-modal");
  const ok = () => click(control("button", "Import", "import-workflow-modal"));
  seen.push(modal());
  expectModalFrame(at("import-workflow-modal"), "m");
  await give("pipeline-document-files", new File(["pdo_pipeline: 1\nname: made\n"], "made.yaml"), new File(["PK"], "made.skills.zip"));
  await settle(50);
  seen.push(["both files", (at("pipeline-document-input") as HTMLTextAreaElement).value, look("skills-sidecar-chip")]);
  daemon.on("POST /pipelines/import", refuse("line 2: no name", 422));
  await ok();
  await settle(100);
  seen.push(["refused", at("import-workflow-error").textContent, daemon.sent()]);
  await click(control("button", "Remove the skills sidecar"));
  await type("pipeline-document-input", "pdo_pipeline: 1\nname: made\n# again\n");
  seen.push(["typed again", shown("import-workflow-error"), shown("skills-sidecar-chip")]);
  daemon.on("POST /pipelines/import", { id: "made", warnings: ["the prompt of `gone` was dropped"] });
  await ok();
  await settle(300);
  seen.push(["with a warning", modal(), daemon.sent(), front(), heard]);
  await click(control("button", "Done", "import-workflow-modal"));
  await click("import-workflow-button");
  await type("pipeline-document-input", "pdo_pipeline: 1\n");
  daemon.on("POST /pipelines/import", { id: "made" });
  await ok();
  await settle(300);
  seen.push(["without", shown("import-workflow-modal")]);
  window.removeEventListener(SKILLS_CHANGED, hear);
  expect(seen).toEqual([
    [
      "Import a pipeline‹Import a pipeline›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "[on PDO pipeline] [Claude Code workflow]",
      "Paste a portable pipeline document or load a YAML file. If the pipeline selects skills, add its .skills.zip sidecar so the bank recreates them.",
      "{: ()}",
      "load files…{: ()}",
      "no skills sidecar",
      "[Cancel] [off Import]",
    ],
    ["both files", "pdo_pipeline: 1\nname: made\n", ["skills sidecar: made.skills.zip [<x> Remove the skills sidecar]"]],
    ["refused", "line 2: no name", ["POST /pipelines/import {\"document\":\"pdo_pipeline: 1\\nname: made\\n\",\"skills_sidecar\":\"UEs=\"}"]],
    ["typed again", false, false],
    [
      "with a warning",
      [
        "Import a pipeline‹Import a pipeline›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "[on PDO pipeline] [Claude Code workflow]",
        "Paste a portable pipeline document or load a YAML file. If the pipeline selects skills, add its .skills.zip sidecar so the bank recreates them.",
        "{: pdo_pipeline: 1⏎name: made⏎# again⏎}",
        "load files…{: ()}",
        "no skills sidecar",
        "Imported with 1 warning:",
        "the prompt of `gone` was dropped",
        "[Done]",
      ],
      ["POST /pipelines/import {\"document\":\"pdo_pipeline: 1\\nname: made\\n# again\\n\"}"],
      "made",
      1,
    ],
    ["without", false],
  ]);
});

it("imports a Claude Code workflow, and offers the other window for what is not one", async () => {
  await open({ made: {} });
  await click("import-workflow-button");
  const modal = () => look("import-workflow-modal");
  await type("pipeline-document-input", "export default pipeline({ meta: { name: 'x' } })");
  seen.push(["not a document", modal()]);
  await click(control("button", "Switch mode"));
  seen.push(["the other one", modal()]);
  await click("import-mode-claude");
  await give("workflow-file-input", new File(["pdo_pipeline: 1\n"], "x.js"));
  await settle(50);
  seen.push(["not a workflow", modal()!.slice(-3)]);
  await give("workflow-file-input", new File(["export default pipeline(agent('a'))"], "flow.js"));
  await settle(50);
  daemon.on("POST /library/import", { id: "made", warnings: ["`parallel` was read as a list", "no prompt"] });
  daemon.sent();
  await click(control("button", "Import", "import-workflow-modal"));
  await settle(300);
  seen.push(["imported", modal(), daemon.sent(), front()]);
  expectRememberedAs(at("import-workflow-modal"), "import-workflow");
  expect(seen).toEqual([
    [
      "not a document",
      [
        "Import a pipeline‹Import a pipeline›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "[on PDO pipeline] [Claude Code workflow]",
        "Paste a portable pipeline document or load a YAML file. If the pipeline selects skills, add its .skills.zip sidecar so the bank recreates them.",
        "{: export default pipeline({ meta: { name: 'x' } })}",
        "load files…{: ()}",
        "no skills sidecar",
        "This content looks like a Claude Code workflow.[Switch mode]",
        "[Cancel] [off Import]",
      ],
    ],
    [
      "the other one",
      [
        "Import a pipeline‹Import a pipeline›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "[PDO pipeline] [on Claude Code workflow]",
        "Decompile a Claude Code workflow into a new test pipeline. Unmapped idioms are annotated instead of executed.",
        "{: ()}",
        "[Cancel] [Import]",
      ],
    ],
    ["not a workflow", ["{: ()}", "This content looks like a PDO pipeline.[Switch mode]", "[Cancel] [off Import]"]],
    [
      "imported",
      [
        "Import a pipeline‹Import a pipeline›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "[PDO pipeline] [on Claude Code workflow]",
        "Decompile a Claude Code workflow into a new test pipeline. Unmapped idioms are annotated instead of executed.",
        "{: ()}",
        "Imported with 2 warnings:",
        "`parallel` was read as a list",
        "no prompt",
        "[Done]",
      ],
      [`POST /library/import {"filename":"flow.js","content":"export default pipeline(agent('a'))"}`],
      "made",
    ],
  ]);
});

it("says why the list is empty, and what to do", async () => {
  const empty = () => look(document.querySelector(".lp-scroll")!);
  await open();
  seen.push(empty());
  await click("pipelines-empty-starter-setup");
  seen.push(useStarterSetup.getState().open);
  await click(control("button", "New pipeline", "pipelines-empty"));
  seen.push(shown("new-pipeline-dialog"));
  await click(control("button", "Cancel", "new-pipeline-dialog"));
  daemon.on("GET /pipelines", forbid("Ask an administrator for an instance role."));
  await act(() => store().loadPipelines());
  await settle(50);
  seen.push(look(document.querySelector(".lp-pane")!));
  daemon.on("GET /pipelines", refuse("down", 500));
  await act(() => store().loadPipelines().catch(() => {}));
  await settle(50);
  seen.push(empty());
  daemon.on("GET /pipelines", undefined);
  daemon.pipelines.set("back", { pipeline: doc("back"), prompts: {} });
  await act(() => store().loadPipelines());
  await settle(50);
  seen.push([names(), shown("new-pipeline-button")]);
  expect(seen).toEqual([
    ["<workflow> No pipelines [<plus>New pipeline]", "[<layout-template>Set up starter pipelines…]"],
    true,
    true,
    ["Pipelines‹Pipelines›", "<workflow> Ask an administrator for an instance role."],
    ["<workflow> Ask an administrator for an instance role."],
    [["back"], true],
  ]);
});

it("greys what the caller may not do, with why", async () => {
  await open({ a: {}, b: {} }, { before: (d) => Object.assign(d.state.denied, { "pipeline create": "No creating.", "pipeline update a": "No changing a.", "pipeline delete a": "No deleting a." }) });
  for (const what of ["new-pipeline-button", "import-workflow-button"]) seen.push(await why(what));
  for (const name of ["Rename pipeline", "Duplicate pipeline", "Delete pipeline"]) seen.push([name, await why(inRow("a", name)), await why(inRow("b", name))]);
  await press("F2", {}, row("a"));
  seen.push(shown("library-rename-input"));
  await click(control("checkbox", "Select a", row("a")));
  seen.push([await why("bulk-action-delete"), await why("bulk-action-duplicate")]);
  await click(control("checkbox", "Select b", row("b")));
  await click("bulk-action-delete");
  seen.push(window_(), toasts());
  expect(seen).toEqual([
    "New pipelineNo creating.",
    "Import a workflowNo creating.",
    ["Rename pipeline", "Rename pipelineNo changing a.", null],
    ["Duplicate pipeline", "Duplicate pipelineNo creating.", "Duplicate pipelineNo creating."],
    ["Delete pipeline", "Delete pipelineNo deleting a.", null],
    false,
    ["DeleteNo deleting a.", "DuplicateNo creating."],
    [
      "<triangle-alert>",
      "Delete 1 pipeline?‹Delete 1 pipeline?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "This permanently removes the selected pipelines' files (YAML + prompts) from disk. This can't be undone.",
      "[Cancel] [Delete]",
    ],
    [],
  ]);
});

it("filters the list as an extension asks, and says when nothing is left", async () => {
  const Pick = ({ filter, setFilter }: { filter: object; setFilter: (next: object) => void }) => (
    <button data-testid="pick" onClick={() => setFilter({ "demo.kind": "demo.kind" in filter ? "z" : "x" })}>{JSON.stringify(filter)}</button>
  );
  setBundleLoader(async () => ({ Pick }));
  await open({ a: { attributes: { "demo.kind": "x" } }, b: {} }, {
    before: (d) => d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "pipelines/filter", id: "f", label: "Kind", type: "filter", component: "Pick" }] } }]),
  });
  await settle(100);
  seen.push(names());
  await click("pick");
  seen.push(names());
  await click("pick");
  seen.push(look(document.querySelector(".lp-scroll")!));
  await click(control("button", "Clear filters"));
  seen.push([names(), at("pick").textContent]);
  expect(seen).toEqual([["a", "b"], ["a"], ["<funnel> No match [Clear filters]"], [["a", "b"], "{}"]]);
});
