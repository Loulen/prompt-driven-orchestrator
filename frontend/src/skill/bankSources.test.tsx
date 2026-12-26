/** Skills that come from elsewhere: a repository scanned, a folder that follows its source, a zip. */
import { cleanup, fireEvent, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { SkillFolder } from "../shared/generated/SkillFolder";
import { resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";
import { resetToasts } from "../shared/ui/toast";
import { type Asked, later, settle, Status } from "../test/daemon";
import { seen } from "../test/seen";
import { aFolder, aSkill, openBank, skillBank } from "../test/skillBank";
import { give, press, shown, type, write, why } from "../test/steps";
import type { SkillScanResult } from "./model/skill";
import { parseSkillSource } from "./model/skillSource";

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
const writes = (bank: ReturnType<typeof skillBank>) => bank.asked(/^(?!GET|POST .authorize)/).map((line) => line.replace(/scan-?[\w-]{8,}/g, "SCAN"));
const toast = () => screen.queryByTestId("skill-toast")?.textContent ?? null;
const box = (name: string) => screen.getByRole<HTMLInputElement>("checkbox", { name });
/** What a part of the popup shows, `null` when it is not there. */
const part = (id: string) => (shown(id) ? seen(screen.getByTestId(id), { sr: false }) : null);

type Found = SkillScanResult["candidates"][number];
const found = (name: string, status: Found["status"] = "new", more: object = {}) =>
  ({ status, path: `skills/${name}`, name, description: `Does ${name}.`, valid: status !== "invalid", file_count: 0, ...more }) as Found;
const SOURCE = "https://github.com/acme/skills/tree/main/skills";
const scanOf = (candidates: Found[], more: Partial<SkillScanResult> = {}, source = SOURCE): SkillScanResult => {
  const parsed = parseSkillSource(source)!;
  return { scan_id: "the-scan", commit: "0123456789abcdef", candidates, elsewhere: [], elsewhere_count: 0, source: { ...parsed, suggested_folder: parsed.suggestedFolder }, ...more } as unknown as SkillScanResult;
};
/** The popup over a bank of two folders and one skill, `tdd` in the first; `scan` is what its source holds. */
async function onImport(scan: unknown = scanOf([]), more: Parameters<typeof skillBank>[0] = {}) {
  const bank = skillBank({ folders: [aFolder("f1", "Coding"), aFolder("f2", "Old", "f1")], skills: [aSkill("s1", "tdd", "f1")], ...more });
  bank.on("POST /settings/skills/scan", scan);
  bank.on("POST /settings/skills/scan/*/cancel", { cancelled: true });
  bank.on("POST /settings/skills/import", ({ body }: Asked) => {
    const { folder, items } = body as { folder: { id?: string; name?: string; parent_id?: string | null }; items: { path: string; name?: string }[] };
    const into = folder.id ? bank.folders.find((f) => f.id === folder.id)! : aFolder("new", folder.name!, folder.parent_id);
    if (!folder.id) bank.folders.push(into);
    const imported = items.map(({ path, name = path.split("/").at(-1)! }) => ({ path, action: "import", skill: aSkill(`of-${name}`, name, into.id) }));
    bank.skills.push(...imported.map((row) => row.skill));
    return { folder: into, imported, failed: [], commit: "0123456789abcdef" };
  });
  const page = await openBank();
  await page.press("skill-add");
  await page.press(screen.getByRole("menuitem", { name: /Import from a source/ }));
  return { bank, page };
}
const scanFrom = async (source = SOURCE) => {
  await type("import-source-input", source);
  await press("Enter", {}, screen.getByTestId("import-source-input"));
};

it("the source is read as it is typed: what will be cloned, and the folder it will fill", async () => {
  const { bank, page } = await onImport();
  expect([document.activeElement === page.test("import-source-input"), seen(screen.getByRole("dialog"))]).toEqual([
    true,
    [
      "<download>",
      "Import skills from a source",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close import popup]",
      "Source",
      "<git-branch> {Source: (https://github.com/owner/repo/tree/main/skills · git@… · /a/local/folder)} [<hard-drive>Browse local…]",
      "Accepted: a GitHub repo URL (root, branch, or /tree/<branch>/<path>), an SSH URL, or a local folder. The daemon clones shallow with your git credentials and scans every folder holding a SKILL.md. Nothing is written to the bank until you pick skills.",
      "How it works",
      "Point at a source",
      "Scan finds every SKILL.md",
      "Check the skills to import",
      "They land in a folder named after the source",
      "Into folder",
      "<folder> {Into folder: (Root of the bank) | Coding | Coding / Old}",
      "A new folder named after the source will be created here.",
      "Enter to scan · nothing touches disk until Import",
      "[Cancel] [off Scan source]",
    ],
  ]);
  const chips: Record<string, string[] | null> = {};
  for (const text of [
    "https://github.com/acme/skills", "https://github.com/acme/skills.git", "https://github.com/acme/skills/tree/main/skills/coding/?tab=x#top", "https://github.com/acme/skills/blob/v2/skills/tdd/SKILL.md", "https://gitlab.com/acme/skills/-/tree/dev", "http://git.local/acme/skills/issues",
    "https://github.com/acme/skills/tree", "git@github.com:acme/skills.git", "ssh://git@host:22/acme/skills.git", "file:///srv/skills.git", "/srv/skills/", "~/skills", "/",
    "github.com/acme/skills", "https://github.com/acme", "ftp://host/acme/skills", "git@github.com:", "   ",
  ]) {
    await type("import-source-input", text);
    chips[text] = part("import-source-chips");
    expect([text, (page.test("import-scan") as HTMLButtonElement).disabled]).toEqual([text, chips[text] === null]);
  }
  expect(chips).toEqual({
    "https://github.com/acme/skills": ["repo acme/skills folder acme/skills"],
    "https://github.com/acme/skills.git": ["repo acme/skills folder acme/skills"],
    "https://github.com/acme/skills/tree/main/skills/coding/?tab=x#top": ["repo acme/skills ref main path skills/coding folder acme/skills · coding"],
    "https://github.com/acme/skills/blob/v2/skills/tdd/SKILL.md": ["repo acme/skills ref v2 path skills/tdd folder acme/skills · tdd"],
    "https://gitlab.com/acme/skills/-/tree/dev": ["repo acme/skills ref dev folder acme/skills"],
    "http://git.local/acme/skills/issues": ["repo acme/skills folder acme/skills"],
    "https://github.com/acme/skills/tree": ["repo acme/skills folder acme/skills"],
    "git@github.com:acme/skills.git": ["repo acme/skills folder acme/skills"],
    "ssh://git@host:22/acme/skills.git": ["repo acme/skills folder acme/skills"],
    "file:///srv/skills.git": ["repo skills folder skills"],
    "/srv/skills/": ["folder skills folder skills"],
    "~/skills": ["folder skills folder skills"],
    "/": ["folder folder folder folder"],
    "github.com/acme/skills": null,
    "https://github.com/acme": null,
    "ftp://host/acme/skills": null,
    "git@github.com:": null,
    "   ": null,
  });
  await press("Enter", {}, page.test("import-source-input"));
  await page.press("modal-zoom-in");
  expect([writes(bank), Object.keys(localStorage)]).toEqual([[], ["pdo.modal.import-skills"]]);
  await page.press("import-cancel");
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("a source already used is one click away, a local one is picked in the explorer, and both end in the field", async () => {
  const at = "2026-11-08T12:00:00Z";
  const { bank, page } = await onImport();
  await page.press("import-cancel");
  bank.on("GET /settings/skills/sources/recent", { sources: [
    { url: "https://github.com/acme/skills", ref: "main", path: "skills", last_used_at: at, folder_name: "acme/skills · skills" },
    { url: "https://github.com/acme/skills", ref: null, path: "docs", last_used_at: at },
    { url: "https://github.com/acme/other", ref: null, path: "", last_used_at: at }, { url: "git@github.com:acme/skills.git", ref: null, path: "", last_used_at: at }, { url: "/home/me/skills", ref: null, path: "", last_used_at: at },
  ] });
  await page.press("skill-add");
  await page.press(screen.getByRole("menuitem", { name: /Import from a source/ }));
  const rows = [...page.test("import-recent-sources").querySelectorAll("button")];
  const field = () => page.test("import-source-input") as HTMLInputElement;
  const filled = [];
  for (const row of rows) {
    await page.press(row);
    filled.push(field().value);
  }
  expect([part("import-recent-sources"), filled, document.activeElement === field()]).toEqual([
    [
      "[github.com/acme/skills/skills · main · 2 d ago in bank as “acme/skills · skills”]",
      "[github.com/acme/skills/docs · 2 d ago]",
      "[github.com/acme/other · 2 d ago]",
      "[git@github.com:acme/skills.git · 2 d ago]",
      "[<folder> ~/skills · 2 d ago]",
    ],
    ["https://github.com/acme/skills/tree/main/skills", "https://github.com/acme/skills/tree/main/docs", "https://github.com/acme/other", "git@github.com:acme/skills.git", "/home/me/skills"],
    true,
  ]);
  await page.press("import-browse-local");
  expect(screen.getByText("Choose a local folder of skills")).toBeInTheDocument();
  await press("Escape", {}, screen.getByTestId("import-browse-modal"));
  expect([shown("import-browse-modal"), shown("import-skills-modal"), document.activeElement === field()]).toEqual([false, true, true]);
  await page.press("import-browse-local");
  await page.press(screen.getAllByTestId("import-browse-entry").find((el) => el.title === "work")!);
  await page.press("import-browse-select");
  expect(field().value).toBe("/home/me/work");
});

it("a scan tells what it does and is given up by its button or by Escape, its late answer left out", async () => {
  const slow = later(scanOf([found("grill")]));
  const { bank, page } = await onImport(slow.answer);
  await type("import-source-input", "https://github.com/acme/skills");
  await page.press("import-scan"); // the button does what Enter does
  const waiting = seen(screen.getByRole("dialog"), { sr: false });
  await page.press("import-cancel-scan");
  slow.release();
  await settle();
  expect([waiting, page.test("import-skills-modal").dataset.step, writes(bank).map((line) => line.replace(/"scan_id":"[^"]*"/, '"scan_id":"SCAN"').replace(/scan\/[^/]+\/cancel/, "scan/SCAN/cancel"))]).toEqual([
    [
      "<download>",
      "Import skills from a source",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close import popup]",
      "Source",
      "<git-branch> {off Source: https://github.com/acme/skills} [off <hard-drive>Browse local…]",
      "Cloning acme/skills@default branch (shallow, depth 1)…",
      "Uses your git credentials · scanning starts when the clone lands",
      "[Cancel scan]",
      "How it works",
      "Point at a source",
      "Scan finds every SKILL.md",
      "Check the skills to import",
      "They land in a folder named after the source",
      "Into folder",
      "<folder> {off Into folder: (Root of the bank) | Coding | Coding / Old}",
      "A new folder acme/skills will be created here; you can rename it after.",
      "Esc cancels the scan",
      "[Cancel] [off Scanning…]",
    ],
    "source",
    ["POST /settings/skills/scan {\"scan_id\":\"SCAN\",\"source\":\"https://github.com/acme/skills\"}", "POST /settings/skills/scan/SCAN/cancel"],
  ]);
  bank.on("POST /settings/skills/scan", () => new Promise(() => {}));
  await scanFrom("/home/me/skills");
  const local = part("import-scanning");
  await press("Escape");
  expect([local, page.test("import-skills-modal").dataset.step, bank.asked(/cancel/).length]).toEqual([["Scanning ~/skills…", "Uses your git credentials · scanning starts when the clone lands", "[Cancel scan]"], "source", 2]);
  // One scan, one id: the daemon gives up the right one.
  const ids = bank.asked(/^POST .settings.skills.scan/).map((line) => /"scan_id":"([^"]+)"|scan\/([^/]+)\/cancel/.exec(line)!.slice(1).find(Boolean));
  expect([ids[0] === ids[1], ids[2] === ids[3], ids[0] === ids[2]]).toEqual([true, true, false]);
  await press("Escape");
  expect(shown("import-skills-modal")).toBe(false);
});

it("the skills found: the new ones ticked, those the bank has to be settled one by one, then imported in a folder of their own", async () => {
  const taken = { existing: { id: "s1", name: "tdd", folder_id: "f1", folder_name: "Coding" } };
  const { bank, page } = await onImport(scanOf([
    found("grill", "new", { file_count: 2 }), found("tdd", "name_taken", { file_count: 1, ...taken }), found("adr", "same_commit", { existing: { id: "s9", name: "adr", folder_id: "f2", folder_name: "Old" } }), found("odd", "invalid", { reason: "no description" }), found("unslop", "name_taken"),
  ]), { skills: [aSkill("s1", "tdd", "f1"), aSkill("s2", "unslop", "f1")] });
  await scanFrom();
  expect([seen(screen.getByRole("dialog"), { sr: false }), box("Select all valid skills").indeterminate]).toEqual([
    [
      "<download>",
      "Import skills from a source",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close import popup]",
      "<git-branch> https://github.com/acme/skills/tree/main/skills @ 0123456 [Change]",
      "{Select all valid skills} 5 skills found · 4 valid · 1 invalid · 1 already in bank",
      "<search> {Filter found skills: (Filter…)}",
      "[Select all valid] · [Deselect all]",
      "{on Import grill}",
      "grill new",
      "Does grill.",
      "skills/grill/SKILL.md · 2 reference files",
      "{on Import tdd}",
      "tdd name taken · in “Coding”",
      "Does tdd.",
      "skills/tdd/SKILL.md · 1 reference file",
      "[replace] [rename] [skip]",
      "{Import adr}",
      "adr same commit · already in “Old”",
      "Does adr.",
      "skills/adr/SKILL.md",
      "{off Import odd}",
      "odd not importable",
      "Invalid frontmatter: no description",
      "skills/odd/SKILL.md",
      "{on Import unslop}",
      "unslop name taken",
      "Does unslop.",
      "skills/unslop/SKILL.md",
      "[replace] [rename] [skip]",
      "Destination",
      "<folder-open> acme/skills · skills [<pencil> Rename destination folder]",
      "in {Into folder: (Root of the bank) | Coding | Coding / Old}",
      "New folder, tagged with this source and commit. Sub-paths are flattened: one skill = one row.",
      "Will import",
      "1 skill grill",
      "files SKILL.md + 2 reference files copied verbatim",
      "Not touched",
      "0 unchecked · 1 invalid · 1 already present at the same commit.",
      "Resolve the name already in the bank before importing: replace overwrites the content of the bank's skill (its id and referents stay), rename keeps both, skip leaves it out.",
      "Space toggles · ⌘A selects all valid · nothing touches disk until Import",
      "[Cancel] [off Import 1 skill]",
    ],
    true,
  ]);
  const side = () => ["import-summary", "import-not-touched"].flatMap((id) => part(id)!).concat(shown("import-unresolved") ? ["unresolved"] : [], seen(page.test("import-submit")));
  const pick = (name: string, how: string) => () => page.press(screen.getAllByRole("radio", { name: how }).find((el) => el.closest("li")!.dataset.testid === `import-candidate-${name}`)!);
  const steps: [string, () => unknown, unknown][] = [
    ["tdd takes the place of the bank's", pick("tdd", "replace"), ["2 skills grill · tdd", "1 replaced tdd", "files SKILL.md + 3 reference files copied verbatim", "0 unchecked · 1 invalid · 1 already present at the same commit.", "unresolved", "[off Import 2 skills]"]],
    ["unslop gets another name", async () => (await pick("unslop", "rename")(), expect(page.test("import-rename-unslop")).toHaveValue("unslop-acme")), [
      "3 skills grill · tdd · unslop-acme",
      "1 renamed unslop → unslop-acme",
      "1 replaced tdd",
      "files SKILL.md + 3 reference files copied verbatim",
      "0 unchecked · 1 invalid · 1 already present at the same commit.",
      "[Import 3 skills]",
    ]],
    ["one the bank has", () => type("import-rename-unslop", "TDD"), ["2 skills grill · tdd", "1 replaced tdd", "files SKILL.md + 3 reference files copied verbatim", "0 unchecked · 1 invalid · 1 already present at the same commit.", "unresolved", "[off Import 2 skills]"]],
    ["one of the same import", () => type("import-rename-unslop", "grill"), ["2 skills grill · tdd", "1 replaced tdd", "files SKILL.md + 3 reference files copied verbatim", "0 unchecked · 1 invalid · 1 already present at the same commit.", "unresolved", "[off Import 2 skills]"]],
    ["none", () => type("import-rename-unslop", "  "), ["2 skills grill · tdd", "1 replaced tdd", "files SKILL.md + 3 reference files copied verbatim", "0 unchecked · 1 invalid · 1 already present at the same commit.", "unresolved", "[off Import 2 skills]"]],
    ["a free one", () => type("import-rename-unslop", " unslop-too "), [
      "3 skills grill · tdd · unslop-too",
      "1 renamed unslop → unslop-too",
      "1 replaced tdd",
      "files SKILL.md + 3 reference files copied verbatim",
      "0 unchecked · 1 invalid · 1 already present at the same commit.",
      "[Import 3 skills]",
    ]],
    ["adr is ticked: it has to be settled too", () => page.press(box("Import adr")), [
      "3 skills grill · tdd · unslop-too",
      "1 renamed unslop → unslop-too",
      "1 replaced tdd",
      "files SKILL.md + 3 reference files copied verbatim",
      "0 unchecked · 1 invalid · 1 already present at the same commit.",
      "unresolved",
      "[off Import 3 skills]",
    ]],
    ["left out after all", pick("adr", "skip"), [
      "3 skills grill · tdd · unslop-too",
      "1 renamed unslop → unslop-too",
      "1 replaced tdd",
      "files SKILL.md + 3 reference files copied verbatim",
      "0 unchecked · 1 invalid · 1 already present at the same commit. The existing “adr” in “Old” stays as is.",
      "[Import 3 skills]",
    ]],
    ["grill is unticked", () => page.press(box("Import grill")), [
      "2 skills tdd · unslop-too",
      "1 renamed unslop → unslop-too",
      "1 replaced tdd",
      "files SKILL.md + 1 reference file copied verbatim",
      "1 unchecked · 1 invalid · 1 already present at the same commit. The existing “adr” in “Old” stays as is.",
      "[Import 2 skills]",
    ]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, side()]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  expect(part("import-resolution-unslop")).toEqual(["[replace] [on rename] [skip]", "as {New name for unslop: unslop-too } <check> free"]);
  await type("import-filter", "TOO");
  const none = part("import-candidates");
  await type("import-filter", "does adr");
  expect([none, screen.getAllByRole("listitem").filter((el) => el.dataset.status).map((el) => el.dataset.testid)]).toEqual([["No skill matches “TOO”."], ["import-candidate-adr"]]);
  await page.press("import-submit");
  expect([shown("import-skills-modal"), toast(), page.detail()[0], page.tree(), writes(bank).at(-1)]).toEqual([
    false,
    "Imported 2 skills into acme/skills · skills",
    "<folder>",
    ["> v acme/skills · skills 2", "  tdd", "  unslop-too", "+ Coding 2"],
    "POST /settings/skills/import {\"scan_id\":\"the-scan\",\"source\":\"https://github.com/acme/skills/tree/main/skills\",\"folder\":{\"name\":\"acme/skills · skills\",\"parent_id\":null},\"items\":[{\"path\":\"skills/tdd\",\"action\":\"replace\"},{\"path\":\"skills/unslop\",\"action\":\"rename\",\"name\":\"unslop-too\"}]}",
  ]);
});

it("the box at the head ticks every valid skill or none, and says when some are", async () => {
  const { page } = await onImport(scanOf([found("grill"), found("adr", "same_commit"), found("odd", "invalid"), found("plan")]));
  await scanFrom();
  const head = box("Select all valid skills");
  const says = () => `${head.indeterminate ? "some" : head.checked ? "all" : "none"}, ${head.title}: ${["grill", "adr", "odd", "plan"].filter((name) => box(`Import ${name}`).checked).join() || "-"} ${seen(page.test("import-submit"))[0]}`;
  const steps: [string, () => unknown, string][] = [
    ["found", () => {}, "some, Select all valid: grill,plan [Import 2 skills]"],
    ["the box, from some", () => page.press(head), "all, Deselect all: grill,adr,plan [off Import 2 skills]"],
    ["the box, from all", () => page.press(head), "none, Select all valid: - [off Import 0 skills]"],
    ["the box, from none", () => page.press(head), "all, Deselect all: grill,adr,plan [off Import 2 skills]"],
    ["one by hand", () => page.press(box("Import plan")), "some, Select all valid: grill,adr [off Import 1 skill]"],
    ["Deselect all", () => page.press("import-deselect-all"), "none, Select all valid: - [off Import 0 skills]"],
    ["one alone", () => page.press(box("Import plan")), "some, Select all valid: plan [Import 1 skill]"],
    ["Select all valid", () => page.press("import-select-all"), "all, Deselect all: grill,adr,plan [off Import 2 skills]"],
    ["Deselect all", () => page.press("import-deselect-all"), "none, Select all valid: - [off Import 0 skills]"],
    ["Cmd+A", () => press("a", { metaKey: true }, document.body), "all, Deselect all: grill,adr,plan [off Import 2 skills]"],
    ["Deselect all", () => page.press("import-deselect-all"), "none, Select all valid: - [off Import 0 skills]"],
    ["Ctrl+A in a field: its text", () => press("a", { ctrlKey: true }, page.test("import-filter")), "none, Select all valid: - [off Import 0 skills]"],
  ];
  const got: [string, string][] = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, says()]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  cleanup();
  const { page: none } = await onImport(scanOf([found("odd", "invalid"), found("bad", "invalid")]));
  await scanFrom();
  expect([box("Select all valid skills").checked, box("Select all valid skills").disabled, seen(none.test("import-submit"))]).toEqual([false, true, ["[off Import 0 skills]"]]);
});

it("where they land: a name and a parent of one's choice, or the folder that already has that name", async () => {
  const own = { url: "https://github.com/acme/skills", ref: "main", commit: "fedcba9876", path: "skills", imported_at: "2026-11-01T12:00:00Z" };
  const folders = [aFolder("f1", "Coding"), aFolder("f2", "acme/skills · skills", "f1", { source: own } as Partial<SkillFolder>), aFolder("f3", "plain")];
  const { bank, page } = await onImport(scanOf([found("grill")]), { folders });
  const into = page.test("import-parent-folder");
  expect(seen(into.closest("label")!)).toEqual(["<folder> {Into folder: (Root of the bank) | Coding | Coding / acme/skills · skills | plain}"]);
  await type(into, "f1");
  await scanFrom();
  const where = () => [part("import-folder-name") ?? part("import-into-existing"), part("import-folder-homonym"), seen(page.test("import-submit"))];
  const rename = async (to: string, leave: "Enter" | "blur") => {
    await page.press(button("Rename destination folder"));
    await write("import-folder-name-input", to, leave);
  };
  const steps: [string, () => unknown, unknown][] = [
    ["the parent chosen first has one of that name", () => {}, [
      ["acme/skills · skills"],
      ["A folder named “acme/skills · skills” already exists here (imported from a source). Importing would create a second one next to it. [Import into the existing folder] or rename the destination."],
      ["[Import 1 skill]"],
    ]],
    ["that one, then", () => page.press("import-use-existing"), [["Coding / acme/skills · skills"], null, ["[Import 1 skill]"]]],
    ["a new one after all", () => page.press("import-into-new"), [
      ["acme/skills · skills"],
      ["A folder named “acme/skills · skills” already exists here (imported from a source). Importing would create a second one next to it. [Import into the existing folder] or rename the destination."],
      ["[Import 1 skill]"],
    ]],
    ["at the root", () => type("import-parent-folder", ""), [["acme/skills · skills"], null, ["[Import 1 skill]"]]],
    ["a name taken there, by a plain folder", () => rename("Plain ", "Enter"), [["Plain"], ["A folder named “plain” already exists here. Importing would create a second one next to it. [Import into the existing folder] or rename the destination."], ["[Import 1 skill]"]]],
    ["no name", () => rename(" ", "blur"), [[], null, ["[off Import 1 skill]"]]],
    ["its own", () => rename("Team", "blur"), [["Team"], null, ["[Import 1 skill]"]]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, where()]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  await type("import-parent-folder", "f1");
  await page.press("import-submit");
  expect([page.tree(), writes(bank).at(-1)]).toEqual([
    ["+ Coding 2", "+ plain 0"],
    "POST /settings/skills/import {\"scan_id\":\"the-scan\",\"source\":\"https://github.com/acme/skills/tree/main/skills\",\"folder\":{\"name\":\"Team\",\"parent_id\":\"f1\"},\"items\":[{\"path\":\"skills/grill\",\"action\":\"import\"}]}",
  ]);
  // Opened from a folder, they land in it; and in the one of that name when it is chosen.
  bank.skills.splice(0);
  await page.press(page.row("Coding"));
  await page.press("skill-add");
  await page.press(screen.getByRole("menuitem", { name: /Import from a source/ }));
  expect(screen.getByTestId<HTMLSelectElement>("import-parent-folder").value).toBe("f1");
  await scanFrom();
  await page.press("import-use-existing");
  expect(part("import-into-existing")).toEqual(["<folder-open> Coding / acme/skills · skills existing [New folder instead]"]);
  await page.press("import-submit");
  expect(writes(bank).at(-1)).toContain('"folder":{"id":"f2"}');
});

it("what goes wrong stays on screen: a source that cannot be read, a source with no skill, an import refused", async () => {
  const { bank, page } = await onImport(new Status(422, { error: "fatal: could not read Username", code: "clone_failed" }));
  await scanFrom();
  const said = [[part("import-scan-error"), page.test("import-source-input").getAttribute("aria-invalid")]];
  for (const [source, code] of [["git@github.com:acme/skills.git", "clone_timeout"], ["/srv/none", "local_not_found"], ["/srv/none", undefined]] as const) {
    bank.on("POST /settings/skills/scan", new Status(422, { error: `no: ${code}`, code }));
    await scanFrom(source);
    said.push([part("import-scan-error"), page.test("import-source-input").getAttribute("aria-invalid")]);
  }
  expect(said).toEqual([
    [["Clone refused. fatal: could not read Username The daemon uses the git credentials of the user running the daemon: log in with gh auth login or use the SSH URL git@github.com:acme/skills.git. [Retry]"], "true"],
    [["Clone refused. no: clone_timeout The daemon uses the git credentials of the user running the daemon: log in with gh auth login. [Retry]"], "true"],
    [["Folder not found. no: local_not_found [Retry]"], "true"],
    [["Cannot scan. no: undefined [Retry]"], "true"],
  ]);
  bank.on("POST /settings/skills/scan", scanOf([], { elsewhere: ["docs", "", "tools/a", "tools/b"], elsewhere_count: 4 }));
  await page.press("import-retry");
  const empty = part("import-empty");
  await page.press("import-scan-whole-repo");
  await page.press(button("docs/"));
  expect([empty, bank.asked(/POST .settings.skills.scan/).slice(-2).map((line) => /"source":"([^"]*)"/.exec(line)![1])]).toEqual([["No SKILL.md under skills/.", "Found 4 in the repo elsewhere: [scan the whole repo] or [docs/] or [./] or [tools/a/] instead."], ["https://github.com/acme/skills/tree/main", "https://github.com/acme/skills/tree/main/docs"]]);
  bank.on("POST /settings/skills/scan", scanOf([], {}, "https://github.com/acme/skills"));
  await page.press("import-change-source");
  await scanFrom("https://github.com/acme/skills");
  expect(part("import-empty")).toEqual(["No SKILL.md at this source."]);
  bank.on("POST /settings/skills/scan", scanOf([found("grill")]));
  await page.press("import-change-source");
  await scanFrom();
  bank.on("POST /settings/skills/import", new Status(409, { error: "the scan expired, scan again" }));
  await page.press("import-submit");
  expect([part("import-error"), seen(page.test("import-submit"))]).toEqual([["the scan expired, scan again"], ["[Import 1 skill]"]]);
});

it("an import that fails for some says which and why, keeps those that landed, and lets the reader try again", async () => {
  const { bank, page } = await onImport(scanOf([found("grill"), found("plan"), found("ship")]));
  await scanFrom();
  const wait = later(null);
  bank.on("POST /settings/skills/import", async () => {
    await wait.answer();
    const folder = aFolder("new", "acme/skills · skills");
    bank.folders.push(folder);
    bank.skills.push(aSkill("of-grill", "grill", "new"));
    return { folder, commit: null, imported: [{ path: "skills/grill", action: "import", skill: bank.skills.at(-1) }], failed: [{ path: "skills/plan", error: "disk full", code: "io" }, { path: "skills/ship", error: "disk full", code: "io" }] };
  });
  await page.press("import-submit");
  const during = [seen(page.test("import-submit")), box("Select all valid skills").disabled, box("Import grill").disabled, (page.test("import-change-source") as HTMLButtonElement).disabled];
  wait.release();
  await settle();
  expect(toast()).toBeNull(); // nothing is said to be done
  expect([during, part("import-candidates"), part("import-partial"), part("import-summary"), box("Select all valid skills").indeterminate, page.tree()]).toEqual([
    [["[off Importing…]"], true, true, true],
    [
      "{off Import grill}",
      "grill <check> imported new",
      "Does grill.",
      "skills/grill/SKILL.md",
      "{on Import plan}",
      "plan new",
      "Does plan.",
      "skills/plan/SKILL.md",
      "disk full",
      "{on Import ship}",
      "ship new",
      "Does ship.",
      "skills/ship/SKILL.md",
      "disk full",
    ],
    ["2 skills could not be imported; the reasons are on the rows. The others landed in “acme/skills · skills”."],
    ["2 skills plan · ship", "files SKILL.md copied verbatim"],
    false,
    ["> v acme/skills · skills 1", "  grill", "+ Coding 1"],
  ]);
  bank.on("POST /settings/skills/import", { folder: bank.folders.at(-1), commit: null, imported: [], failed: [{ path: "skills/plan", error: "disk full", code: "io" }] });
  await page.press("import-submit");
  expect(part("import-partial")).toEqual(["1 skill could not be imported; the reasons are on the rows. The others landed in “acme/skills · skills”."]);
  // Something was written: leaving asks nothing.
  await press("Escape");
  expect(shown("import-skills-modal")).toBe(false);
});

it("leaving with a choice made asks first, by Escape, the cross or the backdrop", async () => {
  const { page } = await onImport(scanOf([found("grill")]));
  await scanFrom();
  await page.press("import-select-all");
  await press("Escape");
  const asked = part("import-discard-prompt");
  await page.press(button("Stay"));
  await page.press(button("Close import popup"));
  const again = shown("import-discard-prompt");
  await page.press(button("Stay"));
  await page.press("import-deselect-all");
  fireEvent.pointerDown(page.test("import-skills-backdrop"));
  fireEvent.pointerUp(page.test("import-skills-backdrop"));
  await page.press("import-skills-backdrop");
  const beside = shown("import-discard-prompt");
  await page.press("import-discard");
  expect([asked, again, beside, shown("import-skills-modal")]).toEqual([["Leave without importing?"], true, true, false]);
});

const SRC = { found: 5, invalid: 1, url: "https://github.com/acme/skills", ref: "main", commit: "0123456789", path: "skills", imported_at: "2026-11-08T12:00:00Z" };
/** A folder that follows a source, with two skills of it and one put there by hand; and a local one. */
const followed = () => skillBank({
  folders: [aFolder("f1", "Coding"), aFolder("src", "acme", "f1", { source: SRC } as Partial<SkillFolder>), aFolder("home", "mine", null, { source: { found: 1, invalid: 0, url: "/home/me/skills", ref: null, commit: null, path: "", imported_at: null } } as unknown as Partial<SkillFolder>)],
  skills: [
    aSkill("s1", "tdd", "src", { source: { ...SRC, path: "skills/tdd" } }), aSkill("s2", "grill", "f1", { source: { ...SRC, commit: null, path: "" } }), aSkill("s3", "own", "src"), aSkill("s4", "notes", "home", { source: { url: "/home/me/skills", ref: null, commit: null, path: "notes" } }),
    aSkill("s5", "lost", null, { source: { url: "https://github.com/gone/away.git", ref: null, commit: "abcdef0123", path: "x" } }),
  ],
});

it("a folder that follows a source shows where it comes from, and its skills lead back to it", async () => {
  followed();
  const page = await openBank();
  await page.type("skill-filter", "Does");
  const tree = page.tree();
  const glyphs = ["Coding", "acme", "mine"].map((name) => page.row(name).querySelector('[aria-label="Source folder"]')?.getAttribute("title"));
  await page.press(page.row("acme"));
  const folder = page.detail();
  await page.press(page.row("mine"));
  const local = part("folder-provenance");
  const lines = [];
  for (const name of ["tdd", "grill", "own", "notes", "lost"]) {
    await page.press(page.row(name));
    lines.push([name, seen(page.test("skill-detail").children[2])[0]]);
  }
  expect(glyphs).toEqual([undefined, "Imported from https://github.com/acme/skills", "Imported from /home/me/skills"]);
  expect([tree, folder, local, lines]).toEqual([
    ["v Coding 3", "  v acme 2", "    own", "    tdd", "  grill", "v mine 1", "  notes", "lost"],
    [
      "<folder>",
      "Coding / acme",
      "Source [<download>Export folder]",
      "2 skills in this folder and below. Checking a folder in a selector will check its skills at that instant; nothing references a folder.",
      "The zip holds one folder per skill (SKILL.md + its reference files), the format « + Add › Upload a zip » reads back on another instance.",
      "[<folder-plus>New subfolder] [<pencil>Rename] [<folder-input>Move to…] [<trash2>Delete folder]",
      "Provenance [<refresh-cw>Update from source…]",
      "source https://github.com/acme/skills",
      "ref main",
      "commit 0123456 · imported 2 d ago",
      "path skills/",
      "imported 1 of 5 skills found at the source · 1 invalid",
      "Renaming or moving this folder keeps its provenance. Deleting it moves its skills to the parent and drops the link to the source; the skills keep their own provenance.",
    ],
    ["Provenance [<refresh-cw>Update from source…]", "source ~/skills", "ref default branch", "commit —", "path .", "imported 1 of 1 skill found at the source"],
    [
      ["tdd", "0 files updated 1 d ago imported from [github.com/acme/skills@0123456 · skills/tdd] referenced by 0 tiers"],
      ["grill", "0 files updated 1 d ago imported from github.com/acme/skills · . referenced by 0 tiers"],
      ["own", "0 files updated 1 d ago created by paste referenced by 0 tiers"],
      ["notes", "0 files updated 1 d ago imported from [~/skills · notes] referenced by 0 tiers"],
      ["lost", "0 files updated 1 d ago imported from github.com/gone/away@abcdef0 · x referenced by 0 tiers"],
    ],
  ]);
  await page.press(page.row("tdd"));
  await page.press(page.test("skill-detail-provenance").querySelector("button")!);
  await page.press("folder-detail-delete");
  expect(part("folder-delete")).toEqual(["Delete folder acme?", "Its 2 skills and sub-folders move to “Coding”. No skill is deleted. The link to github.com/acme/skills is lost with the folder; the skills keep their own provenance.", "[Cancel] [Delete folder]"]);
  await page.press(button("Cancel"));
  expect(page.detail()[0]).toBe("<folder>");
  // It takes two rights to update it.
  for (const verb of ["rescan", "update_from_source"]) {
    cleanup();
    const ruled = followed();
    ruled.deny(`${verb} skill_folder src`, "Ask Ana.");
    const mine = await openBank();
    await mine.type("skill-filter", "tdd");
    await mine.press(mine.row("acme"));
    await mine.press("folder-update-from-source");
    expect([verb, mine.test("folder-update-from-source").getAttribute("aria-disabled"), await why("folder-update-from-source"), writes(ruled)]).toEqual([verb, "true", "Update from sourceAsk Ana.", []]);
  }
});

it("« Update from source… » scans again, shows what would change, and writes what stays ticked", async () => {
  const bank = followed();
  const entry = (name: string, status: string, more: object = {}) => ({ path: `skills/${name}`, name, description: "", status, skill_md_changed: false, files_added: 0, files_changed: 0, files_removed: 0, ...more });
  const report = {
    scan_id: "again", source: { ...SRC, repo: "acme/skills", kind: "git", suggested_folder: "x" }, previous_commit: "0123456789", commit: "abcdef0123",
    entries: [
      entry("tdd", "updated", { skill_md_changed: true, files_added: 1, files_changed: 2, files_removed: 3 }), entry("ship", "updated", { files_added: 2, files_changed: 1 }), entry("same", "unchanged"), entry("fresh", "new"), entry("clash", "new", { name_taken_by: "clash" }),
      entry("moved", "skipped"), entry("held", "skipped", { reason: "changed here" }), entry("grill", "gone"), entry("odd", "invalid"), entry("bad", "invalid", { reason: "no name" }),
    ],
  };
  const scan = later(report);
  bank.on("POST /settings/skill-folders/src/rescan", scan.answer);
  const page = await openBank();
  await page.type("skill-filter", "tdd");
  await page.press(page.row("acme"));
  await page.press("folder-update-from-source");
  const waiting = page.detail();
  await page.press(button("Cancel"));
  scan.release();
  await settle();
  const left = page.detail()[0];
  await page.press("folder-update-from-source");
  expect([waiting, left, page.detail()]).toEqual([
    ["Update acme from its source?", "Re-scanning github.com/acme/skills @main… nothing is written before you confirm.", "Shallow clone with your git credentials [Cancel]"],
    "<folder>",
    [
      "Update acme from its source?",
      "Re-scanned github.com/acme/skills @main · 0123456 → abcdef0 · 2 skills changed.",
      "{on Update tdd}",
      "tdd updated",
      "SKILL.md changed · +1 reference file · 2 reference files changed · −3 removed",
      "{on Update ship}",
      "ship updated",
      "+2 reference files · 1 reference file changed",
      "{off on Update same}",
      "same unchanged",
      "identical",
      "{Import fresh}",
      "fresh new at source · not imported",
      "skills/fresh/SKILL.md",
      "{off Import clash}",
      "clash new at source · not imported",
      "skills/clash/SKILL.md · name taken by “clash”",
      "{off Update moved}",
      "moved skipped",
      "already in another folder · left alone",
      "{off Update held}",
      "held skipped",
      "changed here · left alone",
      "{off Update grill}",
      "grill gone from source",
      "no longer at the source · kept in the bank",
      "{off Update odd}",
      "odd not importable",
      "invalid frontmatter",
      "{off Update bad}",
      "bad not importable",
      "no name",
      "Runs already started keep their frozen copy. Nodes that select tdd, ship will pick up the new content at their next spawn. Skills that vanished from the source are kept in the bank and flagged.",
      "[Cancel] [Update 2 skills]",
    ],
  ]);
  const ticks = () => screen.getAllByRole<HTMLInputElement>("checkbox").filter((el) => /^(Import|Update) /.test(el.getAttribute("aria-label") ?? "")).map((el) => `${el.disabled ? "off " : ""}${el.checked ? "x " : ""}${el.getAttribute("aria-label")}`);
  const before = ticks();
  await page.press(box("Update tdd"));
  await page.press(box("Import fresh"));
  const wait = later(null);
  bank.on("POST /settings/skill-folders/src/update", async () => (await wait.answer(), bank.skills.push(aSkill("s9", "fresh", "src")), { folder: bank.folders[1], commit: "abcdef0123", imported: [{}, {}], failed: [] }));
  const consequence = page.detail().at(-2);
  await page.press("folder-update-confirm");
  const during = seen(page.test("folder-update-confirm"));
  wait.release();
  await settle();
  expect(page.detail().find((line) => line.includes("in this folder"))).toMatch(/^3 skills in this folder and below\./);
  expect([before, consequence, during, toast(), page.detail()[0], writes(bank).at(-1)]).toEqual([
    ["x Update tdd", "x Update ship", "off x Update same", "Import fresh", "off Import clash", "off Update moved", "off Update held", "off Update grill", "off Update odd", "off Update bad"],
    "Runs already started keep their frozen copy. Nodes that select ship will pick up the new content at their next spawn. Skills that vanished from the source are kept in the bank and flagged.",
    ["[off Updating…]"],
    "Updated 2 skills from github.com/acme/skills",
    "<folder>",
    "POST /settings/skill-folders/src/update {\"scan_id\":\"again\",\"items\":[{\"path\":\"skills/ship\",\"action\":\"update\"},{\"path\":\"skills/fresh\",\"action\":\"import\"}]}",
  ]);

  // Nothing ticked, the same commit, nothing at the source; then what fails.
  bank.on("POST /settings/skill-folders/src/rescan", { ...report, commit: "0123456789", source: { ...report.source, ref: null }, entries: [] });
  await page.press("folder-update-from-source");
  const nothing = page.detail();
  await page.press(button("Cancel"));
  bank.on("POST /settings/skill-folders/src/rescan", { ...report, previous_commit: null, commit: null, entries: [entry("tdd", "updated", { files_removed: 1 })] });
  await page.press("folder-update-from-source");
  const one = page.detail().slice(1);
  bank.on("POST /settings/skill-folders/src/update", { folder: bank.folders[1], commit: null, imported: [{}], failed: [{ path: "x", error: "disk full", code: "io" }, { path: "y", error: "too", code: "io" }] });
  await page.press("folder-update-confirm");
  const partly = toast();
  await page.press("folder-update-from-source");
  bank.on("POST /settings/skill-folders/src/update", new Status(409, { error: "the scan expired" }));
  await page.press("folder-update-confirm");
  const refusedUpdate = part("skill-bank-error");
  bank.on("POST /settings/skill-folders/src/rescan", new Status(422, { error: "fatal: repository not found" }));
  await page.press(page.row("acme"));
  await page.press("folder-update-from-source");
  expect([nothing, one, partly, refusedUpdate, part("skill-bank-error"), page.detail()[1]]).toEqual([
    [
      "Update acme from its source?",
      "Re-scanned github.com/acme/skills · still at 0123456 · 0 skills changed.",
      "Nothing at the source.",
      "Runs already started keep their frozen copy. Skills that vanished from the source are kept in the bank and flagged.",
      "[Cancel] [off Update 0 skills]",
      "Updated 2 skills from github.com/acme/skills",
    ],
    [
      "Re-scanned github.com/acme/skills @main · ? → ? · 1 skill changed.",
      "{on Update tdd}",
      "tdd updated",
      "−1 removed",
      "Runs already started keep their frozen copy. Nodes that select tdd will pick up the new content at their next spawn. Skills that vanished from the source are kept in the bank and flagged.",
      "[Cancel] [Update 1 skill]",
      "Updated 2 skills from github.com/acme/skills",
    ],
    "Updated 1 skill · 2 failed: disk full",
    ["the scan expired"],
    ["fatal: repository not found"],
    "<folder>",
  ]);
});

/** The browser's downloads: the name of each file saved, its bytes. */
function downloads() {
  const saved: string[] = [];
  const sizes: number[] = [];
  vi.stubGlobal("URL", class extends URL { static createObjectURL = (blob: Blob) => (sizes.push(blob.size), "blob:zip"); static revokeObjectURL = () => {}; });
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    saved.push(`${this.download} from ${this.href}`);
  });
  return { saved, sizes };
}

it("skills are exported as one zip: those ticked, one by one, by the folder or a range, or one from its menu", async () => {
  const bank = skillBank({ folders: [aFolder("f1", "Coding"), aFolder("f2", "Review", "f1"), aFolder("f3", "Empty"), aFolder("f4", "Solo"), aFolder("f5", "Inner", "f4")], skills: [aSkill("s6", "grill", "f5"), aSkill("s1", "code-review", "f2"), aSkill("s5", "tdd", "f1"), aSkill("s2", "adr"), aSkill("s3", "plan"), aSkill("s4", "unslop")] });
  const zip = (disposition: string, count: string) => new Response("zip!", { headers: { "content-disposition": disposition, "x-pdo-skills": count } });
  bank.on("POST /settings/skills/export", () => zip('attachment; filename="selection.skills.zip"', "2"));
  const { saved, sizes } = downloads();
  const page = await openBank();
  const tick = (name: string, init: object = {}) => () => page.press(page.row(name).querySelector('input[type="checkbox"]')!, init);
  const steps: [string, () => unknown, unknown][] = [
    ["one", tick("adr"), [["+ Coding 2", "+ Empty 0", "+ Solo 1", "x adr", "plan", "unslop"], ["1 skill selected [Clear] [<download>Export .zip]"]]],
    ["a folder: all it holds", tick("Coding"), [["x + Coding 2", "+ Empty 0", "+ Solo 1", "x adr", "plan", "unslop"], ["3 skills selected [Clear] [<download>Export .zip]"]]],
    ["a range, from the folder", tick("unslop", { shiftKey: true }), [["x + Coding 2", "+ Empty 0", "x + Solo 1", "x adr", "x plan", "x unslop"], ["6 skills selected [Clear] [<download>Export .zip]"]]],
    ["one less", tick("plan"), [["x + Coding 2", "+ Empty 0", "x + Solo 1", "x adr", "plan", "x unslop"], ["5 skills selected [Clear] [<download>Export .zip]"]]],
    ["a range that unticks", tick("adr", { shiftKey: true }), [["x + Coding 2", "+ Empty 0", "x + Solo 1", "adr", "plan", "x unslop"], ["4 skills selected [Clear] [<download>Export .zip]"]]],
    ["Clear", () => page.press("skill-export-clear"), [["+ Coding 2", "+ Empty 0", "+ Solo 1", "adr", "plan", "unslop"], null]],
    ["unfolded, one of the folder's", async () => (await page.press(screen.getByRole("button", { name: "Expand Coding" })), await tick("tdd")()), [["- v Coding 2", "  + Review 1", "  x tdd", "+ Empty 0", "+ Solo 1", "adr", "plan", "unslop"], ["1 skill selected [Clear] [<download>Export .zip]"]]],
    ["the folder: the rest of it", tick("Coding"), [["x v Coding 2", "  x + Review 1", "  x tdd", "+ Empty 0", "+ Solo 1", "adr", "plan", "unslop"], ["2 skills selected [Clear] [<download>Export .zip]"]]],
    ["folded again", () => page.press(screen.getByRole("button", { name: "Collapse Coding" })), [["x + Coding 2", "+ Empty 0", "+ Solo 1", "adr", "plan", "unslop"], ["2 skills selected [Clear] [<download>Export .zip]"]]],
    ["cleared", () => page.press("skill-export-clear"), [["+ Coding 2", "+ Empty 0", "+ Solo 1", "adr", "plan", "unslop"], null]],
    ["a range from nothing", tick("adr", { shiftKey: true }), [["+ Coding 2", "+ Empty 0", "+ Solo 1", "x adr", "plan", "unslop"], ["1 skill selected [Clear] [<download>Export .zip]"]]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, [page.tree(), part("skill-export-bar")]]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  await page.press("skill-export-selection");
  const first = toast();
  // Exactly a folder: the deepest one names the zip.
  await page.press("skill-export-clear");
  await tick("Solo")();
  await page.press("skill-export-selection");
  await page.press("skill-export-clear");
  await tick("Coding")();
  bank.on("POST /settings/skills/export", () => zip("attachment; filename=\"x.zip\"; filename*=UTF-8''Revue%20%C3%A9crite.skills.zip", "1"));
  await page.press("skill-export-selection");
  const second = toast();
  bank.on("POST /settings/skills/export", () => zip("attachment", "1"));
  await page.menu("plan", "Export");
  await page.press(page.row("Coding"));
  await page.press("folder-detail-export");
  expect([first, second, saved, sizes, writes(bank)]).toEqual([
    "Exported 2 skills to selection.skills.zip",
    "Exported 1 skill to Revue écrite.skills.zip",
    ["selection.skills.zip from blob:zip", "selection.skills.zip from blob:zip", "Revue écrite.skills.zip from blob:zip", "selection.skills.zip from blob:zip", "selection.skills.zip from blob:zip"],
    [4, 4, 4, 4, 4],
    [
      "POST /settings/skills/export {\"skill_ids\":[\"s2\"],\"folder_ids\":[]}",
      "POST /settings/skills/export {\"skill_ids\":[],\"folder_ids\":[\"f5\"]}",
      "POST /settings/skills/export {\"skill_ids\":[],\"folder_ids\":[\"f1\"]}",
      "POST /settings/skills/export {\"skill_ids\":[\"s3\"],\"folder_ids\":[]}",
      "POST /settings/skills/export {\"skill_ids\":[],\"folder_ids\":[\"f1\"]}",
    ],
  ]);
  // As many as a folder holds, but not the same ones.
  await page.press("skill-export-clear");
  await page.press(screen.getByRole("button", { name: "Expand Coding" }));
  await tick("tdd")();
  await tick("adr")();
  await page.press("skill-export-selection");
  expect(writes(bank).at(-1)).toBe('POST /settings/skills/export {"skill_ids":["s5","s2"],"folder_ids":[]}');
  await page.press(page.row("Empty"));
  expect([(page.test("folder-detail-export") as HTMLButtonElement).disabled, page.test("folder-detail-export").title]).toEqual([true, "No skill in this folder"]);
  bank.on("POST /settings/skills/export", new Status(500, { error: "zip: disk full" }));
  await page.press(page.row("Coding"));
  await page.press("folder-detail-export");
  expect([part("skill-bank-error"), saved.length]).toEqual([["zip: disk full"], 6]);
});

it("a zip is read back from « + Add »: the skills it adds, those the bank had, those it could not read", async () => {
  const bank = skillBank({ skills: [aSkill("s1", "tdd")] });
  bank.on("POST /settings/skills/upload", () => {
    bank.folders.push(aFolder("z", "Team"));
    bank.skills.push(aSkill("s2", "plan", "z"));
    return { created: [{ id: "s2", name: "plan" }], kept: [{ id: "s1", name: "tdd" }], renamed: [], missing: [{ id: "x", name: "x" }, { id: "y", name: "y" }], folder: bank.folders[0], warnings: [] };
  });
  const page = await openBank();
  await page.press("skill-add");
  await give("skill-upload-zip-input", new File(["zip!"], "team é.skills.zip"));
  const all = [toast(), page.tree(), page.detail()[0]];
  bank.on("POST /settings/skills/upload", { created: [], kept: [], renamed: [], missing: [], warnings: [] });
  await page.press("skill-add");
  await give("skill-upload-zip-input", new File(["zip!"], "none.zip"));
  const none = toast();
  bank.on("POST /settings/skills/upload", new Status(400, { error: "not a zip" }));
  await page.press("skill-add");
  await give("skill-upload-zip-input", new File(["txt"], "a.txt"));
  expect([all, none, part("skill-bank-error"), writes(bank)]).toEqual([
    ["Uploaded 1 skill into Team · 1 already in the bank · 2 invalid", ["> v Team 1", "  plan", "tdd"], "<folder>"],
    "Uploaded 0 skills",
    ["not a zip"],
    ["POST /settings/skills/upload?name=team é.skills.zip {}", "POST /settings/skills/upload?name=none.zip {}", "POST /settings/skills/upload?name=a.txt {}"],
  ]);
});
