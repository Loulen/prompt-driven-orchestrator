import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { revealCanvasNodes } from "../lib/canvasReveal";
import { useRunSearchStore } from "../run/store/runSearchStore";
import { useSupportAgent } from "../session/store/supportAgentStore";
import { DEFAULT_UI_SCALE, setUiScale } from "../lib/uiScale";
import { forgetSessionProfileNames, rememberProfileNames } from "../settings/model/profileNames";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import { resetPipelineReturn, usePipelineLinkReturn } from "../shared/extensions/pipelineLinkReturn";
import { dragCard, hit, holding, middle, pull, resize, rim, view, within } from "../test/canvasPage";
import { cards, changed, daemon, openEditor, picked, startEditor, stopEditor, store, tab, toasts } from "../test/editor";
import { flow, node } from "../test/pipelineDoc";
import { runOf } from "../test/runs";
import { at, click, look, press, settle, shown } from "../test/steps";

beforeEach(startEditor);
afterEach(() => (forgetSessionProfileNames(), setUiScale(DEFAULT_UI_SCALE), resetPipelineReturn(), stopEditor()));
const put = (x: number, y: number) => ({ view: { x, y } });
const pair = (over = {}) => flow([node("a", put(0, 0)), node("b", put(400, 200))], ["a.out>b.in"], over);

it("says what is wrong with a pipeline on one line, and what could be better until it is dismissed", async () => {
  const list = [{ name: "found", port_type: "markdown", frontmatter: { items: { type: "list" } } }] as never;
  const p = flow(
    [
      node("scout", { ...put(0, 0), outputs: list }),
      node("work", { ...put(300, 0), agent_choice: { mode: "profile", profile_id: "zed" }, skills: [{ id: "s1", name: "Drawing" }, { id: "known", name: "Known" }] as never }),
      node("sum", put(600, 0)),
    ],
    ["scout.found>work.in", "scout.found>sum.in"],
  );
  await openEditor({ p: { pipeline: p, prompts: {}, diagnostics: ["`work` reads **nothing**"] }, nudged: flow(p.nodes.map((n) => ({ ...n, agent_choice: undefined, skills: [] })), ["scout.found>work.in"]), fanned: flow([node("scout", { outputs: list }), node("work")], ["scout.found>work.in"], { loops: [{ id: "l", kind: "collection", members: ["work"], over: "scout.found" }] }), clean: pair(), named: flow([node("work", { agent_choice: { mode: "profile", profile_id: "old" } })]), two: flow(["work", "sum"].map((id) => node(id, { agent_choice: { mode: "profile", profile_id: "old" } }))) }, {
    runs: { r1: { pipeline: p, prompts: {}, run: {}, diagnostics: ["`work` reads **nothing**"] } },
    before: (d) => d.on("GET /settings/skills", { skills: [{ id: "known", name: "Known" }], folders: [], root_path: "" }),
  });
  // A profile this browser knew before it was deleted is called by its name.
  rememberProfileNames([{ id: "old", name: "Reviewer fast" }]);
  const seen: unknown[] = [look("lint-banner")];
  await click("lint-banner-toggle");
  seen.push(look("lint-banner"));
  await click("lint-banner-dismiss-fanout:work");
  await click("lint-banner-toggle");
  seen.push(look("lint-banner"));
  for (const id of ["nudged", "fanned", "clean", "named", "two", "p"]) {
    await act(() => store().openPipeline(id));
    await settle(100);
    seen.push([id, look("lint-banner")]);
  }
  await act(() => store().openPipeline("nudged"));
  await settle(100);
  await click("lint-banner-dismiss-fanout:work");
  seen.push(look("lint-banner"));
  // One line, too long for the page: it unfolds.
  await act(() => store().openPipeline("named"));
  await settle(100);
  const wide = vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(900);
  await act(() => store().openPipeline("clean"));
  await act(() => store().openPipeline("named"));
  await settle(100);
  // What a style sheet cuts, no line says: the class that lets the message take all its lines.
  const whole = () => at("lint-banner").querySelector(".cv-line__msg")!.className;
  seen.push(look("lint-banner"), whole());
  wide.mockRestore();
  await click("lint-banner-toggle");
  seen.push(look("lint-banner"), whole());
  // The pipeline of a Run is as it was launched: nothing to warn of.
  await act(() => store().openRunPipeline("r1"));
  await settle(100);
  seen.push([tab().id, tab().diagnostics, look("lint-banner")]);
  expect(seen).toEqual([
    ["<triangle-alert: Warning> 5 work reads **nothing**‹`work` reads **nothing**› [Show<chevron-down>]"],
    [
      "<triangle-alert: Warning> 5 work reads **nothing**‹`work` reads **nothing**› [Hide<chevron-up>]",
      "<triangle-alert: Warning> Agent profile zed no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.‹Agent profile zed no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.›",
      "<triangle-alert: Warning> Skill Drawing no longer exists in the bank. Node WORK runs without it; the pipeline still launches.‹Skill Drawing no longer exists in the bank. Node WORK runs without it; the pipeline still launches.›",
      `<lightbulb: Suggestion> "SCOUT" emits a list into "WORK". Select the member(s) and choose "fan out over a collection" to run one lap per item.‹"SCOUT" emits a list into "WORK". Select the member(s) and choose "fan out over a collection" to run one lap per item.› [<x> Dismiss suggestion]`,
      `<lightbulb: Suggestion> "SCOUT" emits a list into "SUM". Select the member(s) and choose "fan out over a collection" to run one lap per item.‹"SCOUT" emits a list into "SUM". Select the member(s) and choose "fan out over a collection" to run one lap per item.› [<x> Dismiss suggestion]`,
    ],
    ["<triangle-alert: Warning> 4 work reads **nothing**‹`work` reads **nothing**› [Show<chevron-down>]"],
    [
      "nudged",
      [
        `<lightbulb: Suggestion> 1 "SCOUT" emits a list into "WORK". Select the member(s) and choose "fan out over a collection" to run one lap per item.‹"SCOUT" emits a list into "WORK". Select the member(s) and choose "fan out over a collection" to run one lap per item.› [<x> Dismiss suggestion]`,
      ],
    ],
    ["fanned", null],
    ["clean", null],
    ["named", [
      "<triangle-alert: Warning> 1 Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.‹Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.›",
    ]],
    ["two", ["<triangle-alert: Warning> 2 Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.‹Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.› [Show<chevron-down>]"]],
    ["p", ["<triangle-alert: Warning> 4 work reads **nothing**‹`work` reads **nothing**› [Show<chevron-down>]"]],
    null,
    [
      "<triangle-alert: Warning> 1 Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.‹Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.› [Show<chevron-down>]",
    ],
    "cv-line__msg",
    [
      "<triangle-alert: Warning> 1 Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.‹Agent profile Reviewer fast no longer exists. Node WORK falls back to the next tier. Pick a profile or set Custom.› [Hide<chevron-up>]",
    ],
    "cv-line__msg cv-line__msg--full",
    ["__run__r1", ["`work` reads **nothing**"], null],
  ]);
});

it("opens from its bar the assistant of a pipeline, the search of a Run, and what an extension adds to it", async () => {
  setBundleLoader(async () => ({ tell: ({ run }: { run: { id: string } }, host: { notify: (words: string) => void }) => host.notify(`told of ${run.id}`) }));
  const ide = { location: "run/toolbar", id: "ide", label: "Open the IDE", type: "action", command: "demo.ide" };
  await openEditor({ p: pair({ name: "Ship it" }) }, {
    runs: { r1: { pipeline: pair(), prompts: {}, run: {} } },
    run: runOf(),
    before: (d) => d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [{ id: "demo.ide", title: "Open the IDE", export: "tell" }], locations: [], contributions: [ide] } }]),
  });
  const bar = () => [...at("edit-toolbar").querySelectorAll(".cv-tb__sep, button, a")].map((el) => (el.matches(".cv-tb__sep") ? "|" : `${el.getAttribute("aria-label")}${el.getAttribute("aria-pressed") === "true" ? " (on)" : ""}`)).join(" ");
  const seen: unknown[] = [bar()];
  await act(async () => store().openPipeline("p"));
  await settle(100);
  seen.push(bar(), useRunSearchStore.getState().runId);
  await click("toolbar-info");
  seen.push(bar());
  await click("toolbar-info");
  await click("toolbar-assistant");
  seen.push(useSupportAgent.getState().dialog);
  await act(async () => store().openRunPipeline("r1"));
  await settle(100);
  await click("toolbar-search");
  seen.push([useRunSearchStore.getState().runId, bar()]);
  await click("toolbar-search");
  seen.push([useRunSearchStore.getState().runId, bar()]);
  await click(screen.getByRole("button", { name: "Open the IDE" }));
  seen.push(toasts());
  expect(seen).toEqual([
    "Edit | Fit view Zoom in Zoom out | Open the IDE Review Search the Run's transcripts Pipeline info",
    "Add | Undo Redo | Fit view Zoom in Zoom out | Pipeline assistant Pipeline info",
    null,
    "Add | Undo Redo | Fit view Zoom in Zoom out | Pipeline assistant Pipeline info (on)",
    { question: "/pipeline-doctor source pipeline : Ship it question : " },
    ["r1", "Edit | Fit view Zoom in Zoom out | Open the IDE Review Search the Run's transcripts (on) Pipeline info"],
    [null, "Edit | Fit view Zoom in Zoom out | Open the IDE Review Search the Run's transcripts Pipeline info"],
    ["<info> told of r1‹told of r1› [<x> Dismiss]‹Dismiss›"],
  ]);
});

it("leads back to the screen its link was followed from", async () => {
  await openEditor({ p: pair(), other: pair() });
  const back = vi.spyOn(window.history, "back").mockImplementation(() => {});
  const seen = [shown("pipeline-link-back")];
  await act(async () => usePipelineLinkReturn.setState({ back: { tabId: "p", label: "Panel" } as never }));
  const first = look("edit-toolbar");
  await act(() => store().openPipeline("other"));
  seen.push(shown("pipeline-link-back"));
  await act(() => store().openPipeline("p"));
  await click("pipeline-link-back");
  seen.push(shown("pipeline-link-back"));
  expect([seen, first, back.mock.calls.length]).toEqual([
    [false, false, false],
    [
      "[<arrow-left>Back to Panel] [<plus> Add] [off <undo2> Undo] [off <redo2> Redo] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<bot> Pipeline assistant] [<info> Pipeline info]",
    ],
    1,
  ]);
});

it("undoes, redoes and saves from the keyboard, but never while a text is typed", async () => {
  await openEditor({ p: pair() });
  const buttons = () => look("edit-toolbar")![0].match(/\[(off )?<(undo2|redo2)> \w+\]/g);
  const seen: unknown[] = [buttons()];
  const now = (what: string) => seen.push([what, changed(), buttons()]);
  await dragCard("a", 100, 0);
  now("moved");
  // Each says what it replays.
  expect(look("toolbar-undo")).toEqual(["[<undo2> Undo move A]"]);
  await press("z", { ctrlKey: true });
  now("Ctrl+Z");
  expect(look("toolbar-redo")).toEqual(["[<redo2> Redo move A]"]);
  await press("Z", { metaKey: true, shiftKey: true });
  now("Cmd+Shift+Z");
  await press("z", { metaKey: true });
  await press("y", { ctrlKey: true });
  now("Cmd+Z, Ctrl+Y");
  await press("z");
  now("z alone");
  await click("toolbar-undo");
  now("the button");
  await click("toolbar-redo");
  now("the other one");
  await hit(middle("a"));
  const field = document.querySelector<HTMLElement>("[data-testid=pane] input, [data-testid=pane] textarea")!;
  field.focus();
  const kept = [await press("z", { ctrlKey: true }), await press("y", { ctrlKey: true })];
  now("in a field");
  const saved = await press("s", { ctrlKey: true });
  await settle(300);
  seen.push([kept, saved, store().saveVersionFor, daemon.sent()]);
  expect(seen).toEqual([
    ["[off <undo2> Undo]", "[off <redo2> Redo]"],
    ["moved", ["- a agent A @0,0 out out", "+ a agent A @100,0 out out"], ["[off <redo2> Redo]"]],
    ["Ctrl+Z", ["- a agent A @100,0 out out", "+ a agent A @0,0 out out"], ["[off <undo2> Undo]"]],
    ["Cmd+Shift+Z", ["- a agent A @0,0 out out", "+ a agent A @100,0 out out"], ["[off <redo2> Redo]"]],
    ["Cmd+Z, Ctrl+Y", [], ["[off <redo2> Redo]"]],
    ["z alone", [], ["[off <redo2> Redo]"]],
    ["the button", ["- a agent A @100,0 out out", "+ a agent A @0,0 out out"], ["[off <undo2> Undo]"]],
    ["the other one", ["- a agent A @0,0 out out", "+ a agent A @100,0 out out"], ["[off <redo2> Redo]"]],
    ["in a field", [], ["[off <redo2> Redo]"]],
    [[true, true], false, "p", []],
  ]);
});

it("opens on the whole drawing, never larger than drawn, and again as the pane opens, until the reader moves it", async () => {
  await openEditor({ p: flow([node("a", put(0, 0)), node("b", put(1800, 900))]), small: pair() });
  const seen: unknown[] = [];
  const now = (what: string) => {
    const { x, y, zoom } = view();
    seen.push(`${what}: ${Math.round(x)},${Math.round(y)} × ${zoom.toFixed(3)} ${look(document.querySelector("[data-testid=canvas-zoom]")!)}`);
  };
  now("opened");
  expect(document.querySelector("[data-testid=canvas-zoom]")!.parentElement).toHaveClass("bottom", "left");
  await settle(5000);
  await hit(middle("a"));
  await resize(900);
  now("the pane opened on the first view");
  await hit({ x: 900, y: 500 });
  await resize(1400);
  now("closed on it");
  await resize(1200);
  now("the window narrowed");
  await click("toolbar-fit");
  await settle(300);
  now("fitted by hand");
  await hit(middle("a"));
  await resize(900);
  now("the pane opened on it");
  await click("toolbar-zoom-in");
  await settle(300);
  now("zoomed in");
  await hit({ x: 900, y: 500 });
  await resize(1200);
  now("the pane closed on a view the reader moved");
  await act(() => store().openPipeline("small"));
  await settle(300);
  now("a small one");
  await click("toolbar-zoom-out");
  await settle(300);
  now("zoomed out");
  await act(async () => setUiScale(100));
  await settle(300);
  now("the interface at 100 %");
  await act(async () => revealCanvasNodes(["a"]));
  await settle(400);
  now("a card in sight, asked for");
  await act(() => store().openPipeline("p"));
  await settle(300);
  for (let i = 0; i < 12; i++) {
    await click("toolbar-zoom-in");
    await settle(200);
  }
  now("as near as it goes");
  await act(async () => revealCanvasNodes(["b"]));
  await settle(400);
  now("a card out of sight, asked for");
  await act(async () => revealCanvasNodes(["a", "b"]));
  await settle(400);
  now("two far cards");
  await act(async () => revealCanvasNodes(["nobody"]));
  await settle(400);
  now("no such card");
  expect(seen).toEqual([
    "opened: 24,175 × 0.673 56%‹Canvas zoom›",
    "the pane opened on the first view: 24,295 × 0.424 35%‹Canvas zoom›",
    "closed on it: 24,175 × 0.673 56%‹Canvas zoom›",
    "the window narrowed: 24,175 × 0.673 56%‹Canvas zoom›",
    "fitted by hand: 24,223 × 0.574 48%‹Canvas zoom›",
    "the pane opened on it: 0,223 × 0.574 48%‹Canvas zoom›",
    "zoomed in: -90,168 × 0.688 57%‹Canvas zoom›",
    "the pane closed on a view the reader moved: 60,168 × 0.688 57%‹Canvas zoom›",
    "a small one: 235,341 × 1.200 100%‹Canvas zoom›",
    "zoomed out: 296,368 × 1.000 83%‹Canvas zoom›",
    "the interface at 100 %: 296,368 × 1.000 100%‹Canvas zoom›",
    "a card in sight, asked for: 296,368 × 1.000 100%‹Canvas zoom›",
    "as near as it goes: -8,235 × 2.000 200%‹Canvas zoom›",
    "a card out of sight, asked for: -3208,-1353 × 2.000 200%‹Canvas zoom›",
    "two far cards: 24,235 × 0.574 57%‹Canvas zoom›",
    "no such card: 24,235 × 0.574 57%‹Canvas zoom›",
  ]);
});

it("shows a version read only, and brings it back into the draft as one change", async () => {
  const old = flow([node("a", put(0, 0)), node("gone", put(0, 200))], [], { name: "Old name" });
  await openEditor({ p: { pipeline: pair({ name: "p" }), prompts: { a: "New." }, versions: [{ number: 2, title: "Second", pipeline: pair({ name: "p" }), prompts: { a: "New." }, saved_at: "2026-12-01T10:00:00Z" }, { author: { kind: "identified", namespace: "t", id: "theo" }, number: 1, title: "First", pipeline: old, prompts: { a: "Old." }, saved_at: "2026-10-14T10:00:00Z" }] } });
  await act(() => store().loadPipelines());
  await act(() => store().openPipelineVersion("p", 1));
  await settle(300);
  const seen: unknown[] = [look("canvas")!.slice(0, 3), look("tabs"), shown("edit-toolbar"), cards().length];
  await dragCard("a", 40, 0);
  await pull([rim("a", "bottom"), middle("gone")]);
  await press("z", { ctrlKey: true });
  await press("s", { ctrlKey: true });
  seen.push([changed(), store().saveVersionFor, daemon.sent().filter((l) => !l.startsWith("POST /actors"))]);
  await click("version-banner-restore");
  await settle(500);
  seen.push([tab().id, changed(), tab().prompts, tab().pipeline.name, toasts(), look("version-line-draft")]);
  await press("z", { ctrlKey: true });
  await settle(100);
  seen.push(["undone", changed()]);
  daemon.options.canWrite = false;
  daemon.down(true);
  await settle(200);
  daemon.down(false);
  await settle(60000);
  await act(() => store().openPipelineVersion("p", 1));
  await settle(300);
  await click("version-banner-restore");
  await settle(6000);
  seen.push([tab().id, changed(), toasts()]);
  await act(() => store().openPipelineVersion("p", 1));
  await click("version-banner-close");
  seen.push(store().openTabs.map((t) => t.id));
  expect(seen).toEqual([
    [
      "[<info> Pipeline info] <history> v1 First‹First› read only T(‹theo (t)› theo (t)‹theo (t)› Oct 14‹10/14/2026, 10:00:00 AM› [<rotate-ccw>Restore into draft] [<x> Close v1]",
      "<bot: Agent> A‹A›",
      "<bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
    ],
    ["[<file-code-corner> p.yaml <x>‹Close›]‹p.yaml› [on <file-code-corner> p.yaml @ v1 <x>‹Close›]‹p.yaml @ v1›"],
    false,
    2,
    [[], null, []],
    [
      "p",
      ["- b agent B @400,200 out out", "- a.out>b.in", "+ new1 agent GONE @0,200 out out"],
      { a: "Old." },
      "p",
      ["<circle-check> v1 restored into the draft‹v1 restored into the draft› [<x> Dismiss]‹Dismiss›"],
      ["<circle-dashed> Draft 3 changes since v2 [<history>Versions]"],
    ],
    ["undone", ["- new1 agent GONE @0,200 out out", "+ b agent B @400,200 out out", "+ a.out>b.in"]],
    [
      "p",
      [],
      [
        "<circle-alert> The draft is not open for writing: nothing was restored.‹The draft is not open for writing: nothing was restored.› [<x> Dismiss]‹Dismiss›",
      ],
    ],
    ["p"],
  ]);
});

it("opens in the pane what a click picks, and Pipeline info gives way", async () => {
  await openEditor({ p: pair({ notes: [{ id: "n", content: "hi", ...put(0, 300) }], loops: [{ id: "l", kind: "bounded", members: ["a", "b"], max_iter: 2 }] }) });
  const seen: unknown[] = [];
  const ringed: unknown[] = [];
  const line = document.querySelector("[data-testid=orthogonal-edge-hit-e-0]")!;
  const corner = document.querySelector("[data-testid=loop-region-header]")!;
  for (const [what, spot, on] of [["a card", middle("a")], ["the side of a card", rim("a", "right")], ["a note", middle("n")], ["a wire", { x: 300, y: 130 }, line], ["a loop's corner", { x: 600, y: -20 }, corner], ["the void", { x: 900, y: 500 }]] as [string, { x: number; y: number }, Element?][]) {
    await click("toolbar-info");
    const info = look("pane")![0];
    await hit(spot, { on });
    seen.push([what, info, picked(), (look("pane") ?? [])[0], changed()]);
    ringed.push([...document.querySelectorAll(".react-flow__node [data-selected]")].map((el) => el.closest<HTMLElement>(".react-flow__node")!.dataset.id));
    if (/pressed|\[on <info>/.test(look("edit-toolbar")![0])) await click("toolbar-info");
  }
  // What is picked wears the ring.
  expect(ringed).toEqual([["a"], ["a"], ["n"], [], ["region-l"], []]);
  expect(seen).toEqual([
    [
      "a card",
      "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "node a",
      "<bot: Agent> A‹A› a [<star> Save to library]‹Save to library›",
      [],
    ],
    [
      "the side of a card",
      "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "node a",
      "<bot: Agent> A‹A› a [<star> Save to library]‹Save to library›",
      [],
    ],
    [
      "a note",
      "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "note n",
      "<sticky-note> Note n‹Canvas note: never runs, no port, not in the diff›",
      [],
    ],
    ["a wire", "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›", "edge 0", "<arrow-right> A‹A› .out <arrow-right> B‹B›", []],
    ["a loop's corner", "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›", "region l", "<repeat> l‹l› loop", []],
    [
      "the void",
      "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "none",
      "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      [],
    ],
  ]);
});

it("only shows the drawing to a person who may read it", async () => {
  await openEditor({ p: pair() }, { before: (d) => (d.options.canWrite = false) });
  const seen: unknown[] = [look("edit-toolbar"), look("draft-presence")];
  await dragCard("a", 40, 0);
  await pull([rim("a", "bottom"), within("b", 30, 40)]);
  await hit(middle("a"), { button: 2 });
  await press("s", { ctrlKey: true });
  seen.push([changed(), shown("canvas-context-menu"), daemon.sent(), store().saveVersionFor]);
  await hit(middle("a"));
  seen.push(picked(), look("pane", { titles: false })!.slice(0, 3));
  expect(seen).toEqual([
    ["[<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<bot> Pipeline assistant] [<info> Pipeline info]"],
    ["<eye> read only‹You may read this pipeline, not change it›"],
    [[], false, [], null],
    "node a",
    ["<bot: Agent> A a <lock> read only", "[<chevron-down> Skills 0]", "Skills"],
  ]);
});

it("selects no text of the page while it draws a box over the cards", async () => {
  window.getSelection()!.removeAllRanges();
  await openEditor({ p: pair() });
  const text = () => [document.body.className, String(window.getSelection())];
  const word = () => window.getSelection()!.selectAllChildren(document.querySelector("[data-testid=canvas-zoom]")!);
  const seen: unknown[] = [];
  for (const end of ["on the canvas", "off the page"]) {
    word();
    seen.push([end, ...text()]);
    await holding("Shift", async () => {
      const drop = await pull([{ x: -30, y: 300 }, { x: 250, y: -30 }], { hold: true });
      seen.push(text());
      word();
      if (end === "off the page") fireEvent.pointerUp(window);
      else await drop();
      seen.push(text());
      if (end === "off the page") await drop();
    });
  }
  expect(seen).toEqual([["on the canvas", "", "100%"], ["pdo-box-selecting", ""], ["", ""], ["off the page", "", "100%"], ["pdo-box-selecting", ""], ["", "100%"]]);
});
