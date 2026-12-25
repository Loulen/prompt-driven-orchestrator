/** A skill open in the bank: its text, its files, what is dropped on it. */
import { cleanup, fireEvent, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { TabProps } from "../shared/extensions/contract";
import { resetExtensions } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import { type Asked, settle, Status } from "../test/daemon";
import { anExtension, at, serveExtensions } from "../test/extension";
import { seen } from "../test/seen";
import { aSkill, openBank, skillBank, skillMd } from "../test/skillBank";
import { give, press, type, why } from "../test/steps";

afterEach(() => {
  cleanup();
  resetExtensions();
  resetToasts();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const FILES = { s1: { "scripts/run.sh": "echo 1\n", "logo.png": 2048 }, s2: {} };
/** Two skills, the first one open on its files. */
async function onFiles(more: Parameters<typeof skillBank>[0] = {}) {
  const bank = skillBank({ skills: [aSkill("s1", "tdd"), aSkill("s2", "unslop")], files: structuredClone(FILES), ...more });
  const page = await openBank();
  await page.press(page.row("tdd"));
  await page.press(screen.getByRole("tab", { name: /^Files/ }));
  return { bank, page };
}
const writes = (bank: ReturnType<typeof skillBank>) => bank.asked(/^(?!GET|POST .authorize)/);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
/** The Files tab: its rows, then the editor when one is open. */
const files = () => seen(screen.getByTestId("skill-files"), { sr: true }).filter((line) => !/^(Click a file|Switching file)/.test(line));
const editor = () => {
  const open = screen.queryByTestId("skill-file-editor");
  return open ? seen(open) : null;
};
const toast = () => screen.queryByTestId("skill-toast")?.textContent ?? null;
const text = () => screen.getByTestId<HTMLTextAreaElement>("skill-file-text");
const names = () => screen.getAllByTestId("skill-file-row").map((row) => row.dataset.path);

/** What a file manager drags: files, and folders by their name. */
function drag(...items: (File | string)[]) {
  const all = items.map((item) => (typeof item === "string" ? new File([], item) : item));
  return {
    types: ["Files"],
    files: all,
    items: items.map((item, i) => ({ kind: "file", webkitGetAsEntry: () => ({ isDirectory: typeof item === "string", name: all[i].name }) })),
  };
}
const drop = async (...items: (File | string)[]) => {
  fireEvent.drop(screen.getByTestId("skill-detail"), { dataTransfer: drag(...items) });
  await settle();
};
const file = (name: string, content = "x") => new File([content], name, { type: "text/plain" });
const heavy = (name: string, size: number) => Object.defineProperty(file(name), "size", { value: size });

it("a skill shows its text and what it declares, in the order it was written, and says when its text is gone", async () => {
  const bank = skillBank({ skills: [aSkill("s1", "tdd"), aSkill("s2", "unslop"), aSkill("0f3a12345678989c2b", "long")] });
  bank.texts.set("s1", "---\nname: tdd\ndescription: Red, green.\nallowed-tools: Bash\n---\n# Test first\n\n- one\n- two\n");
  const detail = bank.routes["GET /settings/skills/*"];
  bank.on("GET /settings/skills/s1", (asked: Asked) => ({ ...detail(asked), frontmatter_keys: ["name", "allowed-tools", "gone"], frontmatter: { description: "Red, green.", name: "tdd", "allowed-tools": ["Bash", "Read"] } }));
  const page = await openBank();
  fireEvent.click(page.row("tdd"));
  const waiting = page.detail().at(-1);
  await settle();
  const shown = page.detail().slice(4);
  await page.press(page.row("long"));
  expect([page.detail()[1], screen.getByRole("button", { name: "Copy id" }).title]).toEqual(["id 0f3a…9c2b[<copy> Copy id]", "0f3a12345678989c2b"]);
  bank.texts.delete("s2");
  await page.press(page.row("unslop"));
  expect([waiting, shown, page.detail().slice(4)]).toEqual([
    "Loading…",
    ["[<pencil>Rename] [<folder-input>Move to…] [<trash2>Delete…]", "[on SKILL.md] [Files · 0]", "Frontmatter Read-only", "name tdd", "allowed-tools [\"Bash\",\"Read\"]", "description Red, green.", "Test first", "one", "two"],
    ["[<pencil>Rename] [<folder-input>Move to…] [<trash2>Delete…]", "[on SKILL.md] [Files · 0]", "The SKILL.md of this skill is missing on disk (/home/me/.pdo/skills/s2). Delete the entry and paste it again."],
  ]);
});

it("the Files tab: SKILL.md first, then each file; one opens as plain text, is changed, taken back, saved", async () => {
  const { bank, page } = await onFiles();
  expect(seen(screen.getByTestId("skill-files")).slice(-2)).toEqual([
    "Click a file to edit it as plain text · adding, saving and deleting write to disk immediately · ~/.pdo/skills/s1/",
    "Switching file or skill with unsaved changes asks first · SKILL.md edits re-run the five checks before saving",
  ]);
  expect(files()).toEqual([
    "[<file-text> SKILL.md] 47 B [<pencil> Edit SKILL.md as plain text]",
    "[<file-text> scripts/run.sh] 7 B [<pencil> Edit scripts/run.sh as plain text] [<trash2> Delete scripts/run.sh]",
    "[<file-text> logo.png] 2.0 KB [<pencil> Edit logo.png as plain text] [<trash2> Delete logo.png]",
    "<square> Drop files here to add them (a SKILL.md replaces the skill text), or [<folder-open>Browse…]",
  ]);
  await page.press(button("Edit scripts/run.sh"));
  expect([files().slice(0, 4), editor()]).toEqual([
    [
      "[<file-text> SKILL.md] 47 B [<pencil> Edit SKILL.md as plain text]",
      "[<file-text> scripts/run.sh] 7 B [<pencil> Edit scripts/run.sh as plain text] [<trash2> Delete scripts/run.sh]",
      "[<file-text> logo.png] 2.0 KB [<pencil> Edit logo.png as plain text] [<trash2> Delete logo.png]",
      "<square> Drop or [<folder-open>Browse…]",
    ],
    ["scripts/run.sh plain text · ⌘S saves [✕]", "{scripts/run.sh text: echo 1⏎}", "On disk · 7 B [off Revert] [off Save]"],
  ]);
  await type(text(), "echo 2é\n");
  const dots = [screen.getByTestId("skill-file-editor-dot").getAttribute("aria-label")];
  const changed = editor();
  await page.press(button("Revert"));
  const back = editor();
  dots.push(screen.getByTestId("skill-file-editor-dot").getAttribute("aria-label"));
  expect(dots).toEqual(["unsaved", "saved"]);
  await type(text(), "echo 2é\n");
  // The browser would save the page.
  const kept = [await press("s", {}, text()), await press("s", { ctrlKey: true }, text())];
  expect([changed, back, kept, editor(), writes(bank)]).toEqual([
    ["scripts/run.sh · unsaved plain text · ⌘S saves [off ✕]", "{scripts/run.sh text: echo 2é⏎}", "On disk · 7 B [Revert] [Save]"],
    ["scripts/run.sh plain text · ⌘S saves [✕]", "{scripts/run.sh text: echo 1⏎}", "On disk · 7 B [off Revert] [off Save]"],
    [true, false],
    ["scripts/run.sh plain text · ⌘S saves [✕]", "{scripts/run.sh text: echo 2é⏎}", "Saved just now · 9 B [off Revert] [off Save]"],
    ["PUT /settings/skills/s1/files/scripts/run.sh {}"],
  ]);
  await press("s", { metaKey: true }, text()); // nothing new to save
  await type(text(), "echo 3\n");
  await press("S", { metaKey: true }, text());
  await type(text(), "echo 4\n");
  await page.press(button("Save"));
  expect(writes(bank).length).toBe(3);
  await page.press(button("Close editor"));
  await page.press(button("Edit scripts/run.sh"));
  expect(text().value).toBe("echo 4\n");
  await page.press(button("Close editor"));
  await page.press(button("Edit logo.png as plain text"));
  expect(editor()).toEqual(["logo.png plain text · ⌘S saves [✕]", "binary file · 2.0 KB"]);
  await page.press(button("Close editor"));
  expect([editor(), bank.unknown]).toEqual([null, []]);
});

it("unsaved changes are asked about before another file, another skill or another tab, and nothing is lost on « Stay »", async () => {
  const { bank, page } = await onFiles();
  await page.press(button("Edit scripts/run.sh"));
  const where = () => `${page.detail()[0]}, ${screen.queryByTestId("skill-file-editor")?.dataset.path ?? "no editor"}, ${screen.queryByTestId("skill-file-text") ? JSON.stringify(text().value) : "no text"}${screen.queryByTestId("skill-file-leave-prompt") ? ", asked" : ""}`;
  const change = (to: string) => () => type(text(), to);
  const answer = (name: string) => () => page.press(screen.getByTestId(`skill-file-leave-${name}`));
  const steps: [string, () => unknown, string][] = [
    ["changed", change("a"), "tdd, scripts/run.sh, \"a\""],
    ["another file", () => page.press(button("Edit logo.png")), "tdd, scripts/run.sh, \"a\", asked"],
    ["Stay", answer("stay"), "tdd, scripts/run.sh, \"a\""],
    ["another tab", () => page.press(screen.getByRole("tab", { name: "SKILL.md" })), "tdd, scripts/run.sh, \"a\", asked"],
    ["Stay", answer("stay"), "tdd, scripts/run.sh, \"a\""],
    ["another file", () => page.press(button("Edit SKILL.md")), "tdd, scripts/run.sh, \"a\", asked"],
    ["Discard", answer("discard"), "tdd, SKILL.md, \"---\\nname: tdd\\ndescription: Does tdd.\\n---\\n# tdd\\n\""],
    ["back", () => page.press(button("Edit scripts/run.sh")), "tdd, scripts/run.sh, \"echo 1\\n\""],
    ["changed", change("b"), "tdd, scripts/run.sh, \"b\""],
    ["another skill", () => page.press(page.row("unslop")), "tdd, scripts/run.sh, \"b\", asked"],
    ["Save", answer("save"), "unslop, no editor, no text"],
    ["back to the first", () => page.press(page.row("tdd")), "tdd, no editor, no text"],
  ];
  const got: [string, string][] = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, where()]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  expect(writes(bank)).toEqual(["PUT /settings/skills/s1/files/scripts/run.sh {}"]);
  await page.press(button("Edit scripts/run.sh"));
  await change("c")();
  await page.press(button("Edit logo.png"));
  expect(seen(screen.getByTestId("skill-file-leave-prompt"))).toEqual(["Unsaved changes. [Save] [Discard] [Stay]"]);
});

it("SKILL.md goes through the five checks before it is saved, by hand or from a drop, and the tree follows its name", async () => {
  const { bank, page } = await onFiles();
  await page.press(button("Edit SKILL.md"));
  const said = [];
  for (const [name, content] of [["no description", "---\nname: tdd\n---\nBody\n"], ["the name of another one", skillMd("unslop")], ["its own name", skillMd("tdd", "Tests first.")], ["all good", skillMd("test-first", "Red, then green.")]]) {
    await type(text(), content);
    await page.press(button("Save"));
    said.push([name, screen.queryByRole("alert")?.textContent ?? null, page.tree(), writes(bank).length]);
  }
  expect(said).toEqual([
    ["no description", "Cannot save SKILL.md. The frontmatter has no `description`. The harness would ignore this skill, so nothing was written.", ["> tdd", "unslop"], 0],
    ["the name of another one", "Cannot save SKILL.md. `unslop` exists (names are case-insensitive). Rename in the frontmatter, or open the existing skill.", ["> tdd", "unslop"], 0],
    ["its own name", null, ["> tdd", "unslop"], 1],
    ["all good", null, ["> test-first", "unslop"], 2],
  ]);
  bank.on("PUT /settings/skills/s1/files/SKILL.md", new Status(500, { error: "disk full" }));
  await type(text(), skillMd("again"));
  await page.press(button("Save"));
  expect([screen.getByRole("alert").textContent, editor()!.at(-1)]).toEqual(["Cannot save SKILL.md. disk full", "Saved just now · 68 B · five checks re-run before saving [Revert] [Save]"]);
  await page.press(button("Revert"));
  await page.press(button("Close editor"));

  // Dropped, it is written at once when it passes.
  bank.on("PUT /settings/skills/s1/files/SKILL.md", bank.routes["PUT /settings/skills/*/files/*"]);
  await drop(file("SKILL.md", skillMd("dropped")));
  expect([files()[0], toast(), page.tree(), editor()]).toEqual(["[<file-text> SKILL.md replaced by drop 5 / 5 checks pass · saved] 59 B [<pencil> Edit SKILL.md as plain text]", "SKILL.md replaced by the dropped file", ["> dropped", "unslop"], null]);
  await settle(8000);
  expect(files()[0]).toBe("[<file-text> SKILL.md] 59 B [<pencil> Edit SKILL.md as plain text]");
  await drop(file("SKILL.md", "no fence"));
  expect([editor(), page.tree()]).toEqual([
    [
      "SKILL.md · unsaved plain text · ⌘S saves [off ✕]",
      "{bad SKILL.md text: no fence}",
      "Cannot save SKILL.md. The text has no frontmatter block (`---` … `---`). The harness would ignore this skill, so nothing was written.",
      "On disk · 59 B · five checks re-run before saving [Revert] [Save]",
    ],
    ["> dropped", "unslop"],
  ]);
  await page.press(button("Edit logo.png"));
  await page.press(screen.getByTestId("skill-file-leave-discard"));
  bank.on("PUT /settings/skills/s1/files/SKILL.md", new Status(500, { error: "disk full" }));
  await drop(file("SKILL.md", skillMd("dropped-again")));
  expect(screen.getByRole("alert").textContent).toBe("Cannot save SKILL.md. disk full");
});

it("files are added by a drop, by the browser's own picker or from the daemon's machine, each refusal in its place", async () => {
  const { bank, page } = await onFiles();
  await drop(file("notes.md", "a note"), "docs", heavy("video.mp4", 11 * 1024 * 1024));
  expect([files(), toast()]).toEqual([
    [
      "[<file-text> SKILL.md] 47 B [<pencil> Edit SKILL.md as plain text]",
      "[<file-text> scripts/run.sh] 7 B [<pencil> Edit scripts/run.sh as plain text] [<trash2> Delete scripts/run.sh]",
      "[<file-text> logo.png] 2.0 KB [<pencil> Edit logo.png as plain text] [<trash2> Delete logo.png]",
      "[<file-text> notes.md just added] 6 B [<pencil> Edit notes.md as plain text] [<trash2> Delete notes.md]",
      "docs/ refused Drop files, not folders [✕]",
      "video.mp4 refused 11.0 MB · larger than the 10 MB limit [✕]",
      "<square> Drop files here to add them (a SKILL.md replaces the skill text), or [<folder-open>Browse…]",
    ],
    "Added notes.md",
  ]);
  await page.press(button("Dismiss docs/"));
  await settle(4000);
  expect(files()).toEqual([
    "[<file-text> SKILL.md] 47 B [<pencil> Edit SKILL.md as plain text]",
    "[<file-text> scripts/run.sh] 7 B [<pencil> Edit scripts/run.sh as plain text] [<trash2> Delete scripts/run.sh]",
    "[<file-text> logo.png] 2.0 KB [<pencil> Edit logo.png as plain text] [<trash2> Delete logo.png]",
    "[<file-text> notes.md] 6 B [<pencil> Edit notes.md as plain text] [<trash2> Delete notes.md]",
    "video.mp4 refused 11.0 MB · larger than the 10 MB limit [✕]",
    "<square> Drop files here to add them (a SKILL.md replaces the skill text), or [<folder-open>Browse…]",
  ]);
  const nested = Object.defineProperty(file("a.md"), "webkitRelativePath", { value: "guide/a.md" });
  const wrong = Object.defineProperty(file("b.md"), "webkitRelativePath", { value: "../b.md" });
  const [windows, twice, here] = ["win\\d.md", "guide//e.md", "./f.md"].map((path) => Object.defineProperty(file(path.slice(-4)), "webkitRelativePath", { value: path }));
  await give("skill-files-drop-input", nested, wrong, windows, twice, here, file("c.md "));
  expect([names(), files().filter((line) => line.includes("refused")), toast()]).toEqual([["SKILL.md", "scripts/run.sh", "logo.png", "notes.md", "guide/a.md", "win/d.md", "c.md"], ["b.md refused Unusable file path [✕]", "e.md refused Unusable file path [✕]", "f.md refused Unusable file path [✕]"], "Added 3 files"]);

  // From the daemon's machine, SKILL.md is not taken.
  await page.press(button("Browse…"));
  const explorer = screen.getByRole("dialog");
  expect(seen(explorer)).toEqual([
    "Add files",
    "[off <arrow-up> Up one level] /home /me",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand]",
    "[{} <file> SKILL.md]",
    "[{} <file> notes.md]",
    "[{} <file> run.sh]",
    "[<folder> work]",
    "0 selected",
    "[Cancel] [off Add 0 files]",
  ]);
  for (const name of ["SKILL.md", "notes.md", "run.sh"]) await page.press(screen.getAllByTestId("skill-file-browse-entry").find((el) => el.title === name)!);
  bank.on("POST /settings/skills/s1/files", ({ body }: { body: { path: string } }) => (body.path === "run.sh" ? new Status(400, { error: "run.sh is a socket" }) : { uploaded: [], files: [] }));
  await page.press("skill-file-browse-select");
  expect([screen.queryByRole("dialog"), files().filter((line) => line.includes("refused")), toast()]).toEqual([null, ["run.sh refused run.sh is a socket [✕]", "SKILL.md refused Drop it from your desktop to replace the skill text [✕]"], "Added notes.md"]);
  await drop(file("late.md"));
  bank.on("POST /settings/skills/s1/files", new Status(507, { error: "disk full" }));
  await drop(file("one.md"), file("two.md"));
  expect(files().filter((line) => line.includes("refused"))).toEqual(["one.md refused disk full [✕]", "two.md refused disk full [✕]"]);
  expect(writes(bank)).toEqual([
    "POST /settings/skills/s1/files {}",
    "POST /settings/skills/s1/files {}",
    "POST /settings/skills/s1/files {}",
    "POST /settings/skills/s1/files {}",
    "POST /settings/skills/s1/files {\"from_path\":\"/home/me/notes.md\",\"path\":\"notes.md\"}",
    "POST /settings/skills/s1/files {\"from_path\":\"/home/me/run.sh\",\"path\":\"run.sh\"}",
    "POST /settings/skills/s1/files {}",
    "POST /settings/skills/s1/files {}",
    "POST /settings/skills/s1/files {}",
  ]);
});

it("a file is deleted once asked in its own row; one already gone only refreshes the list", async () => {
  const { bank, page } = await onFiles();
  await page.press(button("Edit scripts/run.sh"));
  await page.press(button("Delete scripts/run.sh"));
  const asked = files().slice(0, 3);
  await page.press(button("Keep"));
  const kept = names();
  await page.press(button("Delete scripts/run.sh"));
  await page.press("skill-file-delete-yes");
  expect([asked, kept, names(), editor(), toast(), writes(bank)]).toEqual([
    [
      "[<file-text> SKILL.md] 47 B [<pencil> Edit SKILL.md as plain text]",
      "[<file-text> scripts/run.sh] Delete this file? [Keep] [Delete]",
      "[<file-text> logo.png] 2.0 KB [<pencil> Edit logo.png as plain text] [<trash2> Delete logo.png]",
    ],
    ["SKILL.md", "scripts/run.sh", "logo.png"],
    ["SKILL.md", "logo.png"],
    null,
    "Deleted scripts/run.sh",
    ["DELETE /settings/skills/s1/files/scripts/run.sh"],
  ]);
  bank.on("DELETE /settings/skills/s1/files/logo.png", new Status(500, { error: "read-only disk" }));
  const failures = [];
  for (const answer of [new Status(500, { error: "read-only disk" }), new Status(404)]) {
    bank.on("DELETE /settings/skills/s1/files/logo.png", answer);
    await page.press(button("Delete logo.png"));
    await page.press("skill-file-delete-yes");
    failures.push(screen.getByTestId("skill-bank-error").textContent);
  }
  expect(failures).toEqual(["read-only disk", "logo.png was already gone; the list is refreshed."]);
  // With no file open.
  bank.on("DELETE /settings/skills/s1/files/logo.png", bank.routes["DELETE /settings/skills/*/files/*"]);
  await page.press(button("Delete logo.png"));
  await page.press("skill-file-delete-yes");
  expect([names(), toast()]).toEqual([["SKILL.md"], "Deleted logo.png"]);
});

it("what may not be changed is read all the same: a skill that came with the product, or one the rules lock", async () => {
  const { bank, page } = await onFiles({ skills: [aSkill("s1", "tdd", null, { locked: true }), aSkill("s2", "unslop")] });
  await page.press(button("Edit scripts/run.sh"));
  const locked = [files(), text().readOnly];
  await press("s", { ctrlKey: true }, text());
  await drop(file("notes.md"));
  cleanup();
  const sentence = "Only a Maintainer changes the skills.";
  const second = await (async () => {
    const own = skillBank({ skills: [aSkill("s1", "tdd")], files: structuredClone(FILES) });
    own.deny("update skill s1", sentence);
    const screenOf = await openBank();
    await screenOf.press(screenOf.row("tdd"));
    await screenOf.press(screen.getByRole("tab", { name: /^Files/ }));
    return { bank: own, page: screenOf };
  })();
  await second.page.press(button("Edit scripts/run.sh"));
  await drop(file("notes.md"));
  const picker = vi.spyOn(HTMLInputElement.prototype, "click");
  await second.page.press(button("Add reference files"));
  expect(picker).not.toHaveBeenCalled();
  await second.page.press(button("Browse…"));
  await second.page.press(button("Delete logo.png"));
  await press("s", { ctrlKey: true }, text());
  await second.page.press(button("Save"));
  expect([locked, files(), text().readOnly, await why(button("Save")), await why(button("Delete logo.png")), screen.queryByRole("dialog")]).toEqual([
    [
      [
        "[<file-text> SKILL.md] 47 B [<pencil> Edit SKILL.md as plain text]",
        "[<file-text> scripts/run.sh] 7 B [<pencil> Edit scripts/run.sh as plain text]",
        "[<file-text> logo.png] 2.0 KB [<pencil> Edit logo.png as plain text]",
        "scripts/run.sh plain text · ⌘S saves [✕]",
        "{scripts/run.sh text: echo 1⏎}",
        "Read-only: built in · 7 B",
      ],
      true,
    ],
    [
      "[<file-text> SKILL.md] 47 B [<pencil> Edit SKILL.md as plain text]",
      "[<file-text> scripts/run.sh] 7 B [<pencil> Edit scripts/run.sh as plain text] [off <trash2> Delete scripts/run.sh]",
      "[<file-text> logo.png] 2.0 KB [<pencil> Edit logo.png as plain text] [off <trash2> Delete logo.png]",
      "<square> Drop or [off <folder-open>Browse…]",
      "scripts/run.sh plain text · ⌘S saves [✕]",
      "{scripts/run.sh text: echo 1⏎}",
      "On disk · 7 B [off Revert] [off Save]",
    ],
    true,
    "SaveOnly a Maintainer changes the skills.",
    "Delete logo.pngOnly a Maintainer changes the skills.",
    null,
  ]);
  expect([writes(bank), writes(second.bank), button("Add reference files").getAttribute("aria-disabled")]).toEqual([[], [], "true"]);
});

it("a drag of files anywhere on the skill shows how many will be added, and a miss never opens them in the tab", async () => {
  const { page } = await onFiles();
  await page.press(screen.getByRole("tab", { name: "SKILL.md" }));
  const surface = screen.getByTestId("skill-detail");
  const over = () => {
    const overlay = screen.queryByTestId("skill-drop-overlay");
    return overlay ? seen(overlay) : null;
  };
  const inner = page.test("skill-detail-name");
  const own = { types: ["text/plain"], files: [] };
  const steps: [string, () => unknown][] = [
    ["a row of the tree", () => fireEvent.dragEnter(surface, { dataTransfer: own })],
    ["two files", () => fireEvent.dragEnter(surface, { dataTransfer: drag(file("a"), file("b")) })],
    ["over a child", () => (fireEvent.dragEnter(inner, { dataTransfer: drag(file("a")) }), fireEvent.dragLeave(surface, { dataTransfer: drag(file("a")) }))],
    ["a row leaves", () => fireEvent.dragLeave(surface, { dataTransfer: own })],
    ["out", () => fireEvent.dragLeave(inner, { dataTransfer: drag(file("a")) })],
    ["what a browser tells before the drop: the count alone", () => fireEvent.dragEnter(surface, { dataTransfer: { types: ["Files"], files: [], items: [{ kind: "file" }, { kind: "string" }, { kind: "file" }] } })],
    ["out again", () => fireEvent.dragLeave(surface, { dataTransfer: drag(file("a")) })],
    ["a browser that lists no item", () => fireEvent.dragEnter(surface, { dataTransfer: { types: ["Files"], files: [file("a")] } })],
    ["a row dropped there", () => expect(fireEvent.drop(surface, { dataTransfer: own })).toBe(true)],
    ["dropped", () => drop(file("a.md"))],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, over()]);
  }
  expect([got, screen.getByRole("tab", { name: /^Files/ }).getAttribute("aria-selected"), names()]).toEqual([
    [
      ["a row of the tree", null],
      ["two files", ["Drop to attach 2 files", "A SKILL.md replaces the skill text · folders are refused"]],
      ["over a child", ["Drop to attach 2 files", "A SKILL.md replaces the skill text · folders are refused"]],
      ["a row leaves", ["Drop to attach 2 files", "A SKILL.md replaces the skill text · folders are refused"]],
      ["out", null],
      ["what a browser tells before the drop: the count alone", ["Drop to attach 2 files", "A SKILL.md replaces the skill text · folders are refused"]],
      ["out again", null],
      ["a browser that lists no item", ["Drop to attach 1 file", "A SKILL.md replaces the skill text · folders are refused"]],
      ["a row dropped there", ["Drop to attach 1 file", "A SKILL.md replaces the skill text · folders are refused"]],
      ["dropped", null],
    ],
    "true",
    ["SKILL.md", "scripts/run.sh", "logo.png", "a.md"],
  ]);
  // `false`: the browser is told to keep out.
  const missed = (what: object) => ["dragover", "drop"].map((kind) => fireEvent(window, Object.assign(new Event(kind, { cancelable: true }), { dataTransfer: what })));
  expect([missed(drag(file("a"))), missed(own), fireEvent.dragOver(surface, { dataTransfer: drag(file("a")) })]).toEqual([[false, false], [true, true], false]);
  cleanup();
  expect(missed(drag(file("a")))).toEqual([true, true]);
});

it("the way in for files is a button too: Enter or Space opens the browser's picker, Browse… only the explorer", async () => {
  const { page } = await onFiles();
  const zone = button("Add reference files");
  expect(zone.tabIndex).toBe(0);
  const opened = vi.spyOn(HTMLInputElement.prototype, "click");
  const taken = [];
  for (const key of ["Enter", " ", "a"]) taken.push([await press(key, {}, zone), opened.mock.calls.length]);
  await page.press(zone);
  await page.press(button("Browse…"));
  expect([taken, opened.mock.calls.length, screen.getByRole("dialog").textContent?.includes("Add files")]).toEqual([[[false, 1], [false, 2], [true, 2]], 3, true]);
  expect(page.test("skill-files-drop-input")).toHaveAttribute("multiple");
});

it("a file that cannot be read says why; a late answer for another file is left out", async () => {
  const { bank, page } = await onFiles();
  bank.on("GET /settings/skills/s1/files/scripts/run.sh", () => new Promise((resolve) => setTimeout(() => resolve({ path: "scripts/run.sh", size: 3, binary: false, text: "old" }), 500)));
  await page.press(button("Edit scripts/run.sh"));
  const loading = editor();
  await page.press(button("Edit SKILL.md"));
  await settle(500);
  const other = text().value;
  bank.on("GET /settings/skills/s1/files/logo.png", new Status(500, { error: "logo.png is on a dead disk" }));
  await page.press(button("Edit logo.png"));
  expect([loading, other, editor()]).toEqual([
    ["scripts/run.sh plain text · ⌘S saves [✕]", "Loading…"],
    "---\nname: tdd\ndescription: Does tdd.\n---\n# tdd\n",
    ["logo.png plain text · ⌘S saves [✕]", "{bad logo.png text: ()}", expect.stringContaining("logo.png is on a dead disk"), "On disk · 0 B [off Revert] [off Save]"],
  ]);
});

it("an extension adds a tab to a skill, handed what it stands on, and kept from one skill to the next", async () => {
  const bank = skillBank({ skills: [aSkill("s1", "tdd"), aSkill("s2", "unslop")] });
  const Notes = ({ entity }: TabProps) => <p>{`notes on ${entity?.kind} ${entity?.id} ${entity?.name}`}</p>;
  serveExtensions(bank, [anExtension("demo", [at("skill/detail", "tab", "Notes")])], { demo: { Notes } });
  const page = await openBank();
  await page.press(page.row("tdd"));
  await page.press(screen.getByRole("tab", { name: "Notes" }));
  const first = page.detail().slice(4);
  await page.press(page.row("unslop"));
  expect([first, page.detail().slice(4)]).toEqual([
    ["[<pencil>Rename] [<folder-input>Move to…] [<trash2>Delete…]", "[SKILL.md] [Files · 0] [on Notes]", "notes on skill s1 tdd"],
    ["[<pencil>Rename] [<folder-input>Move to…] [<trash2>Delete…]", "[SKILL.md] [Files · 0] [on Notes]", "notes on skill s2 unslop"],
  ]);
});
