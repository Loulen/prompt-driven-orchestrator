/** Skills picked where an agent is set up: the selector of a tier, and `/` in a prompt. */
import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { useMemo, useState } from "react";
import { afterEach, expect, it, vi } from "vitest";
import type { SkillRef } from "../shared/generated/SkillRef";
import type { SkillTier } from "../shared/generated/SkillTier";
import { dismissOverlaysAside, dismissTransientOverlays } from "../lib/overlays";
import { later, refused, settle, Status } from "../test/daemon";
import { seen } from "../test/seen";
import { aFolder, aSkill, skillBank } from "../test/skillBank";
import { press, shown, tap, type } from "../test/steps";
import type { Project } from "../workspace/model/project";
import SkillCompletionList from "./components/SkillCompletionList";
import SkillPromptHint from "./components/SkillPromptHint";
import SkillSelector from "./components/SkillSelector";
import type { InheritedTier } from "./model/skillSelection";
import { usePromptAddedSkills } from "./store/usePromptAddedSkills";
import { announceSkillsChanged, useSkillBank } from "./store/useSkillBank";
import { useSkillPromptField } from "./store/useSkillPromptField";
import { announceSkillTiersChanged, useSkillTiers } from "./store/useSkillTiers";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const ref = (id: string, name = id): SkillRef => ({ id, name });
const aBank = () => skillBank({
  folders: [aFolder("f1", "Team"), aFolder("f2", "Deep", "f1"), aFolder("f3", "Empty")],
  skills: [aSkill("cr", "code-review", "f1"), aSkill("rc", "Review-checklist", "f2"), aSkill("tdd", "tdd"), aSkill("orphan", "preview", "gone")],
});

const NONE: never[] = [];
/** A node's panel: its prompt, the skills it selects over those of its Project. */
function Panel({ node = "reviewer", inherited = NONE, start = NONE }: { node?: string; inherited?: InheritedTier[]; start?: SkillRef[] }) {
  const { bank } = useSkillBank();
  const [prompts, setPrompts] = useState<Record<string, string>>({});
  const [own, setOwn] = useState<Record<string, SkillRef[]>>({ reviewer: start });
  const mine = own[node] ?? NONE;
  const { added, add } = usePromptAddedSkills(node, mine, (skills) => setOwn((all) => ({ ...all, [node]: skills })));
  const received = useMemo(() => new Set([...mine, ...inherited.flatMap((tier) => tier.skills)].map((skill) => skill.id)), [mine, inherited]);
  const { fieldProps, completion, pick } = useSkillPromptField({ value: prompts[node] ?? "", onChange: (text) => setPrompts((all) => ({ ...all, [node]: text })), bank, received, onAdd: add });
  return (
    <>
      <textarea aria-label="Prompt" data-testid="prompt" {...fieldProps} />
      <SkillCompletionList completion={completion} textarea={fieldProps.ref} onPick={pick} scope="node" />
      <SkillPromptHint scope="node" lastAdded={added.at(-1)?.name ?? null} testId="hint" />
      <SkillSelector tier="node" own={mine} onChange={(skills) => setOwn((all) => ({ ...all, [node]: skills }))} inherited={inherited} bank={bank} added={added} />
      <button>Elsewhere</button>
    </>
  );
}
async function onPanel(props: Parameters<typeof Panel>[0] = {}) {
  const bank = aBank();
  const view = render(<Panel {...props} />);
  await settle();
  screen.getByTestId("prompt").focus();
  return { bank, show: (next: Parameters<typeof Panel>[0]) => view.rerender(<Panel {...next} />) };
}
const prompt = () => screen.getByTestId<HTMLTextAreaElement>("prompt");
/** The list at the caret: `>` the line the keys are on. */
const list = () => {
  const box = screen.queryByTestId("skill-completion-list");
  if (!box) return null;
  return [...screen.getByTestId("skill-completion-rows").children].map((el) => `${el.getAttribute("aria-selected") === "true" ? "> " : ""}${seen(el).join(" ")}`);
};
const write = (text: string, caret = text.length) => {
  prompt().value = ""; // the caret goes where it is told
  fireEvent.change(prompt(), { target: { value: text, selectionStart: caret } });
  return settle();
};

it("`/` lists the skills, those the node receives first; one picked is written, and added to the node when it lacks it", async () => {
  await onPanel({ start: [ref("tdd")], inherited: [{ tier: "project", skills: [ref("cr")] }] });
  await write("Then /");
  expect([list(), seen(screen.getByTestId("skill-completion-list")).at(-1), seen(screen.getByTestId("hint"))]).toEqual([
    [
      "On this node",
      "> [on <circle-check> /code-review Team/ on this node]",
      "[<circle-check> /tdd on this node]",
      "Skill bank",
      "[<sparkles> /preview adds it to the node]",
      "[<sparkles> /Review-checklist Team/Deep/ adds it to the node]",
    ],
    "↑↓ choose · ↵ insert · esc close",
    ["<sparkles>Type / to insert a skill; one this node does not receive is added to its skills."],
  ]);
  const kept = [];
  const steps: [string, () => unknown, unknown][] = [
    ["Down", () => press("ArrowDown"), [
      "On this node",
      "[<circle-check> /code-review Team/ on this node]",
      "> [on <circle-check> /tdd on this node]",
      "Skill bank",
      "[<sparkles> /preview adds it to the node]",
      "[<sparkles> /Review-checklist Team/Deep/ adds it to the node]",
    ]],
    ["Down", () => press("ArrowDown"), [
      "On this node",
      "[<circle-check> /code-review Team/ on this node]",
      "[<circle-check> /tdd on this node]",
      "Skill bank",
      "> [on <sparkles> /preview adds it to the node]",
      "[<sparkles> /Review-checklist Team/Deep/ adds it to the node]",
    ]],
    ["Down", () => press("ArrowDown"), [
      "On this node",
      "[<circle-check> /code-review Team/ on this node]",
      "[<circle-check> /tdd on this node]",
      "Skill bank",
      "[<sparkles> /preview adds it to the node]",
      "> [on <sparkles> /Review-checklist Team/Deep/ adds it to the node]",
    ]],
    ["Down, back to the first", () => press("ArrowDown"), [
      "On this node",
      "> [on <circle-check> /code-review Team/ on this node]",
      "[<circle-check> /tdd on this node]",
      "Skill bank",
      "[<sparkles> /preview adds it to the node]",
      "[<sparkles> /Review-checklist Team/Deep/ adds it to the node]",
    ]],
    ["Up, to the last", () => press("ArrowUp"), [
      "On this node",
      "[<circle-check> /code-review Team/ on this node]",
      "[<circle-check> /tdd on this node]",
      "Skill bank",
      "[<sparkles> /preview adds it to the node]",
      "> [on <sparkles> /Review-checklist Team/Deep/ adds it to the node]",
    ]],
    ["two letters: a name that starts so goes first", () => write("Then /RE"), ["On this node", "> [on <circle-check> /code-review Team/ on this node]", "Skill bank", "[<sparkles> /Review-checklist Team/Deep/ adds it to the node]", "[<sparkles> /preview adds it to the node]"]],
    ["no such skill", () => write("Then /REx"), null],
    ["one letter less", () => write("Then /RE"), ["On this node", "> [on <circle-check> /code-review Team/ on this node]", "Skill bank", "[<sparkles> /Review-checklist Team/Deep/ adds it to the node]", "[<sparkles> /preview adds it to the node]"]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    kept.push(await gesture());
    got.push([name, list()]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  expect(kept.slice(0, 5)).toEqual([false, false, false, false, false]); // the caret stays in the text
  await press("ArrowDown");
  const taken = [await press("Enter"), list(), prompt().value, prompt().selectionStart, document.activeElement === prompt(), seen(screen.getByTestId("hint")), seen(screen.getByTestId("skill-selector-root"))];
  await write(`${prompt().value}and /t`);
  await press("Tab");
  expect([taken, prompt().value, seen(screen.getByTestId("skill-selector-root"))]).toEqual([
    [false, null, "Then /Review-checklist ", 23, true, ["<sparkles>/Review-checklist was added to this node's skills."], ["[<sparkles> Skills 3 active skills <chevron-down>]", "Review-checklist · added"]],
    "Then /Review-checklist and /tdd ",
    ["[<sparkles> Skills 3 active skills <chevron-down>]", "Review-checklist · added"],
  ]);
  // By the pointer, in the middle of a text: the prompt keeps the focus.
  await write("use /co here", 7);
  const row = screen.getByTestId("skill-completion-option-code-review");
  const held = fireEvent.mouseDown(row);
  fireEvent.click(row);
  await settle();
  expect([held, prompt().value, prompt().selectionStart]).toEqual([false, "use /code-review here", 16]);
});

it("the list stays shut in a path, an address or after the word, and once Escape closed it for that word", async () => {
  await onPanel();
  const at: Record<string, [string, number?]> = {
    "at the start": ["/"], "after a space": ["a /t"], "on a new line": ["a\n/t"], "in brackets": ["(/t"],
    "in a path": ["src/t"], "a path from the root": ["/src/t"], "an address": ["see https://t"], "after the word": ["/tdd "], "before it": ["/tdd", 0], "another sign in it": ["/t?"], "nothing": [""],
  };
  const opens: Record<string, boolean> = {};
  for (const [name, [text, caret]] of Object.entries(at)) {
    await write(text, caret);
    opens[name] = list() !== null;
  }
  expect(opens).toEqual({
    "at the start": true,
    "after a space": true,
    "on a new line": true,
    "in brackets": false,
    "in a path": false,
    "a path from the root": false,
    "an address": false,
    "after the word": false,
    "before it": false,
    "another sign in it": false,
    nothing: false,
  });
  const caret = (to: number, how: "click" | string) => {
    prompt().setSelectionRange(to, to);
    if (how === "click") fireEvent.click(prompt());
    else fireEvent.keyUp(prompt(), { key: how });
    return settle();
  };
  const steps: [string, () => unknown, boolean][] = [
    ["typed", () => write("/t"), true],
    ["Escape", () => press("Escape"), false],
    ["the word goes on", () => write("/td"), false],
    ["Escape again is the page's", async () => expect(await press("Escape")).toBe(true), false],
    ["another word", () => write("/td /"), true],
    ["the caret goes back by the arrows", () => caret(3, "ArrowLeft"), true],
    ["away from it", () => caret(0, "Home"), false],
    ["a click in the word", () => caret(2, "click"), true],
    ["a key that moves nothing", () => caret(0, "Shift"), true],
    ["the field is left", () => (fireEvent.blur(prompt()), settle()), false],
    ["typed again", () => write("/td"), true],
    ["Ctrl+Enter sends the form", async () => expect(await press("Enter", { ctrlKey: true })).toBe(true), true],
    ["Enter of an input method", async () => expect(await press("Enter", { isComposing: true })).toBe(true), true],
  ];
  const got: [string, boolean][] = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, list() !== null]);
  }
  expect(got).toEqual(steps.map(([name, , open]) => [name, open]));
  expect(prompt().value).toBe("/td");
});

it("the list opens at the caret, under it or above it, follows the page, and keeps the chosen line in sight", async () => {
  await onPanel({ start: [ref("cr")] });
  let top = 100;
  prompt().getBoundingClientRect = () => new DOMRect(10, top, 300, 40);
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockReturnValue(12);
  vi.spyOn(HTMLElement.prototype, "offsetLeft", "get").mockReturnValue(30);
  await write("/");
  const placed = () => {
    const { style, dataset } = screen.getByTestId("skill-completion-list");
    return [dataset.placement, style.top, style.bottom, style.left, style.maxHeight, style.width];
  };
  const places = [placed()];
  top = window.innerHeight - 30;
  fireEvent.scroll(document.body);
  await settle();
  places.push(placed());
  top = 200;
  fireEvent(window, new Event("resize"));
  await settle();
  places.push(placed());
  expect(places).toEqual([["below", "132px", "", "40px", "280px", "330px"], ["above", "", "20px", "40px", "280px", "330px"], ["below", "232px", "", "40px", "280px", "330px"]]);
  // As tall as its rows and its foot: it opens above as soon as they do not all fit under the caret, 32 px below the top of the field.
  const height = (el: HTMLElement, name: string, px: number) => Object.defineProperty(el, name, { configurable: true, value: px });
  height(screen.getByTestId("skill-completion-rows"), "scrollHeight", 150);
  height(screen.getByTestId("skill-completion-list").lastElementChild as HTMLElement, "offsetHeight", 20);
  const room: unknown[] = [];
  for (const left of [260, 220, 200, 180, 100]) {
    top = window.innerHeight - left;
    fireEvent(window, new Event("resize"));
    await settle();
    room.push([left, placed()[0]]);
  }
  expect(room).toEqual([[260, "below"], [220, "below"], [200, "above"], [180, "above"], [100, "above"]]);

  // The rows: 60 px of them are seen, each is 20 px high, a head 16.
  const rows = screen.getByTestId("skill-completion-rows");
  rows.getBoundingClientRect = () => new DOMRect(0, 100, 330, 60);
  let y = 0;
  for (const el of [...rows.children]) {
    const height = el.getAttribute("role") === "option" ? 20 : 16;
    const from = y;
    el.getBoundingClientRect = () => new DOMRect(0, 100 + from - rows.scrollTop, 330, height);
    y += height;
  }
  const at = [];
  for (const key of ["ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp", "ArrowUp", "ArrowUp"]) {
    await press(key);
    at.push([/\/([\w-]+)/.exec(list()!.find((line) => line.startsWith(">"))!)![1], rows.scrollTop]);
  }
  expect(at).toEqual([["preview", 12], ["Review-checklist", 32], ["tdd", 52], ["Review-checklist", 52], ["preview", 36], ["code-review", 0]]);
  // The rows move under a still pointer: only a pointer that moves takes the line.
  const line = (name: string) => screen.getByTestId(`skill-completion-option-${name}`);
  const over = (name: string, x: number) => (fireEvent.mouseMove(line(name), { clientX: x, clientY: 5 }), list()!.findIndex((l) => l.startsWith(">")));
  expect([over("tdd", 50), over("preview", 50), over("tdd", 52)]).toEqual([1, 1, 5]);
});

it("what the prompt added is told under the selector, for that node, as long as it keeps it", async () => {
  const { show } = await onPanel();
  await write("/tdd");
  await press("Enter");
  await write(`${prompt().value}/code`);
  await press("Enter");
  const told = () => [screen.queryByTestId("skill-selector-added") ? seen(screen.getByTestId("skill-selector-added")) : null, seen(screen.getByTestId("hint"))[0]];
  const both = told();
  show({ node: "designer" });
  await tap("skill-selector");
  await tap("skill-selector-check-tdd"); // picked there by hand
  await tap("skill-selector");
  const other = told();
  show({});
  await tap("skill-selector");
  await tap("skill-selector-check-cr");
  expect([both, other, told()]).toEqual([
    [["tdd · added", "code-review · added"], "<sparkles>/code-review was added to this node's skills."],
    [null, "<sparkles>Type / to insert a skill; one this node does not receive is added to its skills."],
    [["tdd · added"], "<sparkles>/tdd was added to this node's skills."],
  ]);
});

/** The selector alone, over the bank: what it holds, and what it tells its form. */
function Selector({ tier = "run", start = [], ...props }: Partial<React.ComponentProps<typeof SkillSelector>> & { tier?: SkillTier; start?: SkillRef[] }) {
  const { bank } = useSkillBank();
  const [own, setOwn] = useState(start);
  return (
    <>
      <SkillSelector tier={tier} own={own} onChange={setOwn} bank={bank} {...props} />
      <output>{own.map((skill) => (skill.name === skill.id ? skill.id : `${skill.id} ${skill.name}`)).join()}</output>
      <button>Elsewhere</button>
    </>
  );
}
const trigger = () => seen(screen.getByTestId("skill-selector"), { titles: true })[0];
const popover = () => (shown("skill-selector-popover") ? seen(screen.getByTestId("skill-selector-popover"), { titles: true }) : null);
const picked = () => screen.getByRole("status").textContent;

it("the selector says how many skills are active; open, it ticks them one by one, by the folder, or by their name", async () => {
  aBank();
  const { container } = render(<Selector inherited={[{ tier: "project", skills: [ref("tdd")] }, { tier: "instance", skills: [ref("tdd"), ref("rc", "an old name")] }]} />);
  await settle();
  const closed = seen(container);
  await tap("skill-selector");
  expect([closed, popover(), document.activeElement === screen.getByTestId("skill-selector-filter")]).toEqual([
    ["[<sparkles> Skills 2 active skills <chevron-down>]", "[Elsewhere]"],
    [
      "{Filter skills: (Filter skills)}",
      "{off Select every skill of Empty}‹Checks its skills now› [<chevron-down> <folder-open> Empty 0]",
      "{Select every skill of Team}‹Checks its skills now› [<chevron-down> <folder-open> Team 2]",
      "{Select every skill of Deep}‹Checks its skills now› [<chevron-down> <folder-open> Deep 1]",
      "{off on Review-checklist}‹Inherited from the instance tier› [off Review-checklist] Instance‹Inherited from the instance tier›",
      "{code-review} [code-review]",
      "{preview} [preview]",
      "{off on tdd}‹Inherited from the instance, project tier› [off tdd] Instance · Project‹Inherited from the instance, project tier›",
    ],
    true,
  ]);
  const box = (id: string) => () => tap(`skill-selector-${id}`);
  const some = () => screen.getAllByRole<HTMLInputElement>("checkbox").filter((el) => el.indeterminate).map((el) => el.getAttribute("aria-label"));
  const steps: [string, () => unknown, unknown][] = [
    ["one", box("check-orphan"), ["orphan preview", "[<sparkles> Skills 3 active skills <chevron-down>]", []]],
    ["one in a folder, by its name", box("label-cr"), ["orphan preview,cr code-review", "[<sparkles> Skills 4 active skills <chevron-down>]", ["Select every skill of Team"]]],
    ["its folder: the rest of it", box("folder-check-f1"), ["orphan preview,cr code-review,rc Review-checklist", "[<sparkles> Skills 4 active skills <chevron-down>]", []]],
    ["the one under it, that it had as well", box("folder-check-f2"), ["orphan preview,cr code-review", "[<sparkles> Skills 4 active skills <chevron-down>]", ["Select every skill of Team"]]],
    ["the folder again", box("folder-check-f1"), ["orphan preview,cr code-review,rc Review-checklist", "[<sparkles> Skills 4 active skills <chevron-down>]", []]],
    ["and again", box("folder-check-f1"), ["orphan preview", "[<sparkles> Skills 3 active skills <chevron-down>]", []]],
    ["one by its name", box("label-orphan"), ["", "[<sparkles> Skills 2 active skills <chevron-down>]", []]],
    ["one the Project gives", box("label-tdd"), ["", "[<sparkles> Skills 2 active skills <chevron-down>]", []]],
    ["an empty folder", box("folder-check-f3"), ["", "[<sparkles> Skills 2 active skills <chevron-down>]", []]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, [picked(), trigger(), some()]]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  // Folded, filtered: only what is drawn changes.
  const rows = () => [...screen.getByTestId("skill-selector-tree").children].map((el) => `${"  ".repeat((parseInt((el as HTMLElement).style.paddingLeft) - 4) / 12)}${el.textContent}`);
  const drawn = [rows()];
  await tap(screen.getByRole("button", { name: /^Team/ }));
  drawn.push(rows());
  await type("skill-selector-filter", "REVIEW");
  drawn.push(rows());
  await type("skill-selector-filter", "");
  await tap(screen.getByRole("button", { name: /^Team/ }));
  drawn.push(rows());
  expect([drawn, picked()]).toEqual([
    [
      ["Empty0", "Team2", "  Deep1", "    Review-checklistInstance", "  code-review", "preview", "tddInstance · Project"],
      ["Empty0", "Team2", "preview", "tddInstance · Project"],
      ["Team2", "  Deep1", "    Review-checklistInstance", "  code-review", "preview"],
      ["Empty0", "Team2", "  Deep1", "    Review-checklistInstance", "  code-review", "preview", "tddInstance · Project"],
    ],
    "",
  ]);
});

it("a skill the bank lost is told on the button, and leads the list, to be taken out where it was picked", async () => {
  aBank();
  const { unmount } = render(<Selector start={[ref("cr"), ref("lost", "grill"), ref(" ", "blank")]} />);
  await settle();
  const one = [trigger(), screen.getByTestId("skill-selector").getAttribute("aria-invalid")];
  await tap("skill-selector");
  const listed = seen(screen.getByTestId("skill-selector-missing"));
  expect(screen.getByTestId("skill-selector-missing").querySelector(".ln-skills__name--gone")?.textContent).toBe("grill"); // struck through
  await tap("skill-selector-check-lost");
  expect([one, listed, picked(), trigger(), shown("skill-selector-missing")]).toEqual([
    ["[bad <sparkles> Skills 1 active skill <triangle-alert>‹Skill grill no longer exists in the bank. It is skipped; runs still start.› <chevron-down>]", "true"],
    ["{on grill} <triangle-alert> grill"],
    "cr,  blank",
    "[<sparkles> Skills 1 active skill <chevron-down>]",
    false,
  ]);
  unmount();
  render(<Selector tier="node" start={[ref("lost", "grill")]} inherited={[{ tier: "run", skills: [ref("lost", "grill"), ref("away")] }, { tier: "project", skills: [ref("away")] }]} label="Skills of the node" showLabel={false} />);
  await settle();
  await tap("skill-selector");
  expect([trigger(), screen.getByTestId("skill-selector").getAttribute("aria-label"), seen(screen.getByTestId("skill-selector-missing"))]).toEqual([
    "[bad <sparkles> Skills No skill <triangle-alert>‹2 selected skills no longer exist in the bank. They are skipped; runs still start.› <chevron-down>]",
    "Skills of the node",
    ["{off on away} <triangle-alert> away Project Run", "{on grill} <triangle-alert> grill"],
  ]);
});

it("frozen, the selector opens and changes nothing; over an empty bank it says so", async () => {
  aBank();
  const { unmount } = render(<Selector start={[ref("cr"), ref("lost")]} readOnly />);
  await settle();
  await tap("skill-selector");
  const frozen = popover();
  for (const id of ["check-lost", "check-cr", "label-tdd", "folder-check-f1"]) await tap(`skill-selector-${id}`);
  expect([frozen, picked(), screen.getByTestId("skill-selector").dataset.readonly]).toEqual([
    [
      "{off on lost} <triangle-alert> lost",
      "{Filter skills: (Filter skills)}",
      "{off Select every skill of Empty}‹Checks its skills now› [<chevron-down> <folder-open> Empty 0]",
      "{off Select every skill of Team}‹Checks its skills now› [<chevron-down> <folder-open> Team 2]",
      "{off Select every skill of Deep}‹Checks its skills now› [<chevron-down> <folder-open> Deep 1]",
      "{off Review-checklist} [off Review-checklist]",
      "{off on code-review} [off code-review]",
      "{off preview} [off preview]",
      "{off tdd} [off tdd]",
      "Frozen: read-only here",
    ],
    "cr,lost",
    "true",
  ]);
  unmount();
  skillBank();
  render(<Selector />);
  await settle();
  await tap("skill-selector");
  expect([trigger(), popover()]).toEqual(["[<sparkles> Skills No skill <chevron-down>]", ["{Filter skills: (Filter skills)}", "No skill in the bank"]]);
});

it("the list of skills closes on Escape, a press outside or what opens over the page, not on a press in it", async () => {
  aBank();
  render(<Selector />);
  await settle();
  const steps: [string, () => unknown, boolean][] = [
    ["its button", () => tap("skill-selector"), true],
    ["a tick", () => tap("skill-selector-check-tdd"), true],
    ["its button again", () => tap("skill-selector"), false],
    ["open, Escape", async () => (await tap("skill-selector"), await press("Escape")), false],
    ["open, a press elsewhere", async () => (await tap("skill-selector"), await tap(screen.getByRole("button", { name: "Elsewhere" }))), false],
    ["open, a tour points at a line of it", async () => (await tap("skill-selector"), act(() => dismissOverlaysAside([screen.getByTestId("skill-selector-check-tdd")])), settle()), true],
    ["then at something else", () => (act(() => dismissOverlaysAside([screen.getByRole("button", { name: "Elsewhere" })])), settle()), false],
    ["open, a page opens", async () => (await tap("skill-selector"), act(() => dismissTransientOverlays()), settle()), false],
  ];
  const got: [string, boolean][] = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, shown("skill-selector-popover")]);
    expect([name, screen.getByTestId("skill-selector").getAttribute("aria-expanded")]).toEqual([name, String(shown("skill-selector-popover"))]);
  }
  expect(got).toEqual(steps.map(([name, , open]) => [name, open]));
});

it("the tiers under a node or a Run: the instance's skills, then those of its Project, read again when either changes", async () => {
  const bank = aBank();
  const project = (id: string, members: string[], skills: SkillRef[] | undefined) => ({ id, name: id.toUpperCase(), members, skills }) as unknown as Project;
  bank.on("GET /settings", { skills: [ref("cr")] });
  bank.on("GET /projects", [project("p1", ["/work/app"], [ref("tdd")]), project("p2", ["/work/api", "/work/lib"], undefined)]);
  const say = (tiers: InheritedTier[]) => tiers.map((tier) => `${tier.tier}${tier.label ? ` ${tier.label}` : ""}: ${tier.skills.map((skill) => skill.id).join()}`);
  const { result, rerender } = renderHook((args: Parameters<typeof useSkillTiers>) => useSkillTiers(...args), { initialProps: ["/work/app "] as Parameters<typeof useSkillTiers> });
  const before = say(result.current.inherited);
  await settle();
  const cases: [string, Parameters<typeof useSkillTiers>][] = [
    ["by its repository", ["/work/app "]], ["another", ["/work/lib"]], ["one of no Project", ["/work/none"]], ["no repository", [null]], ["by its Project", ["/work/app", true, undefined, "p2"]], ["said to have none", ["/work/app", true, undefined, null]], ["a Project that is gone", ["/work/app", true, undefined, "p9"]],
    ["the form's own instance skills", ["/work/app", true, [ref("rc")]]],
  ];
  const got: Record<string, string[]> = {};
  for (const [name, args] of cases) {
    rerender(args);
    await settle();
    got[name] = say(result.current.inherited);
  }
  expect([before, got]).toEqual([
    ["instance: "],
    {
      "by its repository": ["instance: cr", "project P1: tdd"],
      another: ["instance: cr", "project P2: "],
      "one of no Project": ["instance: cr"],
      "no repository": ["instance: cr"],
      "by its Project": ["instance: cr", "project P2: "],
      "said to have none": ["instance: cr"],
      "a Project that is gone": ["instance: cr"],
      "the form's own instance skills": ["instance: rc", "project P1: tdd"],
    },
  ]);
  rerender(["/work/app"]);
  await settle();
  bank.on("GET /settings", { skills: [ref("rc")] });
  act(announceSkillTiersChanged);
  await settle();
  const first = say(result.current.inherited);
  bank.on("GET /projects", [project("p1", ["/work/app"], [ref("cr")])]);
  act(announceSkillsChanged);
  await settle();
  const second = say(result.current.inherited);
  // One of the two cannot be read: the other counts, what was known stays.
  bank.on("GET /settings", new Status(500));
  bank.on("GET /projects", [project("p1", ["/work/app"], [])]);
  act(() => result.current.refresh());
  await settle();
  expect([first, second, say(result.current.inherited)]).toEqual([["instance: rc", "project P1: tdd"], ["instance: rc", "project P1: cr"], ["instance: rc", "project P1: "]]);
  cleanup();
  const asked = bank.asked().length;
  const off = renderHook(() => useSkillTiers("/work/app", false));
  act(announceSkillTiersChanged);
  act(() => off.result.current.refresh());
  await settle();
  expect([say(off.result.current.inherited), bank.asked().length - asked]).toEqual([["instance: "], 0]);
});

it("the bank is read once shown and at each change; a failure keeps what is known, a refusal empties it and says why", async () => {
  const bank = aBank();
  const { result, rerender, unmount } = renderHook(({ on }) => useSkillBank(on), { initialProps: { on: false } });
  await settle();
  const look = () => `${result.current.bank.skills.length} skills, ${result.current.loaded ? "read" : "not read"}, ${result.current.error}, ${result.current.refused}`;
  const list = (answer: unknown) => async () => (bank.on("GET /settings/skills", answer), act(announceSkillsChanged), await settle());
  const good = bank.routes["GET /settings/skills"];
  const steps: [string, () => unknown, string][] = [
    ["switched off", () => act(announceSkillsChanged), "0 skills, not read, null, null"],
    ["on", async () => (rerender({ on: true }), await settle()), "4 skills, read, null, null"],
    ["a skill more", async () => (bank.skills.push(aSkill("new", "new")), await list(good)()), "5 skills, read, null, null"],
    ["the daemon fails", list(new Status(500, { error: "locked" })), "5 skills, read, locked, null"],
    ["an answer of another shape", list({ skills: null }), "5 skills, read, Invalid skill bank response, null"],
    ["refused", list(refused("Only Maintainers read the skills.")), "0 skills, read, Only Maintainers read the skills., Only Maintainers read the skills."],
    ["back", list(good), "5 skills, read, null, null"],
  ];
  const got: [string, string][] = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, look()]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  unmount();
  // The first read fails, or answers a page that is gone.
  for (const answer of [refused("No."), { skills: 1 }, new Status(502)]) {
    bank.on("GET /settings/skills", answer);
    const first = renderHook(() => useSkillBank()).result;
    await settle();
    got.push(["at first", `${first.current.loaded}, ${first.current.error}, ${first.current.refused}`]);
  }
  expect(got.slice(steps.length)).toEqual([["at first", "true, No., No."], ["at first", "true, Invalid skill bank response, null"], ["at first", "true, GET /settings/skills failed: 502, null"]]);
  const slow = later({ skills: [], folders: [], root_path: "" });
  bank.on("GET /settings/skills", slow.answer);
  cleanup();
  const gone = renderHook(() => useSkillBank());
  gone.unmount();
  slow.release();
  await settle();
  expect(gone.result.current.loaded).toBe(false);
});
