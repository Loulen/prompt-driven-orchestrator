/** A new skill from the text of its SKILL.md, with the files that go with it. */
import { cleanup, fireEvent, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";
import { resetToasts } from "../shared/ui/toast";
import { type Asked, later, settle, Status } from "../test/daemon";
import { seen } from "../test/seen";
import { aFolder, aSkill, openBank, skillBank, skillMd } from "../test/skillBank";
import { give, press, shown, type } from "../test/steps";

afterEach(() => {
  cleanup();
  localStorage.clear();
  resetModalFrameMemory();
  resetToasts();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const writes = (bank: ReturnType<typeof skillBank>) => bank.asked(/^(?!GET|POST .authorize)/);
const text = () => screen.getByTestId<HTMLTextAreaElement>("paste-skill-text");
const part = (id: string) => (shown(id) ? seen(screen.getByTestId(id), { sr: false }) : null);
const create = () => seen(screen.getByTestId("paste-skill-create"))[0];
/** The five checks, `v` passed, `x` failed, `.` waiting; and why it cannot be created. */
const checks = () => {
  const marks: Record<string, string> = { pass: "v", fail: "x", pending: ".", warn: "!" };
  const icons: Record<string, string> = { pass: "<check>", fail: "<x>" };
  const all = [...screen.getByTestId("paste-skill-checks").children] as HTMLElement[];
  for (const el of all) expect([el.dataset.testid, seen(el)[0].startsWith(icons[el.dataset.state!] ?? el.textContent!)]).toEqual([el.dataset.testid, true]);
  return [all.map((el) => marks[el.dataset.state!]).join(""), ...all.filter((el) => el.dataset.state === "fail").map((el) => el.textContent), part("paste-skill-reason")?.[0] ?? null];
};
/** The popup over a bank of two folders and one skill, opened on the folder that skill is in. */
async function onPaste(more: Parameters<typeof skillBank>[0] = {}) {
  const bank = skillBank({ folders: [aFolder("f1", "Coding"), aFolder("f2", "Review", "f1")], skills: [aSkill("s1", "tdd", "f1"), aSkill("s8", "Plan", "f1")], ...more });
  const page = await openBank();
  await page.press(page.row("Coding"));
  const open = async () => {
    await page.press("skill-add");
    await page.press(screen.getByRole("menuitem", { name: /Paste/ }));
  };
  await open();
  return { bank, page, open };
}
const file = (name: string, content = "x") => new File([content], name, { type: "text/plain" });
const drag = (...files: (File | string)[]) => {
  const all = files.map((f) => (typeof f === "string" ? new File([], f) : f));
  return { types: ["Files"], files: all, items: all.map(({ name }, i) => ({ kind: "file", webkitGetAsEntry: () => ({ isDirectory: typeof files[i] === "string", name }) })) };
};
const drop = async (...files: (File | string)[]) => {
  fireEvent.drop(screen.getByTestId("paste-skill-modal"), { dataTransfer: drag(...files) });
  await settle();
};

it("the popup opens on the text, in the folder one stands in, with nothing to create yet", async () => {
  const { page } = await onPaste();
  expect([document.activeElement === text(), seen(screen.getByRole("dialog"), { sr: false }), text().placeholder, checks()]).toEqual([
    true,
    [
      "<clipboard-paste>",
      "New skill from SKILL.md",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close paste popup]",
      "{bad SKILL.md text: (---",
      "name: my-skill",
      "description: What it does, when to use it.",
      "---",
      "# My skill",
      "Instructions…)}",
      "<square> Files · drop files anywhere in this window (a SKILL.md replaces the text above), or [<folder-open>Browse…]",
      "Files are stored next to SKILL.md and travel with the skill. You can edit them as plain text once the skill exists.",
      "Checks",
      "<x> No frontmatter block",
      "name kebab-case",
      "description present",
      "Body is not empty",
      "Name unique in the bank",
      "Will appear as",
      "(name)",
      "(description)",
      "Folder",
      "<folder> {Folder: Root of the bank | (Coding) | Coding / Review}",
      "Validated as you type · nothing touches disk until Create",
      "[Cancel] [off Create skill]",
    ],
    "---\nname: my-skill\ndescription: What it does, when to use it.\n---\n\n# My skill\n\nInstructions…",
    ["x....", "No frontmatter block", null],
  ]);
  // Its size and its zoom are remembered for this window alone.
  await page.press(screen.getByTestId("modal-zoom-in"));
  expect(Object.keys(localStorage)).toEqual(["pdo.modal.paste-skill"]);
  await page.press(button("Cancel"));
  expect(shown("paste-skill-modal")).toBe(false);
});

it("the text is checked as it is typed, five checks and the first reason that stops it", async () => {
  const { page } = await onPaste();
  const cases: Record<string, string> = {
    "blank": "  \n",
    "no block": "# Just a body",
    "a block never closed": "---\nname: grill\n",
    "a fence with something after": "--- yaml\nname: grill\n---\nBody",
    "nothing in it": "---\n---\nBody",
    "no description": "---\nname: grill\n---\nBody",
    "no body": "---\nname: grill\ndescription: Asks.\n---\n  \n",
    "capitals": skillMd("Grill"),
    "a space": skillMd("grill me"),
    "two hyphens": skillMd("grill--me"),
    "a hyphen first": skillMd("-grill"),
    "a hyphen last": skillMd("grill-"),
    "an underscore": skillMd("grill_me"),
    "several things": "---\nname: Grill\n---\n",
    "the bank has it, in other letters": skillMd("plan"),
    "the bank has it, and no description": "---\nname: tdd\n---\nBody",
    "digits and hyphens": skillMd("a1-b2-3"),
    "leading lines, Windows ends": "\n\n---\r\nname: grill\r\ndescription: Asks.\r\n---\r\nBody\r\n",
  };
  const got: Record<string, unknown> = {};
  for (const [name, typed] of Object.entries(cases)) {
    await type(text(), typed);
    got[name] = [...checks(), text().getAttribute("aria-invalid"), create()];
  }
  expect(got).toEqual({
    blank: ["x....", "No frontmatter block", null, "true", "[off Create skill]"],
    "no block": ["x....", "No frontmatter block", "Cannot create. The text has no frontmatter block (`---` … `---`). The harness would ignore this skill, so nothing was written.", "true", "[off Create skill]"],
    "a block never closed": ["x....", "No frontmatter block", "Cannot create. The text has no frontmatter block (`---` … `---`). The harness would ignore this skill, so nothing was written.", "true", "[off Create skill]"],
    "a fence with something after": ["x....", "No frontmatter block", "Cannot create. The text has no frontmatter block (`---` … `---`). The harness would ignore this skill, so nothing was written.", "true", "[off Create skill]"],
    "nothing in it": ["vxxv.", "name missing", "description missing", "Cannot create. The frontmatter has no `name`. The harness would ignore this skill, so nothing was written.", "true", "[off Create skill]"],
    "no description": ["vvxvv", "description missing", "Cannot create. The frontmatter has no `description`. The harness would ignore this skill, so nothing was written.", "true", "[off Create skill]"],
    "no body": ["vvvxv", "Body is empty", "Cannot create. The body after the frontmatter is empty. Nothing was written.", "true", "[off Create skill]"],
    capitals: ["vxvvv", "name is not kebab-case", "Cannot create. `name: Grill` is not kebab-case (lowercase letters, digits, single hyphens). Nothing was written.", "true", "[off Create skill]"],
    "a space": ["vxvvv", "name is not kebab-case", "Cannot create. `name: grill me` is not kebab-case (lowercase letters, digits, single hyphens). Nothing was written.", "true", "[off Create skill]"],
    "two hyphens": ["vxvvv", "name is not kebab-case", "Cannot create. `name: grill--me` is not kebab-case (lowercase letters, digits, single hyphens). Nothing was written.", "true", "[off Create skill]"],
    "a hyphen first": ["vxvvv", "name is not kebab-case", "Cannot create. `name: -grill` is not kebab-case (lowercase letters, digits, single hyphens). Nothing was written.", "true", "[off Create skill]"],
    "a hyphen last": ["vxvvv", "name is not kebab-case", "Cannot create. `name: grill-` is not kebab-case (lowercase letters, digits, single hyphens). Nothing was written.", "true", "[off Create skill]"],
    "an underscore": ["vxvvv", "name is not kebab-case", "Cannot create. `name: grill_me` is not kebab-case (lowercase letters, digits, single hyphens). Nothing was written.", "true", "[off Create skill]"],
    "several things": ["vxxxv", "name is not kebab-case", "description missing", "Body is empty", "Cannot create. `name: Grill` is not kebab-case (lowercase letters, digits, single hyphens). Nothing was written.", "true", "[off Create skill]"],
    "the bank has it, in other letters": ["vvvvx", "Name already taken", "Name already taken. `Plan` exists (names are case-insensitive). Rename in the frontmatter, or open the existing skill.", "true", "[off Create skill]"],
    "the bank has it, and no description": ["vvxvx", "description missing", "Name already taken", "Cannot create. The frontmatter has no `description`. The harness would ignore this skill, so nothing was written.", "true", "[off Create skill]"],
    "digits and hyphens": ["vvvvv", null, null, "[Create skill]"],
    "leading lines, Windows ends": ["vvvvv", null, null, "[Create skill]"],
  });
  // What the harness will read of it.
  const reads: Record<string, string> = {
    "quoted": "---\nname: \"grill\"\ndescription: 'Asks: a lot.'\n---\nB",
    "one quote only": "---\nname: grill\ndescription: \"Asks\n---\nB",
    "folded": "---\nname: grill\ndescription: >\n  Asks\n  a lot.\n\n  Really.\nother: 1\n---\nB",
    "kept lines": "---\ndescription: |-\n  Asks\n  a lot.\nname: grill\n---\nB",
    "kept lines, as « | » has it": "---\ndescription: |\n  Asks\n  a lot.\nname: grill\n---\nB",
    "under its key": "---\nname: grill\ndescription:\n  Asks\n  a lot.\n---\nB",
    "comments, nesting, noise": "---\n# a comment\nname: grill\nmeta:\n  description: not this one\n  name: nor this\nnoise\ndescription: This one.\n\n---\nB",
  };
  const preview: Record<string, unknown> = {};
  for (const [name, typed] of Object.entries(reads)) {
    await type(text(), typed);
    preview[name] = part("paste-skill-preview");
  }
  expect(preview).toEqual({
    quoted: ["grill", "Asks: a lot."],
    "one quote only": ["grill", "\"Asks"],
    folded: ["grill", "Asks a lot. Really."],
    "kept lines": ["grill", "Asks", "a lot."],
    "kept lines, as « | » has it": ["grill", "Asks", "a lot."],
    "under its key": ["grill", "Asks a lot."],
    "comments, nesting, noise": ["grill", "This one."],
  });
  expect(page.test("paste-skill-create")).toBeEnabled();
});

it("a skill is created in the folder chosen, and opens on its text; a refusal shows on the check it is about", async () => {
  const { bank, page, open } = await onPaste();
  bank.skills.push(aSkill("s9", "late", null)); // someone else, since the page was read
  await type(text(), skillMd("late"));
  await page.press("paste-skill-create");
  const taken = [checks(), create()];
  await type(text(), skillMd("later"));
  const free = [checks(), create()];
  const refusals: unknown[] = [];
  for (const code of ["no_frontmatter", "malformed_frontmatter", "missing_name", "name_not_kebab_case", "empty_label", "missing_description", "empty_body", "quota", undefined]) {
    bank.on("POST /settings/skills", new Status(400, { error: `refused: ${code}`, code }));
    await page.press("paste-skill-create");
    refusals.push([code, checks()[0], checks().at(-1), create()]);
    expect(checks()).not.toContain("");
    await type(text(), `${text().value} `);
  }
  bank.on("POST /settings/skills", new Status(409, { error: "taken", code: "duplicate_name" }));
  await page.press("paste-skill-create");
  refusals.push(["409", checks()[0], checks().at(-1)]);
  await type(text(), `${text().value} `);
  expect([taken, free, refusals]).toEqual([
    [["vvvvx", "Name already taken", "Name already taken. `late` exists (names are case-insensitive). Rename in the frontmatter, or open the existing skill."], "[off Create skill]"],
    [["vvvvv", null], "[Create skill]"],
    [
      ["no_frontmatter", "xvvvv", "Cannot create. refused: no_frontmatter", "[off Create skill]"],
      ["malformed_frontmatter", "xvvvv", "Cannot create. refused: malformed_frontmatter", "[off Create skill]"],
      ["missing_name", "vxvvv", "Cannot create. refused: missing_name", "[off Create skill]"],
      ["name_not_kebab_case", "vxvvv", "Cannot create. refused: name_not_kebab_case", "[off Create skill]"],
      ["empty_label", "vxvvv", "Cannot create. refused: empty_label", "[off Create skill]"],
      ["missing_description", "vvxvv", "Cannot create. refused: missing_description", "[off Create skill]"],
      ["empty_body", "vvvxv", "Cannot create. refused: empty_body", "[off Create skill]"],
      ["quota", "vvvvv", "Cannot create. refused: quota", "[off Create skill]"],
      [undefined, "vvvvv", "Cannot create. refused: undefined", "[off Create skill]"],
      ["409", "vvvvx", "Name already taken. `later` exists (names are case-insensitive). Rename in the frontmatter, or open the existing skill."],
    ],
  ]);

  const wait = later(null);
  bank.on("POST /settings/skills", async (asked: Asked) => (await wait.answer(), bank.routes["POST /settings/skills"](asked)));
  await type("paste-skill-folder", "");
  await page.press("paste-skill-create");
  const during = [create(), writes(bank).length];
  await page.press("paste-skill-create");
  wait.release();
  await settle();
  expect([during, writes(bank).length, shown("paste-skill-modal"), page.tree(), page.detail().slice(0, 6), writes(bank).at(-1)]).toEqual([
    ["[off Creating…]", 12],
    12,
    false,
    ["+ Coding 2", "late", "> later"],
    ["later", "id made-1[<copy> Copy id]", "Does later.", "0 files updated 1 d ago created by paste referenced by 0 tiers", "[<pencil>Rename] [<folder-input>Move to…] [<trash2>Delete…]", "[on SKILL.md] [Files · 0]"],
    "POST /settings/skills {\"content\":\"---\\nname: later\\ndescription: Does later.\\n---\\n# later\\n          \",\"folder_id\":null}",
  ]);
  await open();
  expect(screen.getByTestId<HTMLSelectElement>("paste-skill-folder").value).toBe("");
});

it("files are dropped anywhere on the popup, picked, or taken from the daemon's machine, and wait for Create", async () => {
  const { bank, page } = await onPaste();
  const surface = page.test("paste-skill-modal");
  fireEvent.dragEnter(surface, { dataTransfer: drag(file("a"), file("b")) });
  const over = part("skill-drop-overlay");
  fireEvent.dragLeave(surface, { dataTransfer: drag(file("a")) });
  expect([over, part("skill-drop-overlay")]).toEqual([["Drop to attach 2 files", "A SKILL.md replaces the skill text · folders are refused"], null]);
  await drop(file("run.sh", "echo"), "docs", file("notes.md", "a note"));
  const dropped = [part("paste-skill-files"), part("paste-skill-preview")];
  await give("paste-skill-drop-input", file("run.sh", "echo again"));
  const first = [dropped, part("paste-skill-files"), seen(page.test("paste-skill-drop"), { sr: false }), create()];
  await page.press(button("Browse…"));
  for (const name of ["SKILL.md", "notes.md"]) await page.press(screen.getAllByTestId("skill-file-browse-entry").find((el) => el.title === name)!);
  expect(screen.getByTestId("skill-file-browse-backdrop")).toHaveClass("z-[70]"); // over the popup, not under it
  await press("Escape", {}, screen.getByTestId("skill-file-browse-modal"));
  const closed = [shown("skill-file-browse-modal"), shown("paste-skill-modal"), shown("paste-skill-discard-prompt")];
  await page.press(button("Browse…"));
  for (const name of ["SKILL.md", "notes.md"]) await page.press(screen.getAllByTestId("skill-file-browse-entry").find((el) => el.title === name)!);
  await page.press("skill-file-browse-select");
  expect([first, closed, part("paste-skill-files")]).toEqual([
    [
      [
        ["<file-text> run.sh to upload 4 B [<x> Remove run.sh]", "<file-text> notes.md to upload 6 B [<x> Remove notes.md]", "<folder> docs/ refused Drop files, not folders [<x> Dismiss docs/]"],
        ["(name)", "(description)", "+ 2 files"],
      ],
      ["<file-text> run.sh replaces 10 B [<x> Remove run.sh]", "<file-text> notes.md to upload 6 B [<x> Remove notes.md]"],
      ["<square> Files · 2 · drop more anywhere, or [<folder-open>Browse…]"],
      "[off Create skill + 2 files]",
    ],
    [false, true, false],
    ["<file-text> run.sh replaces 10 B [<x> Remove run.sh]", "<file-text> notes.md replaces [<x> Remove notes.md]", "<folder> SKILL.md refused Paste its text above, or drop it from your desktop [<x> Dismiss SKILL.md]"],
  ]);
  await page.press(button("Dismiss SKILL.md"));
  await page.press(button("Remove notes.md"));
  expect([part("paste-skill-files"), create(), seen(page.test("paste-skill-modal"), { sr: false }).filter((line) => /uploaded after|\+ 1 file/.test(line)), writes(bank)]).toEqual([["<file-text> run.sh replaces 10 B [<x> Remove run.sh]"], "[off Create skill + 1 file]", ["1 file · 10 B · uploaded after Create, in this order", "+ 1 file", "[Cancel] [off Create skill + 1 file]"], []]);
  // Created, the skill gets a copy of what was picked on the daemon's machine, under its name.
  await type(text(), skillMd("grill"));
  await page.press(button("Browse…"));
  await page.press(screen.getAllByTestId("skill-file-browse-entry").find((el) => el.title === "notes.md")!);
  await page.press("skill-file-browse-select");
  await page.press("paste-skill-create");
  expect([shown("paste-skill-modal"), writes(bank).slice(1)]).toEqual([false, ["POST /settings/skills/made-1/files {}", 'POST /settings/skills/made-1/files {"from_path":"/home/me/notes.md","path":"notes.md"}']]);
});

it("a SKILL.md dropped takes the place of the text, never a row, and can be taken back", async () => {
  const { page } = await onPaste();
  await type(text(), "typed before");
  await drop(file("SKILL.md", skillMd("grill")), file("a.md"));
  const dropped = [text().value, part("paste-skill-replaced"), checks()[0], part("paste-skill-files")];
  await drop(file("SKILL.md", skillMd("plan")));
  const kept = await press("z", { ctrlKey: true }, text());
  const back = [kept, text().value, part("paste-skill-replaced"), await press("z", { ctrlKey: true }, text())];
  await drop(file("SKILL.md", skillMd("ship")));
  await page.press("paste-skill-undo-replace");
  const again = [text().value, part("paste-skill-replaced")];
  await drop(file("SKILL.md", skillMd("ship")));
  await type(text(), skillMd("shipped"));
  expect([dropped, back, again, part("paste-skill-replaced")]).toEqual([
    ["---\nname: grill\ndescription: Does grill.\n---\n# grill\n", ["Replaced by dropped SKILL.md · [⌘Z to undo]"], "vvvvv", ["<file-text> a.md to upload 1 B [<x> Remove a.md]"]],
    [false, "typed before", null, true],
    ["typed before", null],
    null,
  ]);
});

it("once the skill is created its files go up one by one, in order, and it opens on them", async () => {
  const { bank, page } = await onPaste();
  await type(text(), skillMd("grill"));
  await drop(file("a.md", "aaa"), file("b.md", "b"));
  const upload = bank.routes["POST /settings/skills/*/files"];
  const gates = [later(null), later(null)];
  let n = 0;
  bank.on("POST /settings/skills/*/files", async (asked: Asked) => (await gates[n++].answer(), upload(asked)));
  await page.press("paste-skill-create");
  const screens = [];
  const look = () => [part("paste-skill-files"), part("paste-skill-footer"), page.test("paste-skill-modal").getAttribute("aria-busy")];
  screens.push(look());
  await press("Escape");
  await page.press(button("Close paste popup"));
  expect([shown("paste-skill-modal"), (page.test("paste-skill-done") as HTMLButtonElement).disabled, text().readOnly, seen(page.test("paste-skill-drop"), { sr: false }), page.test("paste-skill-drop").tabIndex, page.test("paste-skill-drop").getAttribute("aria-disabled")]).toEqual([true, true, true, ["<square> Files · 2 [off <folder-open>Browse…]"], -1, "true"]);
  gates[0].release();
  await settle();
  screens.push(look());
  gates[1].release();
  await settle();
  expect([screens, shown("paste-skill-modal"), page.detail().slice(0, 1), screen.getAllByTestId("skill-file-row").map((el) => el.dataset.path), page.tree(), writes(bank).map((line) => line.slice(0, 40))]).toEqual([
    [
      [["<file-text> a.md uploading 3 B", "<file-text> b.md to upload 1 B"], ["Uploading 1 / 2 · the skill already exists in the bank"], "true"],
      [["<file-text> a.md uploaded 3 B", "<file-text> b.md uploading 1 B"], ["Uploading 2 / 2 · the skill already exists in the bank"], "true"],
    ],
    false,
    ["grill"],
    ["SKILL.md", "a.md", "b.md"],
    ["v Coding 3", "  + Review 0", "  > grill", "  Plan", "  tdd"],
    ["POST /settings/skills {\"content\":\"---\\nn", "POST /settings/skills/made-1/files {}", "POST /settings/skills/made-1/files {}"],
  ]);
});

it("a file that does not go up leaves the skill created: tried again, or left for later", async () => {
  const { bank, page } = await onPaste();
  await type(text(), skillMd("grill"));
  await drop(file("a.md", "aaa"), file("b.md"), file("c.md"));
  const upload = bank.routes["POST /settings/skills/*/files"];
  const wrong = new Set(["a.md", "c.md"]);
  bank.on("POST /settings/skills/*/files", (asked: Asked) => {
    const name = (asked.body as FormData).get("path") as string;
    return wrong.has(name) ? new Status(507, { error: `no room for ${name}` }) : upload(asked);
  });
  await page.press("paste-skill-create");
  const failed = [part("paste-skill-files"), part("paste-skill-upload-failed"), part("paste-skill-footer"), seen(page.test("paste-skill-modal"), { sr: false }).at(-1)];
  await page.press(screen.getAllByRole("button", { name: "Retry" })[0]);
  const still = part("paste-skill-files")![0];
  wrong.clear();
  await page.press(screen.getAllByRole("button", { name: "Retry" })[0]);
  await page.press(button("Skip"));
  expect([failed, still, part("paste-skill-files"), part("paste-skill-upload-failed"), page.tree()]).toEqual([
    [
      ["<file-text> a.md failed 507 · no room for a.md [Retry] [Skip]", "<file-text> b.md uploaded 1 B", "<file-text> c.md failed 507 · no room for c.md [Retry] [Skip]"],
      ["Skill created. 2 of 3 files did not upload. Retry, or skip it and add it later from the skill’s Files tab."],
      ["The skill already exists in the bank"],
      "[Done]",
    ],
    "<file-text> a.md failed 507 · no room for a.md [Retry] [Skip]",
    ["<file-text> a.md uploaded 3 B", "<file-text> b.md uploaded 1 B", "<file-text> c.md skipped 1 B"],
    null,
    ["> + Coding 2"],
  ]);
  // Escape is « Done » from there on.
  await press("Escape");
  expect([shown("paste-skill-modal"), screen.getAllByTestId("skill-file-row").map((el) => el.dataset.path), screen.queryByTestId("skill-toast")?.textContent]).toEqual([false, ["SKILL.md", "b.md", "a.md"], undefined]);
});

it("a skill whose only file was left out opens on its text", async () => {
  const { bank, page } = await onPaste();
  await type(text(), skillMd("grill"));
  await drop(file("a.md", "a".repeat(1100)));
  expect(part("paste-skill-files")).toEqual(["<file-text> a.md to upload 1.1 KB [<x> Remove a.md]"]);
  bank.on("POST /settings/skills/*/files", new Status(507, { error: "no room" }));
  await page.press("paste-skill-create");
  expect(part("paste-skill-upload-failed")).toEqual(["Skill created. 1 of 1 file did not upload. Retry, or skip it and add it later from the skill’s Files tab."]);
  await page.press(button("Skip"));
  await page.press("paste-skill-done");
  expect([shown("paste-skill-modal"), page.detail()[0], page.detail().find((line) => line.includes("SKILL.md]"))]).toEqual([false, "grill", "[on SKILL.md] [Files · 0]"]);
});

it("what was typed or attached is not thrown away without a word", async () => {
  const { page, open } = await onPaste();
  const asked: (string[] | null)[] = [];
  const ask = async (how: () => unknown) => {
    await how();
    asked.push(part("paste-skill-discard-prompt"));
  };
  await type(text(), "a");
  await ask(() => press("Escape"));
  await page.press(button("Keep editing"));
  await ask(() => {});
  await drop(file("a.md"));
  await ask(() => page.press(button("Close paste popup")));
  await type(text(), " "); // back to typing: the question goes
  await ask(() => {});
  await ask(() => page.press(button("Cancel")));
  await page.press("paste-skill-discard");
  expect([asked, shown("paste-skill-modal")]).toEqual([[["Discard the pasted text?"], null, ["Discard the pasted text and files?"], null, ["Discard the attached files?"]], false]);
  await open();
  expect([text().value, part("paste-skill-files")]).toEqual(["", null]);
  await press("Escape");
  expect(shown("paste-skill-modal")).toBe(false);
});
