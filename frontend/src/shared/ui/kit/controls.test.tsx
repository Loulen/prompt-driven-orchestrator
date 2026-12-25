// The kit's controls: what each state shows, says on hover and lets through; the keys of the groups;
// the texts, dates of nobody; the declared types extension authors copy.
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { Bell, Lock, Rocket, SquareTerminal } from "lucide-react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type ExtensionUiDeclared from "../../../../public/shared/pdo-extension-ui";
import { later, settle } from "../../../test/daemon";
import { seen } from "../../../test/seen";
import { extensionUiModule } from "../../extensions/uiModule";
import * as kit from "./index";
import { MultiSelect } from "./MultiSelect";
import { withCode } from "../withCode";
import { NODE_STATUS, RUN_STATUS } from "./statusMeta";

const { Banner, Button, Checkbox, Chip, EmptyState, Field, IconButton, Kbd, KeyValue, Section, Segmented, SplitButton, StatusIcon, Switch, Tabs, TextInput, Select } = kit;

let clock = Date.parse("2026-12-01T09:00:00Z");
beforeEach(() => {
  clock += 3_600_000;
  vi.useFakeTimers({ now: clock });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

/** What a browser does of a key on a button: a click, unless the page took the key. */
const press = (el: Element, key: string) => fireEvent.keyDown(el, { key }) && fireEvent.click(el);
/** What the hover says of a control, then the pointer leaves. */
async function hover(el: Element): Promise<string | null> {
  fireEvent.pointerEnter(el);
  fireEvent.pointerMove(el);
  await settle(300);
  const said = screen.queryByRole("tooltip")?.textContent ?? null;
  fireEvent.pointerLeave(el);
  await settle(1000);
  return said;
}

it("each state of a button: what it shows, what its hover says, and whether a click, Enter and Space go through", async () => {
  const why = "You can't change Runs in Project P. Ask an administrator of P.";
  const entries = [{ label: "Approve with a note" }];
  type Look = { shows: string; done: number; says: string | null; is?: string };
  const buttons: Record<string, [(onClick: () => void) => React.ReactElement, Look]> = {
    live: [(go) => <Button icon={Rocket} onClick={go}>Deploy</Button>, { shows: "[<rocket>Deploy]", done: 3, says: null }],
    refused: [(go) => <Button disabledReason={why} onClick={go}>Deploy</Button>, { shows: "[off Deploy]", done: 0, says: why }],
    "at work, in the present tense": [
      (go) => <Button icon={Rocket} pending="Deploying…" onClick={go}>Deploy</Button>,
      { shows: "[off <loader-circle>Deploying…]", done: 0, says: null, is: "busy" },
    ],
    "at work, its own text": [(go) => <Button pending onClick={go}>Deploy</Button>, { shows: "[off <loader-circle>Deploy]", done: 0, says: null, is: "busy" }],
    "refused wins over at work": [(go) => <Button pending="Deploying…" disabledReason={why} onClick={go}>Deploy</Button>, { shows: "[off Deploy]", done: 0, says: why }],
    "an icon, its shortcut and its count": [(go) => <IconButton icon={Bell} label="Inbox" kbd="I" badge={3} onClick={go} />, { shows: "[<bell> 3]", done: 3, says: "Inbox (I)" }],
    "a count past 99": [(go) => <IconButton icon={Bell} label="Inbox" badge={120} pressed onClick={go} />, { shows: "[on <bell> 99+]", done: 3, says: "Inbox" }],
    "a count of nothing": [(go) => <IconButton icon={Bell} label="Inbox" badge={0} description="Nothing new" onClick={go} />, { shows: "[<bell> Inbox]", done: 3, says: "InboxNothing new" }],
    "an icon refused": [(go) => <IconButton icon={Bell} label="Inbox" description="Nothing new" disabledReason={why} onClick={go} />, { shows: "[off <bell> Inbox]", done: 0, says: `Inbox${why}` }],
    "split, without a variant": [(go) => <SplitButton onClick={go}>Approve</SplitButton>, { shows: "[Approve]", done: 3, says: null }],
    split: [(go) => <SplitButton onClick={go} entries={entries}>Approve</SplitButton>, { shows: "[Approve] [<chevron-down> More actions]", done: 3, says: null }],
    "split, not ready": [
      (go) => <SplitButton onClick={go} entries={entries} pendingReason="Missing outputs: out, final">Approve</SplitButton>,
      { shows: "[off Approve] [<chevron-down> More actions]", done: 0, says: "Missing outputs: out, final", is: "true" },
    ],
    "split, refused before not ready": [
      (go) => <SplitButton onClick={go} entries={entries} disabledReason={why} pendingReason="Missing outputs: out">Approve</SplitButton>,
      { shows: "[off Approve] [<chevron-down> More actions]", done: 0, says: why },
    ],
    "split, at work": [
      (go) => <SplitButton onClick={go} entries={entries} pending="Approving…" pendingReason="Missing outputs: out" menuLabel="More approve options">Approve</SplitButton>,
      { shows: "[off <loader-circle>Approving…] [<chevron-down> More approve options]", done: 0, says: null, is: "busy" },
    ],
  };
  const got: Record<string, Look> = {};
  for (const [name, [ui]] of Object.entries(buttons)) {
    const go = vi.fn();
    const { container, unmount } = render(ui(go));
    const [main] = screen.getAllByRole("button");
    fireEvent.click(main);
    press(main, "Enter");
    press(main, " ");
    // Greyed, never `disabled`: the keyboard reaches it, and its hover says why.
    expect([name, (main as HTMLButtonElement).disabled]).toEqual([name, false]);
    // And leaves it: Tab is never held back.
    expect([name, fireEvent.keyDown(main, { key: "Tab" })]).toEqual([name, true]);
    const look: Look = { shows: seen(container).join(" "), done: go.mock.calls.length, says: await hover(main) };
    if (main.dataset.pending) look.is = main.dataset.pending;
    got[name] = look;
    unmount();
  }
  expect(got).toEqual(Object.fromEntries(Object.entries(buttons).map(([name, [, look]]) => [name, look])));
});

it("the size and the weight asked for reach the stylesheet, and no other", () => {
  const options = [{ value: "a", label: "A" }];
  const pick = { label: "Branch", options, onChange: () => {} };
  const looks: [React.ReactElement, string][] = [
    [<Button>Go</Button>, "d-btn"],
    [<Button tone="primary">Go</Button>, "d-btn d-btn--primary"],
    [<Button tone="ghost" size="sm">Go</Button>, "d-btn d-btn--ghost d-btn--sm"],
    [<Button tone="danger">Go</Button>, "d-btn d-btn--danger"],
    [<IconButton icon={Bell} label="Go" />, "d-icon"],
    [<IconButton icon={Bell} label="Go" size="sm" tone="danger" />, "d-icon d-icon--sm d-icon--danger"],
    [<Select {...pick} value="a" />, "d-sel > d-sel__val"],
    [<Select {...pick} value={null} size="sm" mono />, "d-sel d-sel--sm d-sel--mono > d-sel__val d-sel__val--ph"],
    [<MultiSelect {...pick} plural="branches" values={["a"]} />, "d-sel > d-sel__val"],
    [<MultiSelect {...pick} plural="branches" values={[]} size="sm" />, "d-sel d-sel--sm > d-sel__val d-sel__val--ph"],
  ];
  const got = looks.map(([ui]) => {
    const { container, unmount } = render(ui);
    const names = [...container.querySelectorAll("button, .d-sel__val")].map((el) => el.className).join(" > ");
    unmount();
    return names;
  });
  expect(got).toEqual(looks.map(([, names]) => names));
});

it("a button bound to its work sends it once, and is itself again when the work ends, well or badly", async () => {
  const failed: string[] = [];
  function Approve({ work }: { work: () => Promise<unknown> }) {
    const { pending, run } = kit.usePending();
    return (
      <Button pending={pending && "Approving…"} onClick={() => void run(work).catch((e: Error) => failed.push(e.message))}>
        Approve
      </Button>
    );
  }
  for (const outcome of [() => null, () => Promise.reject(new Error("refused"))]) {
    const { answer, release } = later(null);
    const work = vi.fn(() => answer().then(outcome));
    const { container, unmount } = render(<Approve work={work} />);
    // Two clicks before the page has drawn the first one.
    act(() => {
      screen.getByRole("button").click();
      screen.getByRole("button").click();
    });
    expect([work.mock.calls.length, seen(container)]).toEqual([1, ["[off <loader-circle>Approving…]"]]);
    expect(container.querySelector("svg")).toHaveClass("d-spin");
    release();
    await settle();
    expect(seen(container)).toEqual(["[Approve]"]);
    fireEvent.click(screen.getByRole("button"));
    expect(work).toHaveBeenCalledTimes(2);
    unmount();
  }
  expect(failed).toEqual(["refused"]);
});

it("a split button's chevron opens its variants, tells their state, and says what it holds", async () => {
  const chosen: string[] = [];
  render(
    <SplitButton
      menuLabel="More approve options"
      chevronTip="Auto-approve armed"
      indicator
      data-testid="approve"
      onClick={() => chosen.push("Approve")}
      entries={[
        { label: "Auto-approve when ready", checked: true, disabled: true, onSelect: () => chosen.push("armed twice") },
        { label: "Approve with a note", onSelect: () => chosen.push("note") },
        { label: "Approve all", disabledReason: "Only a Maintainer.", onSelect: () => chosen.push("all") },
      ]}
    >
      Approve
    </SplitButton>,
  );
  const chevron = screen.getByRole("button", { name: "More approve options" });
  expect([chevron.dataset.testid, chevron.dataset.indicator, chevron.querySelectorAll(".d-split__dot").length, chevron.getAttribute("aria-haspopup"), await hover(chevron)]).toEqual(["approve-menu", "true", 1, "menu", "Auto-approve armed"]);
  for (const key of ["ArrowDown", "ArrowUp"]) {
    chevron.focus();
    fireEvent.keyDown(chevron, { key });
    await settle(50);
    const menu = screen.getByRole("menu", { name: "More approve options" });
    expect(document.activeElement).toBe(within(menu).getByRole("menuitem", { name: "Approve with a note" }));
    const armed = within(menu).getByRole("menuitemcheckbox", { name: "Auto-approve when ready" });
    expect([armed.getAttribute("aria-checked"), armed.getAttribute("aria-disabled")]).toEqual(["true", "true"]);
    fireEvent.click(armed);
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Approve all" }));
    expect(screen.getByTestId("menu-disabled-reason")).toHaveTextContent("Only a Maintainer.");
    press(document.activeElement!, "Enter");
    expect([screen.queryByRole("menu"), document.activeElement]).toEqual([null, chevron]);
  }
  expect(chosen).toEqual(["note", "note"]);
  fireEvent.click(chevron);
  expect(screen.queryByRole("menu")).not.toBeNull();
  fireEvent.click(chevron);
  expect(screen.queryByRole("menu")).toBeNull();
});

it("the keys of a group of choices and of a strip of tabs: they turn round, and step over what is off or refused", async () => {
  const items = [
    { value: "a", label: "Alpha", title: "The first", description: "Runs here" },
    { value: "b", label: "Beta", disabled: true },
    { value: "c", label: "Gamma", disabledReason: "Ask an administrator." },
    { value: "d", label: "Delta" },
    { value: "e", icon: SquareTerminal, title: "Terminal" },
  ];
  const picked: string[] = [];
  const Choices = () => {
    const [v, set] = useState("a");
    return <Segmented label="Scope" value={v} onChange={(to) => (picked.push(to), set(to))} items={items} />;
  };
  const Strip = () => {
    const [v, set] = useState("a");
    return (
      <Tabs
        label="Scope"
        value={v}
        onChange={(to) => (picked.push(to), set(to))}
        items={items.map(({ value, label, icon, title, disabled, disabledReason }) => ({
          ...{ value, icon, disabled, disabledReason, label: label ?? title ?? value, iconOnly: !label },
          ...(value === "d" ? { count: 50, mark: "edited" } : value === "a" ? { kbd: "1" } : {}),
        }))}
      />
    );
  };
  const walk: [string, string][] = [["ArrowRight", "d"], ["ArrowRight", "e"], ["ArrowRight", "a"], ["ArrowLeft", "e"], ["Home", "a"], ["End", "e"]];
  const vertical: [string, string][] = [["ArrowDown", "a"], ["ArrowUp", "e"]];
  const groups: [React.ReactElement, string, string, [string, string][], (string | null)[], string[]][] = [
    [<Choices />, "radio", "aria-checked", [...walk, ...vertical], ["The firstRuns here", null, "GammaAsk an administrator.", null, "Terminal"], ["[on Alpha] [off Beta] [off Gamma] [Delta] [<square-terminal> Terminal]"]],
    [
      <Strip />,
      "tab",
      "aria-selected",
      walk,
      ["Alpha (1)", null, "Ask an administrator.", null, "Terminal"],
      ["[on Alpha] [off Beta] [off Gamma] [Delta 50 edited] [<square-terminal> Terminal]"],
    ],
  ];
  for (const [ui, role, chosen, keys, tips, shows] of groups) {
    const { container, unmount } = render(ui);
    const all = () => screen.getAllByRole(role);
    const group = screen.getByRole(role === "tab" ? "tablist" : "radiogroup", { name: "Scope" });
    expect(seen(group)).toEqual(shows);
    if (role === "tab") expect([...group.querySelectorAll(".d-tab__n")].map((el) => el.textContent)).toEqual(["50", "edited"]);
    const said = [];
    for (const it of all()) said.push(await hover(it));
    expect(said).toEqual(tips);
    // A choice that says nothing more keeps its whole name on hover, for when it is cut.
    if (role === "radio") expect(all().map((el) => el.title)).toEqual(["", "Beta", "", "Delta", ""]);
    const got: [string, string][] = [];
    for (const [key] of keys) {
      fireEvent.keyDown(group, { key });
      const on = all().filter((el) => el.getAttribute(chosen) === "true");
      // One tab stop, and the focus on what was chosen.
      expect([on.length, all().filter((el) => el.tabIndex === 0), document.activeElement]).toEqual([1, on, on[0]]);
      got.push([key, items[all().indexOf(on[0])].value]);
    }
    expect(got).toEqual(keys);
    picked.length = 0;
    for (const it of all()) fireEvent.click(it);
    expect(picked).toEqual(["a", "d", "e"]);
    expect(fireEvent.keyDown(group, { key: "x" })).toBe(true);
    unmount();
    expect(container).toBeEmptyDOMElement();
  }
  // A group switched off as a whole.
  render(<Segmented label="Scope" disabled value="a" onChange={(to) => picked.push(`off ${to}`)} items={items} />);
  fireEvent.keyDown(screen.getByRole("radiogroup"), { key: "ArrowRight" });
  fireEvent.click(screen.getAllByRole("radio")[3]);
  expect(picked).toEqual(["a", "d", "e"]);
});

it("switches, boxes and fields carry their state and their error", () => {
  const said: [string, boolean][] = [];
  const say = (name: string) => (v: boolean) => said.push([name, v]);
  render(
    <>
      <Switch label="Auto deploy" checked={false} onChange={say("switch")} />
      <Switch label="Locked" checked disabled onChange={say("locked")} />
      <Checkbox label="All" checked={false} mixed onChange={say("all")} />
      <Checkbox label="Send me a mail" checked onChange={say("mail")}>
        Notify
      </Checkbox>
      <Field label="Replicas" help="1 to 20" error="Must be 1 to 20">
        <TextInput defaultValue="40" />
      </Field>
      <Field label="Branch">
        <TextInput id="branch" defaultValue="main" />
      </Field>
    </>,
  );
  const [auto, locked] = screen.getAllByRole("switch");
  expect([auto, locked].map((s) => [s.getAttribute("aria-label"), s.title, s.getAttribute("aria-checked")])).toEqual([
    ["Auto deploy", "Auto deploy", "false"],
    ["Locked", "Locked", "true"],
  ]);
  const all = screen.getByRole<HTMLInputElement>("checkbox", { name: "All" });
  const mail = screen.getByRole<HTMLInputElement>("checkbox", { name: "Notify" });
  expect([all.indeterminate, all.checked, mail.indeterminate, mail.checked]).toEqual([true, false, false, true]);
  for (const el of [auto, locked, all, mail]) fireEvent.click(el);
  expect(said).toEqual([["switch", true], ["all", true], ["mail", false]]);

  const replicas = screen.getByLabelText("Replicas");
  const error = screen.getByRole("alert");
  expect([error.textContent, replicas.getAttribute("aria-invalid"), replicas.getAttribute("aria-describedby")]).toEqual(["Must be 1 to 20", "true", error.id]);
  expect(screen.getByText("Replicas").title).toBe("1 to 20");
  const branch = screen.getByLabelText("Branch");
  expect([branch.id, branch.getAttribute("aria-invalid"), branch.getAttribute("aria-describedby")]).toEqual(["branch", null, null]);
});

it("the pieces that only show something: texts, states, progress, and a head that folds its section", () => {
  const removed = vi.fn();
  const long = "Editing as markdown replaces the blocks of this page when you save, comments included.";
  const pieces: [string, React.ReactElement, string[]][] = [
    ["chip", <Chip onRemove={removed} removeLabel="Remove production">production</Chip>, ["production [<x> Remove production]‹Remove production›"]],
    ["chip of a tone", <Chip tone="failed" title="Three tests failed">qa</Chip>, ["<circle-x> qa‹Three tests failed›"]],
    ["banner on one line, whole on hover", <Banner tone="awaiting" title="Approval" text={long} />, [`<circle-question-mark> Approval ${long}‹${long}›`]],
    ["its detail on hover", <Banner tone="failed" title="Failed" detail="The whole reason" />, ["<circle-x> Failed The whole reason‹The whole reason›"]],
    ["banner on several lines, nothing to hover", <Banner tone="awaiting" title={long} text="Then save" detail="Why" wrap actions={<Button>Edit</Button>} />, [`<circle-question-mark> ${long} Then save [Edit] Why`]],
    ["banner with its own icon", <Banner tone="skipped" icon={Lock} title="Read-only" />, ["<lock> Read-only"]],
    ["nothing yet", <EmptyState icon={Rocket} action={<Button>New environment</Button>}>No environment</EmptyState>, ["<rocket> No environment [New environment]"]],
    ["facts", <KeyValue rows={[{ k: "Commit", v: "b81e07d", mono: true }, { k: "Owner", v: <b>Ada</b>, tip: "Ada L." }]} />, ["Commit‹Commit› b81e07d‹b81e07d›", "Owner‹Owner› Ada‹Ada L.›"]],
    ["a key", <Kbd title="Search">Ctrl+K</Kbd>, ["Ctrl+K‹Search›"]],
    ["a text that names a field", <p>{withCode("Set `port` to `8080`, never to ``.")}</p>, ["Set port to 8080, never to ``."]],
    ["section", <Section title="Deploys" count={3} aside="2 live"><p>body</p></Section>, ["[<chevron-down> Deploys 3] 2 live", "body"]],
    ["section closed", <Section title="Deploys" count={0} closed><p>body</p></Section>, ["[<chevron-right> Deploys 0]"]],
  ];
  /** The part the stylesheet draws apart: its tone, its columns, its caps. */
  const drawn: Record<string, string[]> = {
    "banner with its own icon": [".lucide-lock.d-banner__icon"],
    "banner on several lines, nothing to hover": ["title", "text", "actions", "detail"].map((part) => `.d-banner[data-wrap] > .d-banner__${part}`),
    facts: [".d-kv__row > dt"],
    section: [".d-caps.d-sec__title"],
  };
  const got = pieces.map(([name, ui]) => {
    const { container, unmount } = render(ui);
    const lines = seen(container, { titles: true });
    // Every colour written on an element is a token of the Theme, never a value of its own.
    expect(container.innerHTML).not.toMatch(/#[0-9a-f]{3,8}\b|rgb\(|font-size:/i);
    expect([name, (drawn[name] ?? []).filter((part) => container.querySelector(part) === null)]).toEqual([name, []]);
    if (name === "nothing yet") expect(screen.getByRole("status")).toHaveTextContent("No environment");
    if (name === "a text that names a field") expect([...container.querySelectorAll("code.d-code")].map((el) => el.textContent)).toEqual(["port", "8080"]);
    if (name === "chip") fireEvent.click(screen.getByRole("button", { name: "Remove production" }));
    unmount();
    return [name, lines];
  });
  expect(got).toEqual(pieces.map(([name, , lines]) => [name, lines]));
  expect(removed).toHaveBeenCalledOnce();

  render(<Section title="Deploys"><p>body</p></Section>);
  const head = screen.getByRole("button", { name: "Deploys" });
  const folds = [head.getAttribute("aria-expanded")];
  for (let i = 0; i < 2; i++) {
    fireEvent.click(head);
    folds.push(`${head.getAttribute("aria-expanded")} ${screen.queryByText("body") ? "shown" : "hidden"}`);
  }
  expect(folds).toEqual(["true", "false hidden", "true shown"]);

  // A failure interrupts whoever listens, anything else waits; a bar tells how far, or that nobody knows.
  const { rerender } = render(<Banner tone="failed" title="Preparing" />);
  const bar = () => {
    const el = screen.queryByRole("progressbar");
    return el && [el.getAttribute("aria-label"), el.getAttribute("aria-valuenow"), el.dataset.indeterminate ?? null, (el.firstChild as HTMLElement).style.width];
  };
  expect([screen.getByRole("alert").textContent, bar()]).toEqual(["Preparing", null]);
  const bars = ([0.42, 1.7, -1, "indeterminate"] as const).map((progress) => {
    rerender(<Banner tone="skipped" title="Preparing" progress={progress} progressLabel={progress === 0.42 ? "Cloning" : undefined} />);
    return bar();
  });
  expect(bars).toEqual([["Cloning", "42", null, "42%"], ["Preparing", "100", null, "100%"], ["Preparing", "0", null, "0%"], ["Preparing", null, "true", ""]]);
  expect(screen.getByRole("status")).toHaveTextContent("Preparing");
});

it("every state of a Run and of a Node has its word, its icon and its colour", () => {
  const look = (el: Element) => `${el.getAttribute("aria-label")} ${seen(el.parentElement!)[0].slice(1).split(":")[0]} ${/--color-st-(\w+)/.exec(el.getAttribute("stroke")!)![1]}${el.classList.contains("d-spin") ? " turning" : ""}`;
  const looks = (icons: React.ReactElement[]) => {
    const { unmount } = render(<>{icons.map((icon, i) => <i key={i}>{icon}</i>)}</>);
    const out = screen.getAllByRole("img").map(look);
    unmount();
    return out;
  };
  const runs = Object.keys(RUN_STATUS) as (keyof typeof RUN_STATUS)[];
  const nodes = Object.keys(NODE_STATUS) as (keyof typeof NODE_STATUS)[];
  expect(looks(runs.map((status) => <StatusIcon kind="run" status={status} />))).toEqual([
    "Running loader-circle running turning",
    "Awaiting you circle-question-mark await",
    "Completed circle-check done",
    "Failed circle-x failed",
    "Skipped circle-arrow-right skipped",
    "Halted circle-stop blocked",
    "Paused circle-pause blocked",
    "Waiting for a Runner hourglass skipped",
    "Preparing loader-circle skipped",
    "Archived archive skipped",
    "Stalled hourglass skipped",
  ]);
  expect(looks(nodes.map((status) => <StatusIcon kind="node" status={status} />))).toEqual([
    "Pending circle skipped",
    "Waiting hourglass skipped",
    "Running loader-circle running turning",
    "Awaiting you circle-question-mark await",
    "Completed circle-check done",
    "Skipped circle-arrow-right skipped",
    "Failed circle-x failed",
    "Stopped circle-stop skipped",
    "Stale clock skipped",
    "Interrupted circle-slash await",
  ]);
  // A tone of an extension: its shape stays still, whatever the colour.
  const shapes = ["todo", "doing", "review", "done", null] as const;
  expect(looks(shapes.map((shape) => <StatusIcon kind="tone" status="running" shape={shape} label={`${shape}`} />))).toEqual(["todo circle running", "doing circle-dot running", "review circle-ellipsis running", "done circle-check running", "null loader-circle running turning"]);
});

it("the types extension authors copy declare every key of the module, and match it", () => {
  // The assignment is the check: a primitive whose props drift from the file fails the typecheck here.
  const declared: Pick<typeof ExtensionUiDeclared, keyof typeof ExtensionUiDeclared & keyof typeof kit> = extensionUiModule;
  const dts = readFileSync(join(import.meta.dirname, "../../../../public/shared/pdo-extension-ui.d.ts"), "utf8");
  const body = /declare const ExtensionUi: \{([\s\S]*?)\};/.exec(dts)![1];
  expect([...body.matchAll(/^\s*(\w+):/gm)].map((m) => m[1]).sort()).toEqual(Object.keys(declared).sort());
});

it("what a cut text and a waiting button look like, as the stylesheet draws them", () => {
  const css = readFileSync(join(import.meta.dirname, "kit.css"), "utf8");
  const rule = (selector: string) => {
    const at = css.indexOf(`\n  ${selector} {`);
    return Object.fromEntries([...css.slice(css.indexOf("{", at) + 1, css.indexOf("}", at)).matchAll(/([\w-]+):\s*([^;]+);/g)].map(([, name, value]) => [name, value]));
  };
  const rules: Record<string, Record<string, string>> = {
    // A choice that fills its line shares it, and ends a long name in an ellipsis.
    ".d-seg--fill": { display: "flex", width: "100%" },
    ".d-seg--fill .d-seg__btn": { flex: "1 1 0", "min-width": "0" },
    ".d-seg--fill .d-seg__btn > span": { "text-overflow": "ellipsis" },
    // A banner: one line by default; with `wrap`, its text under its title, neither cut, its actions on the right.
    ".d-banner__title": { "white-space": "nowrap" },
    ".d-banner__text": { "text-overflow": "ellipsis" },
    // Its reason, whole on lines of its own.
    ".d-banner[data-detail]": { "flex-wrap": "wrap" },
    ".d-banner__detail": { "flex-basis": "100%", "white-space": "pre-wrap", "overflow-wrap": "anywhere" },
    ".d-banner[data-wrap]": { display: "grid", "padding-block": "var(--g-2)" },
    ".d-banner[data-wrap] .d-banner__title": { "grid-row": "1", "white-space": "normal", "font-weight": "var(--w-regular)", "min-width": "0" },
    ".d-banner[data-wrap] .d-banner__text": { "grid-row": "2", "grid-column": "2", "white-space": "normal", "text-overflow": "clip", "font-weight": "var(--w-regular)" },
    ".d-banner[data-wrap] .d-banner__actions": { "grid-column": "3" },
    ".d-banner[data-wrap] .d-banner__detail": { "grid-column": "1 / -1" },
    // Not ready: a lighter ruby mixed in sRGB (oklch walks the hue through violet), its label from the page's text.
    ".d-btn--primary[data-pending]": { background: "color-mix(in srgb, var(--primary) 45%, var(--surface-1))", color: "color-mix(in srgb, var(--text) 78%, var(--primary))" },
  };
  expect(Object.fromEntries(Object.keys(rules).map((selector) => [selector, rule(selector)]))).toMatchObject(rules);
  const items = [{ value: "a", label: "Alpha" }];
  render(
    <>
      <Segmented label="Short" value="a" onChange={() => {}} items={items} />
      <Segmented label="Whole line" fill value="a" onChange={() => {}} items={items} />
    </>,
  );
  expect(screen.getAllByRole("radiogroup").map((group) => group.className)).toEqual(["d-seg", "d-seg d-seg--fill"]);
});
