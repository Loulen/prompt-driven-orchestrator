import { act, cleanup, createEvent, fireEvent, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { resetExtensions } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import { refused, settle, Status } from "../test/daemon";
import { anExtension, at, serveExtensions } from "../test/extension";
import { seen } from "../test/seen";
import { aFolder, aSkill, openBank, skillBank } from "../test/skillBank";

afterEach(() => {
  cleanup();
  resetExtensions();
  resetToasts();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Two folders, one in the other, and a skill nobody filed. */
const aBank = () => skillBank({
  folders: [aFolder("f1", "Coding"), aFolder("f2", "Review", "f1"), aFolder("f3", "writing")],
  skills: [aSkill("s1", "tdd", "f1"), aSkill("s2", "code-review", "f2", { description: "Reads a diff." }), aSkill("s3", "unslop"), aSkill("s4", "adr", "gone", { description: "Records a decision." })],
});
const writes = (daemon: ReturnType<typeof skillBank>) => daemon.asked(/^(?!GET|POST .authorize)/);
const toast = () => screen.queryByTestId("skill-toast")?.textContent ?? null;

it("an empty bank says what a skill is, and offers to import or to paste one", async () => {
  const bank = skillBank();
  const page = await openBank();
  expect([page.tree(), page.detail(), seen(page.test("skill-bank-footer"))]).toEqual([
    [],
    [
      "<file-text>",
      "No skills yet",
      "Import a repo of skills, or paste the text of a SKILL.md. Skills are delivered to every worktree a Run creates, never committed.",
      "[<download>Import from a source] [<clipboard-paste>Paste SKILL.md]",
    ],
    ["0 skills · 0 folders ~/.pdo/skills/<id>/"],
  ]);
  await page.press("skill-import-empty");
  expect(screen.getByRole("dialog").getAttribute("aria-label")).toBe("Import skills from a source");
  await page.press(screen.getByRole("button", { name: "Cancel" }));
  await page.press("skill-paste-empty");
  expect(screen.getByRole("dialog").getAttribute("aria-label")).toBe("New skill from SKILL.md");
  expect(bank.unknown).toEqual([]);
});

it("the tree: folders first, by name, folded, then the skills nobody filed; the filter opens what it finds", async () => {
  aBank();
  const page = await openBank();
  expect([page.tree(), page.detail(), seen(page.test("skill-bank-footer"))]).toEqual([["+ Coding 2", "+ writing 0", "adr", "unslop"], ["Select a skill to read it, or a folder to manage it."], ["4 skills · 3 folders ~/.pdo/skills/<id>/"]]);
  await page.press(page.row("Coding").querySelector('[aria-label="Expand Coding"]')!);
  expect(page.tree()).toEqual(["v Coding 2", "  + Review 1", "  tdd", "+ writing 0", "adr", "unslop"]);
  const found = [];
  for (const text of ["REVIEW", "decision", "  ", "nothing like it"]) {
    await page.type("skill-filter", text);
    found.push([text, page.tree()]);
  }
  expect([found, seen(page.test("skill-tree-root-drop"))]).toEqual([
    [["REVIEW", ["v Coding 2", "  v Review 1", "    code-review"]], ["decision", ["adr"]], ["  ", ["v Coding 2", "  + Review 1", "  tdd", "+ writing 0", "adr", "unslop"]], ["nothing like it", []]],
    ["No skill matches “nothing like it”."],
  ]);
});

it("the keyboard walks the tree, folds and unfolds, renames, deletes", async () => {
  aBank();
  const page = await openBank();
  const steps: [string, string][] = [
    ["ArrowDown", "[> + Coding 2] | + writing 0 | adr | unslop"],
    ["ArrowLeft", "[> + Coding 2] | + writing 0 | adr | unslop"],
    ["ArrowRight", "[> v Coding 2] |   + Review 1 |   tdd | + writing 0 | adr | unslop"],
    ["ArrowDown", "v Coding 2 | [> + Review 1] |   tdd | + writing 0 | adr | unslop"],
    ["ArrowRight", "v Coding 2 | [> v Review 1] |     code-review |   tdd | + writing 0 | adr | unslop"],
    ["ArrowDown", "v Coding 2 |   v Review 1 | [> code-review] |   tdd | + writing 0 | adr | unslop"],
    ["ArrowRight", "v Coding 2 |   v Review 1 | [> code-review] |   tdd | + writing 0 | adr | unslop"],
    ["ArrowLeft", "v Coding 2 | [> v Review 1] |     code-review |   tdd | + writing 0 | adr | unslop"],
    ["ArrowLeft", "v Coding 2 | [> + Review 1] |   tdd | + writing 0 | adr | unslop"],
    ["ArrowLeft", "[> v Coding 2] |   + Review 1 |   tdd | + writing 0 | adr | unslop"],
    ["ArrowLeft", "[> + Coding 2] | + writing 0 | adr | unslop"],
    ["ArrowUp", "[> + Coding 2] | + writing 0 | adr | unslop"],
    ["ArrowUp", "[> + Coding 2] | + writing 0 | adr | unslop"],
    ["x", "[> + Coding 2] | + writing 0 | adr | unslop"],
  ];
  const got = [];
  for (const [key] of steps) {
    await page.key(key);
    got.push([key, page.tree().map((line) => line.replace(/^( *)> .*/, (l) => `[${l.trim()}]`)).join(" | ")]);
  }
  expect(got).toEqual(steps);
  await page.key("F2");
  expect(page.tree()[0]).toBe("> + {Coding} Enter to save · Esc to cancel");
  fireEvent.keyDown(page.test("rename-input"), { key: "ArrowDown" });
  fireEvent.keyDown(page.test("rename-input"), { key: "Escape" });
  await settle();
  await page.key("Delete");
  expect([page.tree()[0], page.detail()]).toEqual(["> + Coding 2", ["Delete folder Coding?", "Its 2 skills and sub-folders move to the root of the bank. No skill is deleted.", "[Cancel] [Delete folder]"]]);
});

it("renames in place: Enter or leaving the field saves, a name already taken stays there, and « Undo » gives the old one back", async () => {
  const bank = aBank();
  const page = await openBank();
  const rename = async (from: string, to: string, how: "Enter" | "Escape" | "leave") => {
    fireEvent.doubleClick(page.row(from));
    await settle();
    expect(document.activeElement).toBe(page.test("rename-input"));
    fireEvent.change(page.test("rename-input"), { target: { value: to } });
    if (how === "leave") fireEvent.blur(page.test("rename-input"));
    else fireEvent.keyDown(page.test("rename-input"), { key: how });
    await settle();
    return [page.tree().filter((line) => !/^ *\+/.test(line)), writes(bank).splice(writes(bank).length - 1), toast()];
  };
  const seenAfter = {
    escape: await rename("unslop", "x", "Escape"),
    empty: await rename("unslop", "  ", "Enter"),
    "the same": await rename("unslop", "unslop ", "leave"),
    taken: await rename("unslop", "TDD", "Enter"),
  };
  expect(seenAfter).toEqual({
    escape: [["adr", "> unslop"], [], null],
    empty: [["adr", "> unslop"], [], null],
    "the same": [["adr", "> unslop"], [], null],
    taken: [["adr", "> {TDD} TDD is already taken (names are case-insensitive)."], ["PUT /settings/skills/s3 {\"name\":\"TDD\"}"], null],
  });
  fireEvent.change(page.test("rename-input"), { target: { value: " no-slop " } });
  fireEvent.keyDown(page.test("rename-input"), { key: "Enter" });
  await settle();
  expect([page.tree().at(-1), toast(), writes(bank).at(-1)]).toEqual(["> no-slop", "Renamed unslop to no-slopUndo", "PUT /settings/skills/s3 {\"name\":\"no-slop\"}"]);
  await page.press("skill-toast-undo");
  expect([page.tree().at(-1), toast(), writes(bank).at(-1)]).toEqual(["> unslop", null, "PUT /settings/skills/s3 {\"name\":\"unslop\"}"]);
  // A folder, by the pencil of its row.
  await page.press(page.row("writing").querySelector('[aria-label="Rename writing"]')!);
  fireEvent.change(page.test("rename-input"), { target: { value: "Prose" } });
  fireEvent.blur(page.test("rename-input"));
  await settle();
  expect([page.tree()[1], toast(), writes(bank).at(-1)]).toEqual(["> + Prose 0", "Renamed folder writing to ProseUndo", "PUT /settings/skill-folders/f3 {\"name\":\"Prose\"}"]);
  bank.on("PUT /settings/skill-folders/*", new Status(500, { error: "disk full" }));
  await page.press("skill-toast-undo");
  expect([page.tree()[1], seen(page.test("skill-bank-error"))]).toEqual(["> + Prose 0", ["disk full"]]);
  // The message leaves by itself.
  bank.on("PUT /settings/skills/*", {});
  await rename("unslop", "again", "Enter");
  await settle(5_999);
  const before = toast();
  await settle(1);
  expect([before, toast()]).toEqual(["Renamed unslop to againUndo", null]);
  // From the head of the one that is open, a skill or a folder.
  const fields = [];
  for (const [name, id] of [["adr", "skill-detail-rename"], ["Coding", "folder-detail-rename"]]) {
    await page.press(page.row(name));
    await page.press(id);
    fields.push(page.tree().find((line) => line.includes("{")));
    fireEvent.keyDown(page.test("rename-input"), { key: "Escape" });
    await settle();
  }
  expect(fields).toEqual(["> {adr} Enter to save · Esc to cancel", "> + {Coding} Enter to save · Esc to cancel"]);
});

it("files a skill in a folder: dropped on it, picked in « Move to… », and back with « Undo »", async () => {
  const bank = aBank();
  const page = await openBank();
  const data = new Map<string, string>();
  const dataTransfer = { setData: (type: string, value: string) => data.set(type, value), getData: (type: string) => data.get(type) ?? "", get types() { return [...data.keys()]; }, effectAllowed: "", dropEffect: "" };
  const drag = (from: string) => fireEvent.dragStart(page.row(from).querySelector("[draggable=true]")!, { dataTransfer });
  const over = (el: Element) => {
    const event = createEvent.dragOver(el, { dataTransfer });
    fireEvent(el, event);
    return [event.defaultPrevented, el.getAttribute("data-drop-target")];
  };
  // Something else dragged over the tree is not taken.
  expect(over(page.row("Coding"))).toEqual([false, null]);
  drag("unslop");
  expect([over(page.row("Coding")), dataTransfer.dropEffect]).toEqual([[true, "true"], "move"]);
  fireEvent.dragLeave(page.row("Coding"));
  expect(page.row("Coding").getAttribute("data-drop-target")).toBeNull();
  over(page.row("Coding"));
  fireEvent.drop(page.row("Coding"), { dataTransfer });
  await settle();
  expect([page.tree(), toast(), writes(bank)]).toEqual([["v Coding 3", "  + Review 1", "  tdd", "  unslop", "+ writing 0", "adr"], "Moved unslop to CodingUndo", ["PUT /settings/skills/s3 {\"folder_id\":\"f1\"}"]]);
  await page.press("skill-toast-undo");
  expect([page.tree(), writes(bank).at(-1)]).toEqual([["v Coding 2", "  + Review 1", "  tdd", "+ writing 0", "adr", "unslop"], "PUT /settings/skills/s3 {\"folder_id\":null}"]);
  // Dropped where it is already: nothing. Dropped on the empty part: the root.
  drag("tdd");
  fireEvent.drop(page.row("Coding"), { dataTransfer });
  await settle();
  expect(writes(bank)).toHaveLength(2);
  drag("tdd");
  over(page.test("skill-tree-root-drop"));
  fireEvent.drop(page.test("skill-tree-root-drop"), { dataTransfer });
  await settle();
  expect([page.tree(), toast(), writes(bank).at(-1)]).toEqual([["v Coding 1", "  + Review 1", "+ writing 0", "adr", "tdd", "unslop"], "Moved tdd to the rootUndo", "PUT /settings/skills/s1 {\"folder_id\":null}"]);

  await page.menu("tdd", "Move to…");
  expect(seen(page.test("move-picker"))).toEqual(["Move to", "[off <folder> Root of the bank]", "[<folder> Coding]", "[<folder> Coding / Review]", "[<folder> writing]", "[Cancel]"]);
  await page.press(screen.getByRole("menuitem", { name: "Coding / Review" }));
  expect([page.tree(), toast(), writes(bank).at(-1), screen.queryByTestId("move-picker")]).toEqual([["v Coding 2", "  v Review 2", "    code-review", "    > tdd", "+ writing 0", "adr", "unslop"], "Moved tdd to ReviewUndo", "PUT /settings/skills/s1 {\"folder_id\":\"f2\"}", null]);
  bank.on("PUT /settings/skills/*", new Status(500, { error: "disk full" }));
  await page.press("skill-detail-move");
  await page.press(screen.getByRole("menuitem", { name: "Root of the bank" }));
  expect(seen(page.test("skill-bank-error"))).toEqual(["disk full"]);
  // The list closes on Escape, on a press elsewhere, on « Cancel ».
  const open = async (close: () => void) => {
    await page.press("skill-detail-move");
    expect(screen.queryByTestId("move-picker")).not.toBeNull();
    act(close);
    await settle();
    return screen.queryByTestId("move-picker");
  };
  expect([await open(() => fireEvent.keyDown(window, { key: "Escape" })), await open(() => fireEvent.click(document.body)), await open(() => fireEvent.click(screen.getByRole("button", { name: "Cancel" })))]).toEqual([null, null, null]);
});

it("deletes a skill once its reader saw who uses it, and a folder without its skills", async () => {
  const bank = aBank();
  const page = await openBank();
  await page.menu("unslop", "Delete…");
  expect(page.detail()).toEqual([
    "Delete unslop?",
    "No live reference. Nothing else will change.",
    "No live references.",
    "Runs already started are untouched: their skill content was frozen at spawn. The folder ~/.pdo/skills/s3/ is removed.",
    "[Cancel] [Delete]",
  ]);
  await page.press(screen.getByRole("button", { name: "Cancel" }));
  expect(page.tree()).toContain("> unslop");
  const counted = async () => (await page.press(page.row("adr")), await page.press(page.row("unslop")), page.detail().find((line) => line.includes("referenced by"))?.split(" referenced ")[1]);
  bank.on("GET /settings/skills/*/referents", { skill_id: "s3", instance: true, projects: [], triggers: [], pipelines: [], runs: [] });
  expect(await counted()).toBe("by 1 tier");
  bank.on("GET /settings/skills/*/referents", {
    skill_id: "s3", instance: true, projects: [{ id: "p", name: "Shop" }], triggers: [{ id: "t", name: "Nightly", pipeline_id: "x" }],
    pipelines: [{ id: "x", name: "implement", node_id: "coder" }, { id: "y", name: "review" }], runs: [{ run_id: "r1", name: "Fix it" }, { run_id: "r2" }],
  });
  expect(await counted()).toBe("by 7 tiers");
  await page.press("skill-detail-delete");
  expect(page.detail()).toEqual([
    "Delete unslop?",
    "These 7 live references will keep the id and show a warning; their runs still start.",
    "INSTANCE settings",
    "PROJECT Shop",
    "TRIGGER Nightly",
    "PIPELINE implement · node coder",
    "PIPELINE review",
    "RUN Fix it (not started)",
    "RUN r2 (not started)",
    "Runs already started are untouched: their skill content was frozen at spawn. The folder ~/.pdo/skills/s3/ is removed.",
    "[Cancel] [Delete anyway]",
  ]);
  bank.on("DELETE /settings/skills/*", new Status(500, { error: "disk full" }));
  await page.press("skill-delete-confirm");
  expect(page.detail()[0]).toBe("disk full");
  bank.on("DELETE /settings/skills/*", ({ path }: { path: string }) => void bank.skills.splice(bank.skills.findIndex((s) => path.endsWith(s.id)), 1));
  await page.press("skill-delete-confirm");
  expect([page.tree(), page.detail(), writes(bank)]).toEqual([["+ Coding 2", "+ writing 0", "adr"], ["Select a skill to read it, or a folder to manage it."], ["DELETE /settings/skills/s3", "DELETE /settings/skills/s3"]]);
  bank.on("GET /settings/skills/*/referents", new Status(500, { error: "cannot read the runs" }));
  await page.menu("adr", "Delete…");
  expect([page.detail(), page.tree()]).toEqual([["cannot read the runs", "Select a skill to read it, or a folder to manage it."], ["+ Coding 2", "+ writing 0", "adr"]]);

  await page.press(page.row("Coding"));
  await page.press("folder-detail-delete");
  expect(page.detail()).toEqual(["Delete folder Coding?", "Its 2 skills and sub-folders move to the root of the bank. No skill is deleted.", "[Cancel] [Delete folder]"]);
  await page.press("folder-delete-confirm");
  expect([page.tree(), writes(bank).at(-1)]).toEqual([["+ Review 1", "+ writing 0", "adr", "tdd"], "DELETE /settings/skill-folders/f1"]);
  await page.menu("Review", "Delete folder");
  expect(page.detail()[1]).toBe("Its 1 skill and sub-folders move to the root of the bank. No skill is deleted.");
  await page.menu("writing", "Delete folder");
  expect(page.detail()).toEqual(["Delete folder writing?", "The folder is empty.", "[Cancel] [Delete folder]"]);
});

it("makes a folder where the reader is, named at once, and moves one under another but not under itself", async () => {
  const bank = aBank();
  const page = await openBank();
  await page.press("skill-new-folder");
  expect([page.tree(), writes(bank)]).toEqual([["+ Coding 2", "> + {New folder} Enter to save · Esc to cancel", "+ writing 0", "adr", "unslop"], ["POST /settings/skill-folders {\"name\":\"New folder\",\"parent_id\":null}"]]);
  fireEvent.change(page.test("rename-input"), { target: { value: "Ops" } });
  fireEvent.keyDown(page.test("rename-input"), { key: "Enter" });
  await settle();
  // In the folder opened, or in the one of the skill opened.
  await page.press("skill-new-folder");
  fireEvent.keyDown(page.test("rename-input"), { key: "Escape" });
  await settle();
  await page.menu("Coding", "New subfolder");
  fireEvent.keyDown(page.test("rename-input"), { key: "Escape" });
  await settle();
  expect([page.tree(), writes(bank).slice(1)]).toEqual([
    ["v Coding 2", "  > + New folder 0", "  + Review 1", "  tdd", "v Ops 0", "  + New folder 0", "+ writing 0", "adr", "unslop"],
    [
      "PUT /settings/skill-folders/folder-1 {\"name\":\"Ops\"}",
      "POST /settings/skill-folders {\"name\":\"New folder\",\"parent_id\":\"folder-1\"}",
      "POST /settings/skill-folders {\"name\":\"New folder\",\"parent_id\":\"f1\"}",
    ],
  ]);
  await page.press(page.row("Coding"));
  expect(page.detail()).toEqual([
    "<folder>",
    "Coding",
    "[<download>Export folder]",
    "2 skills in this folder and below. Checking a folder in a selector will check its skills at that instant; nothing references a folder.",
    "The zip holds one folder per skill (SKILL.md + its reference files), the format « + Add › Upload a zip » reads back on another instance.",
    "[<folder-plus>New subfolder] [<pencil>Rename] [<folder-input>Move to…] [<trash2>Delete folder]",
    "Renamed folder New folder to Ops [Undo]",
  ]);
  await page.press("folder-detail-move");
  expect(seen(page.test("move-picker"))).toEqual(["Move to", "[off <folder> Root of the bank]", "[<folder> writing]", "[<folder> Ops]", "[<folder> Ops / New folder]", "[Cancel]"]);
  await page.press(screen.getByRole("menuitem", { name: "Ops" }));
  expect([page.tree(), writes(bank).at(-1)]).toEqual([["v Ops 2", "  > v Coding 2", "    + New folder 0", "    + Review 1", "    tdd", "  + New folder 0", "+ writing 0", "adr", "unslop"], "PUT /settings/skill-folders/f1 {\"parent_id\":\"folder-1\"}"]);
  for (const [route, gesture] of [["POST /settings/skill-folders", "folder-detail-new"], ["PUT /settings/skill-folders/*", "folder-detail-move"]] as const) {
    bank.on(route, new Status(500, { error: `no ${gesture}` }));
    await page.press(gesture);
    if (gesture.endsWith("move")) await page.press(screen.getByRole("menuitem", { name: "Root of the bank" }));
    expect(seen(page.test("skill-bank-error"))).toEqual([`no ${gesture}`]);
  }
});

it("a skill that came with PDO or with an extension is read, copied and exported, never changed", async () => {
  const bank = skillBank({
    folders: [aFolder("f1", "PDO")],
    skills: [aSkill("built", "pdo-interactive", "f1", { locked: true }), aSkill("of-ext", "pm-cli", "f1", { locked: true, extension: { id: "pm", version: "2.1.0" } }), aSkill("free", "tdd", "f1")],
  });
  bank.texts.set("built", "---\nname: pdo-interactive\nskill_version: 7\n---\nBody\n");
  const copied: string[] = [];
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: async (text: string) => void copied.push(text) } });
  const page = await openBank();
  await page.press(page.row("PDO").querySelector('[aria-label="Expand PDO"]')!);
  expect([await page.menu("pdo-interactive"), await page.menu("pm-cli"), await page.menu("tdd"), await page.menu("PDO")]).toEqual([
    ["[<copy> Copy id]", "[<download> Export .zip]", "---", "<lock>Built in"],
    ["[<copy> Copy id]", "[<download> Export .zip]", "---", "<lock>Provided by the extension pm"],
    ["[<pencil> Rename F2]", "[<folder-input> Move to…]", "[<copy> Copy id]", "[<download> Export .zip]", "---", "[<trash2> Delete… ⌫]"],
    ["[<folder-plus> New subfolder]", "[<pencil> Rename F2]", "[<download> Export .zip]", "---", "[<trash2> Delete folder ⌫]"],
  ]);
  await page.menu("pm-cli", "Copy id");
  expect(copied).toEqual(["of-ext"]);
  await settle(1_500);
  const shown = [];
  for (const name of ["pdo-interactive", "pm-cli"]) {
    await page.press(page.row(name));
    shown.push(page.detail());
  }
  expect(shown).toEqual([
    [
      "pdo-interactive",
      "<lock>Built in v7 id built[<copy> Copy id]",
      "Does pdo-interactive.",
      "0 files updated 1 d ago built in referenced by 0 tiers",
      "Seeded at startup: it updates itself; editing and deletion are refused.",
      "[on SKILL.md] [Files · 0]",
      "Frontmatter Read-only",
      "name pdo-interactive",
      "skill_version 7",
      "Body",
    ],
    [
      "pm-cli",
      "<puzzle>Extension pm v2.1.0 id of-ext[<copy> Copy id]",
      "Does pm-cli.",
      "0 files updated 1 d ago provided by the extension pm referenced by 0 tiers",
      "Provided by the extension pm — it updates with the extension; editing and deletion are refused.",
      "[on SKILL.md] [Files · 0]",
      "Frontmatter Read-only",
      "name pm-cli",
      "description Does pm-cli.",
      "pm-cli",
    ],
  ]);
  await page.press(screen.getByRole("button", { name: "Copy id" }));
  expect([copied, page.detail().join(" ").includes("copied")]).toEqual([["of-ext", "of-ext"], true]);
  await settle(1_500);
  expect(page.detail().join(" ").includes("copied")).toBe(false);
  // Neither F2, nor Delete, nor a double click, nor a drop.
  await page.key("F2");
  await page.key("Delete");
  fireEvent.doubleClick(page.row("pm-cli"));
  await settle();
  expect([screen.queryByTestId("rename-input"), screen.queryByTestId("skill-delete"), writes(bank)]).toEqual([null, null, []]);
});

it("what the rules refuse is greyed with the reason, everywhere it is offered, and does nothing", async () => {
  const bank = aBank();
  for (const [what, why] of [["create skill", "Only leads add skills."], ["create skill_folder", "Only leads add folders."], ["import skill", "No import here."], ["update skill s3", "It is Ana's."], ["delete skill s3", "Ask Ana."], ["update skill_folder f1", "Shared folder."], ["delete skill_folder f1", "Shared folder."]]) bank.deny(what, why);
  const page = await openBank();
  await page.press("skill-add");
  expect(seen(page.test("skill-add-menu"))).toEqual([
    "[off <clipboard-paste> Paste SKILL.md…]",
    "[off <download> Import from a source… repo · folder]",
    "[off <file-archive> Upload a zip… .skills.zip]",
    "<lock> Only leads add skills.",
    "<lock> No import here.",
  ]);
  await page.press("skill-paste");
  await page.press("skill-import");
  await page.press("skill-new-folder");
  expect([await page.menu("unslop"), await page.menu("Coding")]).toEqual([
    ["[off <pencil> Rename F2]", "[off <folder-input> Move to…]", "[<copy> Copy id]", "[<download> Export .zip]", "---", "[off <trash2> Delete… ⌫]", "<lock> It is Ana's.", "<lock> Ask Ana."],
    ["[off <folder-plus> New subfolder]", "[off <pencil> Rename F2]", "[<download> Export .zip]", "---", "[off <trash2> Delete folder ⌫]", "<lock> Only leads add folders.", "<lock> Shared folder."],
  ]);
  await page.press(page.row("unslop"));
  const tips = async (...ids: string[]) => {
    const said = [];
    for (const id of ids) {
      fireEvent.pointerEnter(page.test(id));
      fireEvent.pointerMove(page.test(id));
      await settle(400);
      said.push([id, page.test(id).getAttribute("aria-disabled"), screen.queryByRole("tooltip")?.textContent ?? null]);
      fireEvent.pointerLeave(page.test(id));
      await settle(400);
    }
    return said;
  };
  expect(await tips("skill-new-folder", "skill-detail-rename", "skill-detail-move", "skill-detail-delete")).toEqual([
    ["skill-new-folder", "true", "New folderOnly leads add folders."],
    ["skill-detail-rename", "true", "RenameIt is Ana's."],
    ["skill-detail-move", "true", "Move to…It is Ana's."],
    ["skill-detail-delete", "true", "Delete…Ask Ana."],
  ]);
  for (const id of ["skill-detail-rename", "skill-detail-move", "skill-detail-delete"]) await page.press(id);
  await page.key("F2");
  await page.key("Delete");
  await page.press(page.row("Coding"));
  expect(await tips("folder-detail-new", "folder-detail-rename", "folder-detail-move", "folder-detail-delete")).toEqual([
    ["folder-detail-new", "true", "New subfolderOnly leads add folders."],
    ["folder-detail-rename", "true", "RenameShared folder."],
    ["folder-detail-move", "true", "Move to…Shared folder."],
    ["folder-detail-delete", "true", "Delete folderShared folder."],
  ]);
  for (const id of ["folder-detail-new", "folder-detail-rename", "folder-detail-move", "folder-detail-delete"]) await page.press(id);
  await page.key("F2");
  await page.key("Delete");
  expect([writes(bank), screen.queryByRole("dialog"), screen.queryByTestId("rename-input"), screen.queryByTestId("move-picker"), screen.queryByTestId("folder-delete")]).toEqual([[], null, null, null, null]);
  // Asked once for the whole screen.
  expect(bank.asked(/authorize.*"s3"/)).toHaveLength(1);
  cleanup();

  const closed = skillBank();
  closed.deny("create skill", "Only leads add skills.");
  closed.deny("scan skill", "No import here.");
  const empty = await openBank();
  expect(seen(empty.test("skill-bank-empty")).slice(-1)).toEqual(["[off <download>Import from a source] [off <clipboard-paste>Paste SKILL.md]"]);
  await empty.press("skill-paste-empty");
  await empty.press("skill-import-empty");
  expect(screen.queryByRole("dialog")).toBeNull();
  cleanup();

  const hidden = skillBank();
  hidden.on("GET /settings/skills", refused("Only the team reads the bank."));
  await openBank();
  expect(seen(screen.getByTestId("skill-bank-panel"))).toEqual(["<library> Only the team reads the bank."]);
});

it("an extension adds its own lines to the menu of a skill and of a folder, handed what it was opened on", async () => {
  const bank = aBank();
  const asked: unknown[] = [];
  serveExtensions(bank, [anExtension("demo", [at("skill/menu", "action", "share", { label: "Share it" })])], { demo: { share: (context: { entity?: unknown }) => void asked.push(context.entity) } });
  const page = await openBank();
  expect(await page.menu("unslop", "Share it")).toEqual(["[<pencil> Rename F2]", "[<folder-input> Move to…]", "[<copy> Copy id]", "[<download> Export .zip]", "---", "Demo", "[SShare it]", "---", "[<trash2> Delete… ⌫]"]);
  await page.menu("Coding", "Share it");
  expect(asked).toEqual([{ kind: "skill", id: "s3", name: "unslop", attributes: {} }, { kind: "skill_folder", id: "f1", name: "Coding", attributes: {} }]);
});
