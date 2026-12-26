import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import type { NodeState } from "../shared/generated/NodeState";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import { foreground } from "../shared/lib/foreground";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import { flow, node } from "../test/pipelineDoc";
import { clock, runOf, step, undoes } from "../test/runs";
import { settingsDaemon } from "../test/settingsDaemon";
import { closeShell, daemon, follow, openShell, trigger, type World } from "../test/shell";
import { at, click, control, look, press, settle, shown, type } from "../test/steps";
import { held, refuse } from "../test/workspaceDaemon";
import "../pipeline/components/starterSetup/StarterSetupModal";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** The command field: what it lists, what it does with what is selected, and what it remembers. */
afterEach(closeShell);

const ship = flow([node("a"), node("b")], ["a.out>b.in"], { name: "ship" });
const defs = [{ id: "a", name: "Writer", node_type: "agent" }, { id: "b", name: "Reader", node_type: "agent" }] as never;
const run = (id: string, over: object = {}, a: Parameters<typeof step> = ["running"]) => ({ run: runOf({ a: step(...a) }, { run_id: id, pipeline_name: "ship", pipeline_id: "ship", node_defs: defs, ...over }), pipeline: ship });
const WORLD: World = { pipelines: { ship }, runs: { r1: run("r1"), r2: run("r2", { status: "completed", name: "Yesterday" }, ["completed"]) }, triggers: [trigger("nightly", "ship")] };
const palette = () => (shown("command-palette") ? look("command-palette") : null);
/** The rows in red, the greyed ones, and the counts that call for a look. */
const tones = () => [...document.querySelectorAll<HTMLElement>(".sh-pal__row--danger, .sh-pal__row--refused, .sh-pal__count[data-accent=true]")].map((el) => `${el.className.match(/--(danger|refused)/)?.[1] ?? "accent"}: ${el.querySelector(".sh-pal__label")?.textContent ?? `${el.textContent} ${el.title}`}`);
const open = () => press("k", { ctrlKey: true }, document.body);
const field = () => within(at("command-palette")).getByRole("combobox");
const here = () => `${window.location.hash || "/"} ${useEditStore.getState().selection.id ?? "-"}`;

it("opens from the keyboard, finds what is typed, goes there, and remembers it", async () => {
  await openShell("", WORLD);
  const seen: unknown[] = [];
  const held_ = [at("command-field").getAttribute("aria-expanded")];
  await open();
  held_.push(at("command-field").getAttribute("aria-expanded"));
  expect(held_).toEqual(["false", "true"]);
  seen.push(palette(), document.activeElement === field());
  await type(field(), "yest");
  // The letters typed, lit in what they found.
  seen.push(palette(), [...document.querySelectorAll("[role=option] mark")].map((lit) => lit.textContent));
  await press("Enter", {}, field());
  await settle(300);
  seen.push([palette(), here()]);
  await open();
  await type(field(), "ship");
  // The row the keys are on is brought into view.
  const shownRows: string[] = [];
  Element.prototype.scrollIntoView = function () {
    shownRows.push(this.textContent!);
  };
  for (const key of ["ArrowDown", "ArrowDown", "ArrowUp", "ArrowUp", "ArrowUp"]) {
    await press(key, {}, field());
    seen.push([key, look(document.querySelector("[role=option][aria-selected=true]")!)![0], shownRows.splice(0)]);
  }
  await type(field(), "nightly");
  await press("Enter", {}, field());
  await settle(300);
  seen.push(here());
  await open();
  seen.push(palette()!.slice(0, 6));
  await press("Escape", {}, field());
  await settle(300);
  seen.push([palette(), document.activeElement?.getAttribute("data-testid")]);
  expect(seen).toEqual([
    [
      "<search> {Search runs, pipelines, triggers, commands and extensions: (Search, or > for commands)}",
      "<square-chevron-right> Commands‹Commands›",
      "[on <plus> New run‹New run›]",
      "[<layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
      "[<zap> New trigger‹New trigger›]",
      "[<icon> Stats‹Stats›]",
      "[<icon> Settings‹Settings›]",
      "[<palette> Customize appearance‹Customize appearance›]",
      "[<chevron-down> Show all 8]",
      "<circle-question-mark> Support‹Support›",
      "[<circle-question-mark> Open support agent…‹Open support agent…›]",
      "[<bug> Report a bug…‹Report a bug…›]",
    ],
    true,
    [
      "<search> {Search runs, pipelines, triggers, commands and extensions: yest}",
      "<play> Runs‹Runs›",
      "[on <circle-check: Completed> Yesterday‹Yesterday›]",
      "<circle-question-mark> Support‹Support›",
      "[<circle-question-mark> Ask the support agent: yest‹Ask the support agent: yest›]",
    ],
    ["Yest"],
    [null, "#/runs/r2 -"],
    ["ArrowDown", "[on <zap> nightly‹nightly›]", ["nightly"]],
    ["ArrowDown", "[on <loader-circle: Running> r1‹r1›]", ["Runningr1"]],
    ["ArrowUp", "[on <zap> nightly‹nightly›]", ["nightly"]],
    ["ArrowUp", "[on <workflow> ship‹ship›]", ["ship"]],
    ["ArrowUp", "[on <workflow> ship‹ship›]", []],
    "#/pipelines/instance/ship -",
    [
      "<search> {Search runs, pipelines, triggers, commands and extensions: (Search, or > for commands)}",
      "<history> Recent‹Recent›",
      "[on <zap> nightly‹nightly›]",
      "[<circle-check: Completed> Yesterday‹Yesterday›]",
      "<square-chevron-right> Commands‹Commands›",
      "[<plus> New run‹New run›]",
    ],
    [null, "command-field"],
  ]);
});

it("offers what can be done with the node selected, as its panel does", async () => {
  const seen: unknown[] = [];
  const lap = (over: object) => ({ iterations: [{ iter: 1, status: "running", started_at: null, completed_at: null, ...over }] as never });
  const states: [string, NodeStatus, object, object][] = [
    ["at work", "running", {}, {}],
    ["at work, talking to somebody", "running", lap({ interactive: true }), {}],
    ["talking, approved in advance", "running", lap({ interactive: true, completion_released: true }), {}],
    ["waiting for somebody", "awaiting_user", {}, {}],
    ["done", "completed", {}, { status: "completed" }],
    ["done, after a talk", "completed", lap({ interactive: true, status: "completed" }), { status: "completed" }],
    ["failed", "failed", {}, { status: "failed" }],
    ["stale", "stale", {}, {}],
    ["passed over", "skipped", {}, {}],
    ["in a paused run", "running", {}, { status: "paused" }],
    ["in an archived run", "completed", {}, { status: "archived" }],
  ];
  const styles: unknown[] = [];
  for (const [what, status, state, over] of states) {
    await openShell("#/runs/r1/nodes/a", { ...WORLD, runs: { r1: run("r1", over, [status, state]) }, before: (d) => d.on("GET /runs/r1/nodes/a/io", { inputs: [], outputs: [{ port: "out", files: [], missing: status === "awaiting_user" }] }) });
    await open();
    await settle(300);
    const lines = palette()!;
    styles.push([what, ...tones()]);
    seen.push([what, ...lines.slice(lines.findIndex((l) => l.includes("Selection")) + 1, lines.findIndex((l) => l.includes("Commands")))]);
    await press("Escape", {}, field());
    await closeShell();
  }
  expect(styles).toEqual([
    ["at work", "danger: Stop"],
    ["at work, talking to somebody", "danger: Stop"],
    ["talking, approved in advance", "refused: Auto-approve when ready", "danger: Stop"],
    ["waiting for somebody", "refused: Approve", "danger: Stop"],
    ["done"],
    ["done, after a talk"],
    ["failed"],
    ["stale", "danger: Stop"],
    ["passed over"],
    ["in a paused run", "danger: Stop"],
    ["in an archived run"],
  ]);
  expect(seen).toEqual([
    [
      "at work",
      "[on <circle-check> Approve‹Approve› <loader-circle: Running> Writer‹Writer›]",
      "[<rotate-ccw> Retry‹Retry› <loader-circle: Running> Writer‹Writer›]",
      "[<square> Stop‹Stop› <loader-circle: Running> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <loader-circle: Running> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <loader-circle: Running> Writer‹Writer›]",
    ],
    [
      "at work, talking to somebody",
      "[on <circle-check> Approve‹Approve› <loader-circle: Running> Writer‹Writer›]",
      "[<lock-open> Auto-approve when ready‹Auto-approve when ready› <loader-circle: Running> Writer‹Writer›]",
      "[<rotate-ccw> Retry‹Retry› <loader-circle: Running> Writer‹Writer›]",
      "[<square> Stop‹Stop› <loader-circle: Running> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <loader-circle: Running> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <loader-circle: Running> Writer‹Writer›]",
    ],
    [
      "talking, approved in advance",
      "[on <circle-check> Approve‹Approve› <loader-circle: Running> Writer‹Writer›]",
      "[off <lock-open> Auto-approve when ready‹Auto-approve when ready› <loader-circle: Running> Writer‹Writer› <lock>Auto-approve armed‹Auto-approve armed›]",
      "[<rotate-ccw> Retry‹Retry› <loader-circle: Running> Writer‹Writer›]",
      "[<square> Stop‹Stop› <loader-circle: Running> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <loader-circle: Running> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <loader-circle: Running> Writer‹Writer›]",
    ],
    [
      "waiting for somebody",
      "[off on <circle-check> Approve‹Approve› <circle-question-mark: Awaiting you> Writer‹Writer› <lock>Missing outputs: out‹Missing outputs: out›]",
      "[<square> Stop‹Stop› <circle-question-mark: Awaiting you> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <circle-question-mark: Awaiting you> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <circle-question-mark: Awaiting you> Writer‹Writer›]",
    ],
    [
      "done",
      "[on <rotate-ccw> Retry‹Retry› <circle-check: Completed> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <circle-check: Completed> Writer‹Writer›]",
    ],
    [
      "done, after a talk",
      "[on <rotate-ccw> Retry‹Retry› <circle-check: Completed> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <circle-check: Completed> Writer‹Writer›]",
    ],
    [
      "failed",
      "[on <circle-check> Approve‹Approve› <circle-x: Failed> Writer‹Writer›]",
      "[<rotate-ccw> Retry‹Retry› <circle-x: Failed> Writer‹Writer›]",
      "[<rotate-ccw> Retry all‹Retry all› <circle-x: Failed> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <circle-x: Failed> Writer‹Writer›]",
    ],
    [
      "stale",
      "[on <rotate-ccw> Retry‹Retry› <clock: Stale> Writer‹Writer›]",
      "[<square> Stop‹Stop› <clock: Stale> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <clock: Stale> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <clock: Stale> Writer‹Writer›]",
    ],
    [
      "passed over",
      "[on <rotate-ccw> Retry‹Retry› <circle-arrow-right: Skipped> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <circle-arrow-right: Skipped> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <circle-arrow-right: Skipped> Writer‹Writer›]",
    ],
    [
      "in a paused run",
      "[on <square> Stop‹Stop› <loader-circle: Running> Writer‹Writer›]",
      "[<play> Resume‹Resume› <loader-circle: Running> Writer‹Writer›]",
      "[<copy> Copy run id‹Copy run id› <loader-circle: Running> Writer‹Writer›]",
    ],
    ["in an archived run", "[on <copy> Copy run id‹Copy run id› <circle-check: Completed> Writer‹Writer›]"],
  ]);
});

it("does it once asked, and says why the daemon refused", async () => {
  await openShell("#/runs/r1/nodes/a", { ...WORLD, before: (d) => {
    d.on("GET /runs/r1/nodes/a/io", { inputs: [], outputs: [] });
    for (const verb of ["stop", "done"]) d.on(`POST /runs/r1/nodes/a/${verb}`, null);
  } });
  const seen: unknown[] = [];
  const pick = async (words: string) => {
    await open();
    await settle(300);
    await type(field(), words);
    await press("Enter", {}, field());
    await settle(300);
    const dialog = screen.queryByRole("dialog");
    seen.push([words, dialog && look(dialog), daemon.sent(), look(document.querySelector(".d-toasts")!)]);
  };
  await pick("stop");
  await click(screen.getByRole("button", { name: "Cancel" }));
  await pick("stop");
  await click(within(screen.getByRole("dialog")).getByRole("button", { name: /Stop/ }));
  await settle(300);
  seen.push(daemon.sent());
  daemon.on("POST /runs/r1/commands", refuse("the run is over"));
  await pick("pause");
  daemon.on("POST /runs/r1/nodes/a/done", refuse("out is missing", 409));
  await pick("approve");
  const copied = vi.fn(async () => {});
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: copied } });
  await pick("copy run");
  seen.push(copied.mock.calls);
  expect(seen).toEqual([
    [
      "stop",
      [
        "Stop node Writer?‹Stop node Writer?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Ends its agent session[<info> Ends this conversation]",
        "Writer",
        "[Cancel] [Stop]",
      ],
      [],
      [],
    ],
    [
      "stop",
      [
        "Stop node Writer?‹Stop node Writer?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Ends its agent session[<info> Ends this conversation]",
        "Writer",
        "[Cancel] [Stop]",
      ],
      [],
      [],
    ],
    ["POST /runs/r1/nodes/a/stop"],
    [
      "pause",
      null,
      [`POST /runs/r1/commands {"kind":"pause_run"}`],
      ["<circle-alert> Pausing run failed: the run is over‹Pausing run failed: the run is over› [<x> Dismiss]‹Dismiss›"],
    ],
    [
      "approve",
      null,
      [`POST /runs/r1/commands {"kind":"mark_node_done","node_id":"a","iter":1}`],
      [
        "<circle-alert> Pausing run failed: the run is over‹Pausing run failed: the run is over› [<x> Dismiss]‹Dismiss›",
        "<circle-alert> the run is over‹the run is over› [<x> Dismiss]‹Dismiss›",
      ],
    ],
    [
      "copy run",
      null,
      [],
      [
        "<circle-alert> Pausing run failed: the run is over‹Pausing run failed: the run is over› [<x> Dismiss]‹Dismiss›",
        "<circle-alert> the run is over‹the run is over› [<x> Dismiss]‹Dismiss›",
        "<info> Run id copied‹Run id copied› [<x> Dismiss]‹Dismiss›",
      ],
    ],
    [["r1"]],
  ]);
});

it("asks before what loses work, and does the rest at once", async () => {
  const seen: unknown[] = [];
  // One lap per item of a list, all at work side by side: the node is not over while one is, though its last one is.
  const items = { iter: 2, iterations: (["running", "completed"] as const).map((status, i) => ({ iter: i + 1, status, started_at: clock("09:50"), completed_at: status === "running" ? null : clock("09:58") })) };
  const list = { collection_states: { fan: { region_id: "fan", total_items: 2, done: false, entry: "a", members: [] } } };
  const cases: [string, string, NodeStatus, string, number, Partial<NodeState>?, object?][] = [
    ["a node at work", "retry", "running", "running", 0],
    ["a node done, others after it", "retry", "completed", "completed", 2],
    ["a node passed over, one after it", "retry", "skipped", "running", 1],
    ["a node that failed", "retry", "failed", "failed", 0],
    ["a node whose machine was lost", "relaunch", "interrupted", "running", 2, { failure_reason: "runner_lost: the Runner r1 was declared lost" }],
    ["a node run once per item, the last one done", "retry", "running", "running", 0, items, list],
    ["its laps one after the other", "retry", "running", "running", 0, items],
    ["a node gone quiet", "stop", "stale", "running", 0],
    ["the whole run", "retry all", "failed", "failed", 0],
  ];
  for (const [what, words, status, state, after, over, ofRun] of cases) {
    await openShell("#/runs/r1/nodes/a", { ...WORLD, runs: { ...WORLD.runs, r1: run("r1", { status: state, ...ofRun }, [status, over]) }, before: (d) => {
      d.on("GET /runs/r1/nodes/a/io", { inputs: [], outputs: [] });
      d.on("GET /runs/r1/nodes/a/retry/preview", undoes(after));
      for (const verb of ["retry", "stop", "kill", "relaunch"]) d.on(`POST /runs/r1/nodes/a/${verb}`, null);
      // Its conversation cannot always be taken up again: it is said, never a silent new start.
      if (over?.failure_reason) d.on("POST /runs/r1/nodes/a/retry", { reason: "The transcript is gone: nothing at /srv/r1" });
      d.on("POST /runs/r1/commands", { run_id: "r2" });
    } });
    await open();
    await settle(300);
    await type(field(), words);
    await press("Enter", {}, field());
    await settle(300);
    const dialog = screen.queryByRole("dialog");
    const asked = dialog && [...look(dialog)!.slice(0, 1), ...look(dialog)!.slice(2)];
    const before = daemon.sent();
    if (dialog) await click(within(dialog).getAllByRole("button").at(-1)!);
    await settle(500);
    seen.push([what, asked, before, daemon.sent(), window.location.hash, ...(over?.failure_reason ? [look(document.querySelector(".d-toasts")!)] : [])]);
    // The Retry of its panel names the item on screen.
    if (ofRun) {
      await click(control("button", "Retry"));
      await settle(300);
      seen.push(daemon.sent(/retry/));
    }
    await closeShell();
  }
  expect(seen).toEqual([
    [
      "a node at work",
      ["Retry node Writer?‹Retry node Writer?›", "Ends its live session", "Writer", "[Cancel] [Retry]"],
      [],
      ["POST /runs/r1/nodes/a/retry"],
      "#/runs/r1/nodes/a",
    ],
    [
      "a node done, others after it",
      ["Retry node Writer?‹Retry node Writer?›", "Resets 2 downstream nodes", "Writer", "[Cancel] [Retry]"],
      [],
      ["POST /runs/r1/nodes/a/retry"],
      "#/runs/r1/nodes/a",
    ],
    [
      "a node passed over, one after it",
      ["Retry node Writer?‹Retry node Writer?›", "Resets 1 downstream node", "Writer", "[Cancel] [Retry]"],
      [],
      ["POST /runs/r1/nodes/a/retry"],
      "#/runs/r1/nodes/a",
    ],
    ["a node that failed", null, ["POST /runs/r1/nodes/a/retry"], [], "#/runs/r1/nodes/a"],
    [
      "a node whose machine was lost",
      ["Relaunch node Writer?‹Relaunch node Writer?›", "Resets 2 downstream nodes", "Writer", "[Cancel] [Relaunch]"],
      [],
      ["POST /runs/r1/nodes/a/retry"],
      "#/runs/r1/nodes/a",
      ["<info> Conversation not resumed: The transcript is gone‹Conversation not resumed: The transcript is gone: nothing at /srv/r1› [<x> Dismiss]‹Dismiss›"],
    ],
    ["a node run once per item, the last one done", null, ["POST /runs/r1/nodes/a/retry"], [], "#/runs/r1/nodes/a"],
    [`GET /runs/r1/nodes/a/retry/preview {"iter":"2"}`, `POST /runs/r1/nodes/a/retry {"iter":2}`],
    [
      "its laps one after the other",
      ["Retry node Writer?‹Retry node Writer?›", "Ends its live session", "Writer", "[Cancel] [Retry]"],
      [],
      ["POST /runs/r1/nodes/a/retry"],
      "#/runs/r1/nodes/a",
    ],
    [
      "a node gone quiet",
      ["Stop stale node Writer?‹Stop stale node Writer?›", "Marks it failed", "Writer", "[Cancel] [Stop]"],
      [],
      [`POST /runs/r1/commands {"kind":"kill_node","node_id":"a","iter":1}`],
      "#/runs/r1/nodes/a",
    ],
    [
      "the whole run",
      ["Retry all nodes?‹Retry all nodes?›", "Archives this run", "r1‹r1›", "[Cancel] [Retry all]"],
      [],
      [`POST /runs/r1/commands {"kind":"retry_all"}`],
      "#/runs/r2",
    ],
  ]);
});

it("offers another try on a lost machine, waits for what is missing, and says what the caller may not do", async () => {
  const seen: unknown[] = [];
  const lines = () => palette()!.filter((l) => /Approve|Retry|Relaunch|Pause|New run|starter/.test(l));
  const io = (missing: boolean) => ({ inputs: [], outputs: [{ port: "out", files: [], missing }] });
  const on = async (what: string, state: Parameters<typeof step>, before: World["before"]) => {
    await openShell("#/runs/r1/nodes/a", { ...WORLD, runs: { r1: run("r1", {}, state) }, before });
    await open();
    await settle(300);
    seen.push([what, ...lines()]);
  };
  await on("its Runner lost", ["interrupted", { failure_reason: "runner_lost: the Runner r1 was declared lost" }], (d) => d.on("GET /runs/r1/nodes/a/io", io(false)));
  await press("Escape", {}, field());
  await closeShell();
  await on("an output missing", ["awaiting_user"], (d) => d.on("GET /runs/r1/nodes/a/io", io(true)));
  daemon.on("GET /runs/r1/nodes/a/io", io(false));
  await settle(10_000);
  seen.push(["written since", ...lines()]);
  // Once there, the field asks for it no more: the panel of the node alone does, every two seconds, one read more or less.
  const reads = async () => (daemon.sent(/./), await settle(20_000), daemon.sent(/\/io\b/).length);
  const open_ = await reads();
  await press("Escape", {}, field());
  expect(Math.abs(open_ - (await reads()))).toBeLessThanOrEqual(1);
  await closeShell();
  await on("the outputs cannot be read", ["awaiting_user"], (d) => d.on("GET /runs/r1/nodes/a/io", refuse("down")));
  await press("Escape", {}, field());
  await closeShell();
  await on("a reader", ["awaiting_user"], (d) => {
    d.on("GET /runs/r1/nodes/a/io", io(true));
    d.on("POST /authorize", ({ body }: { body: { operations: unknown[] } }) => ({ decisions: body.operations.map(() => ({ decision: "deny", reason: "no", sentence: "Readers change nothing." })) }));
  });
  await press("Escape", {}, field());
  expect(seen).toEqual([
    [
      "its Runner lost",
      "[on <rotate-ccw> Relaunch‹Relaunch› <circle-slash: Interrupted> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <circle-slash: Interrupted> Writer‹Writer›]",
      "[<plus> New run‹New run›]",
      "[<layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
    ],
    [
      "an output missing",
      "[off on <circle-check> Approve‹Approve› <circle-question-mark: Awaiting you> Writer‹Writer› <lock>Missing outputs: out‹Missing outputs: out›]",
      "[<pause> Pause‹Pause› <circle-question-mark: Awaiting you> Writer‹Writer›]",
      "[<plus> New run‹New run›]",
      "[<layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
    ],
    [
      "written since",
      "[on <circle-check> Approve‹Approve› <circle-question-mark: Awaiting you> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <circle-question-mark: Awaiting you> Writer‹Writer›]",
      "[<plus> New run‹New run›]",
      "[<layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
    ],
    [
      "the outputs cannot be read",
      "[on <circle-check> Approve‹Approve› <circle-question-mark: Awaiting you> Writer‹Writer›]",
      "[<pause> Pause‹Pause› <circle-question-mark: Awaiting you> Writer‹Writer›]",
      "[<plus> New run‹New run›]",
      "[<layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
    ],
    [
      "a reader",
      "[off on <circle-check> Approve‹Approve› <circle-question-mark: Awaiting you> Writer‹Writer› <lock>Readers change nothing.‹Readers change nothing.›]",
      "[off <pause> Pause‹Pause› <circle-question-mark: Awaiting you> Writer‹Writer› <lock>Readers change nothing.‹Readers change nothing.›]",
      "[off <plus> New run‹New run› <lock>Readers change nothing.‹Readers change nothing.›]",
      "[off <layout-template> Set up starter pipelines…‹Set up starter pipelines…› <lock>Readers change nothing.‹Readers change nothing.›]",
    ],
  ]);
});

it("runs the commands of the app", async () => {
  const seen: unknown[] = [];
  const settings = settingsDaemon().settings();
  await openShell("#/pipelines/instance/ship", { ...WORLD, before: (d) => d.on("GET /settings", settings) });
  const root = document.documentElement.dataset;
  const over = () => [...document.querySelectorAll("[role=dialog], [data-testid=settings-surface], [data-testid=starter-setup], [data-testid=bug-report]")].map((el) => el.getAttribute("aria-label") ?? look(el)![0]).at(-1);
  for (const words of ["theme: classic", "dark mode", "compact nodes", "customize appearance", "starter", "new trigger", "new run", "report a bug", "theme: acogni"]) {
    await open();
    await type(field(), `>${words}`);
    const row = look(document.querySelector("[role=option][aria-selected=true]")!)![0];
    await press("Enter", {}, field());
    await settle(500);
    seen.push([row, `${root.theme} ${root.mode}`, over()]);
    for (let i = 0; i < 2; i++) await press("Escape");
    await settle(300);
  }
  await open();
  // What already holds is not offered.
  await type(field(), ">");
  seen.push(palette());
  await type(field(), ">zzz");
  seen.push([palette(), await press("ArrowDown", {}, field())]);
  // The report starts with what is selected.
  await press("Escape");
  const report = async (address: string) => {
    if (address.startsWith("#")) await follow(address);
    await open();
    await type(field(), ">report a bug");
    await press("Enter", {}, field());
    await settle(500);
    seen.push([address, [...at("bug-report").querySelectorAll("input, select, textarea, button")].map((el) => (el as HTMLInputElement).value || el.textContent).filter((v) => /r1|ship/.test(v!))]);
    await press("Escape");
    await settle(300);
  };
  await report("#/pipelines/instance/ship");
  await report("#/runs/r1");
  await report("#/runs/r2");
  await click("left-tab-triggers");
  await click(document.querySelector('main [title="nightly"]')!);
  await settle(300);
  await report("a trigger");
  // Nothing is asked of a node when none is selected.
  expect(daemon.sent(/undefined/)).toEqual([]);
  expect(seen).toEqual([
    ["[on <palette> Theme: Classic‹Theme: Classic›]", "classic dark", undefined],
    ["[on <sun-moon> Dark mode‹Dark mode› <check: Current>]", "classic light", undefined],
    ["[on <fold-vertical> Compact nodes‹Compact nodes›]", "classic light", undefined],
    ["[on <palette> Customize appearance‹Customize appearance›]", "classic light", "<icon>Settings"],
    ["[on <layout-template> Set up starter pipelines…‹Set up starter pipelines…›]", "classic light", "Set up starter pipelines"],
    ["[on <zap> New trigger‹New trigger›]", "classic light", "New Trigger"],
    ["[on <plus> New run‹New run›]", "classic light", "New Run"],
    ["[on <bug> Report a bug…‹Report a bug…›]", "classic light", "Report a bug"],
    ["[on <palette> Theme: Acogni‹Theme: Acogni›]", "acogni light", undefined],
    [
      "<search> {Search runs, pipelines, triggers, commands and extensions: >}",
      "<square-chevron-right> Commands‹Commands›",
      "[on <plus> New run‹New run›]",
      "[<layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
      "[<zap> New trigger‹New trigger›]",
      "[<icon> Stats‹Stats›]",
      "[<icon> Settings‹Settings›]",
      "[<palette> Customize appearance‹Customize appearance›]",
      "[<palette> Theme: Classic‹Theme: Classic›]",
      "[<sun-moon> Dark mode‹Dark mode›]",
      "<circle-question-mark> Support‹Support›",
      "[<bug> Report a bug…‹Report a bug…›]",
    ],
    [["<search> {Search runs, pipelines, triggers, commands and extensions: >zzz}", "<search-x>No match"], false],
    ["#/pipelines/instance/ship", ["ship"]],
    ["#/runs/r1", ["r1 · ship", "ship"]],
    ["#/runs/r2", ["r2 · ship", "ship"]],
    ["a trigger", ["ship"]],
  ]);
});

it("lists what the extensions add: their actions, those of a run, and what their search finds", async () => {
  const contributions = [
    { location: "palette", id: "note", label: "New note", type: "action", command: "demo.note" },
    { location: "palette", id: "purge", label: "Purge notes", type: "action", command: "demo.purge" },
    { location: "palette", id: "inbox", label: "Inbox of notes", type: "action", command: "demo.note", counter: "/ext/demo/inbox" },
    { location: "palette", id: "empty", label: "Empty box of notes", type: "action", command: "demo.note", counter: "/ext/demo/empty" },
    { location: "run/item/menu", id: "link", label: "Link to a note", type: "action", command: "demo.link" },
    { location: "pipeline/item/menu", id: "link2", label: "Link of a pipeline", type: "action", command: "demo.link" },
    { location: "palette", id: "search", label: "Notes", type: "search", search: "searchNotes" },
    { location: "topbar/end", id: "page", label: "A page", type: "page", component: "Page" },
  ];
  const commands = [{ id: "demo.note", title: "New note", export: "note" }, { id: "demo.purge", title: "Purge", export: "note", operation: { resource: "demo/note", verb: "delete" } }, { id: "demo.link", title: "Link", export: "link" }];
  const told: unknown[] = [];
  const result = (id: string, tone: string, shape?: string, label = tone) => ({ id, ref: `N-${id}`, title: `Note ${id}`, meta: "Ops", status: { tone, shape, label }, link: `#/ext/demo/topbar/end/${id}` });
  setBundleLoader(async () => ({
    Page: () => <p>the page</p>,
    note: () => void told.push("a note asked"),
    link: ({ location, entity }: { location: string; entity: { kind: string; id: string; attributes: object } }) => void told.push([location, entity.kind, entity.id, entity.attributes]),
    searchNotes: (words: string) => (words === "none" ? [] : [result("1", "skipped", "todo", "To do"), result("2", "running", "doing", "In progress"), result("3", "awaiting", "review", "In review"), result("4", "done", "done", "Done"), result("5", "running")]),
  }));
  await openShell("#/runs/r2", { ...WORLD, before: (d) => {
    d.on("GET /pipelines", [{ id: "ship", name: "ship", scope: "instance", path: "/pipelines/ship.yaml", node_count: 2, modified: null, variables: {}, prompt_required: true, validation: { kind: "all" }, version: { number: 1, title: "" }, attributes: { team: "core" } }]);
    d.on("GET /ext/demo/inbox", { count: 3, accent: true, detail: "3 unread" });
    d.on("GET /ext/demo/empty", { count: 0, accent: false, detail: "nothing" });
    d.state.denied["demo/note delete"] = "Readers purge nothing.";
    const early = { id: "early", name: "Early", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [{ id: "early.note", title: "Early", export: "note" }], locations: [], contributions: [{ location: "palette", id: "note", label: "Early note", type: "action", command: "early.note", rank: -5 }] } };
    d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands, locations: [], contributions } }, early, { ...early, id: "bare", name: "Bare", ui: { ...early.ui, commands: [], contributions: [] } }]);
  } });
  await open();
  await settle(600);
  const seen: unknown[] = [palette()!.filter((l) => /note|Demo|Early|Bare/i.test(l))];
  expect(tones()).toEqual(["refused: Purge notes", "accent: 3 3 unread"]);
  await click(screen.getByRole("option", { name: /Purge/ }));
  seen.push([told.splice(0), shown("command-palette")]);
  await click(screen.getByRole("option", { name: /Link to a note/ }));
  await settle(300);
  seen.push([told.splice(0), palette()]);
  await open();
  await type(field(), "note");
  await settle(600);
  seen.push(palette(), [...document.querySelectorAll("[data-testid=palette-result] svg[role=img]")].map((mark) => [mark.getAttribute("stroke"), mark.classList.contains("d-spin")].join(" ")));
  await click(screen.getAllByTestId("palette-result")[1]);
  await settle(300);
  seen.push([palette(), window.location.hash]);
  // On a pipeline, the actions of its row's menu.
  await click("topbar-home");
  await follow("#/pipelines/instance/ship");
  await settle(1000);
  // Its name is the one it is listed under, though a draft gives it another.
  act(() => useEditStore.getState().updatePipelineMeta({ name: "cargo" }));
  await open();
  await settle(600);
  const link = screen.getByRole("option", { name: /Link of a pipeline/ });
  seen.push(look(link)![0]);
  await click(link);
  await settle(300);
  seen.push(told.splice(0));
  await follow("#/ext/demo/topbar/end/2");
  // Over that page, Escape closes the field and leaves the page.
  await open();
  await press("Escape", {}, field());
  await settle(300);
  seen.push([palette(), window.location.hash, screen.queryByText("the page") !== null]);
  expect(seen).toEqual([
    [
      "[L Link to a note‹Link to a note› <circle-check: Completed> Yesterday‹Yesterday› D‹Demo›]",
      "E Early‹Early›",
      "[E Early note‹Early note›]",
      "D Demo‹Demo›",
      "[N New note‹New note›]",
      "[off P Purge notes‹Purge notes› <lock>Readers purge nothing.‹Readers purge nothing.›]",
      "[I Inbox of notes‹Inbox of notes› 3‹3 unread›]",
      "[E Empty box of notes‹Empty box of notes›]",
    ],
    [[], true],
    [[["run/item/menu", "run", "r2", {}]], null],
    [
      "<search> {Search runs, pipelines, triggers, commands and extensions: note}",
      "<mouse-pointer-click> Selection‹Selection›",
      "[on L Link to a note‹Link to a note› <circle-check: Completed> Yesterday‹Yesterday› D‹Demo›]",
      "E Early‹Early›",
      "[E Early note‹Early note›]",
      "D Demo‹Demo›",
      "[N New note‹New note›]",
      "[off P Purge notes‹Purge notes› <lock>Readers purge nothing.‹Readers purge nothing.›]",
      "[I Inbox of notes‹Inbox of notes› 3‹3 unread›]",
      "[E Empty box of notes‹Empty box of notes›]",
      "[<circle: To do> N-1 Note 1 Ops]‹N-1 · Note 1 · Ops · To do›",
      "[<circle-dot: In progress> N-2 Note 2 Ops]‹N-2 · Note 2 · Ops · In progress›",
      "[<circle-ellipsis: In review> N-3 Note 3 Ops]‹N-3 · Note 3 · Ops · In review›",
      "[<circle-check: Done> N-4 Note 4 Ops]‹N-4 · Note 4 · Ops · Done›",
      "[<loader-circle: running> N-5 Note 5 Ops]‹N-5 · Note 5 · Ops · running›",
      "<circle-question-mark> Support‹Support›",
      "[<circle-question-mark> Ask the support agent: note‹Ask the support agent: note›]",
    ],
    [
      "var(--color-st-skipped) false",
      "var(--color-st-running) false",
      "var(--color-st-await) false",
      "var(--color-st-done) false",
      "var(--color-st-running) true",
    ],
    [null, "#/ext/demo/topbar/end/2"],
    "[on L Link of a pipeline‹Link of a pipeline› <workflow> ship‹ship› D‹Demo›]",
    [["pipeline/item/menu", "pipeline", "ship", { team: "core" }]],
    [null, "#/ext/demo/topbar/end/2", true],
  ]);
});

it("waits for a slow search, tries a failed one again, and shows the rest when asked", async () => {
  const contributions = [{ location: "palette", id: "search", label: "Notes", type: "search", search: "searchNotes" }];
  let fails = true;
  let slow!: () => void;
  const found = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `${i}`, title: `Note ${i}`, link: `#/ext/demo/topbar/end/${i}` }));
  setBundleLoader(async () => ({ searchNotes: async (words: string) => {
    if (words === "note") return found(8);
    if (words === "late") return new Promise((resolve) => (slow = () => resolve(found(1))));
    if (fails) throw new Error("the notes are away");
    return found(2);
  } }));
  await openShell("", { ...WORLD, before: (d) => d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions } }]) });
  await open();
  await settle(300);
  const seen: unknown[] = [];
  const lines = () => palette()!.filter((l) => !/Search runs|upport/.test(l));
  await type(field(), "late");
  await settle(600);
  seen.push(lines());
  slow();
  await settle();
  seen.push(lines());
  await type(field(), "bad");
  await settle(600);
  seen.push(lines());
  fails = false;
  await press("Enter", {}, field());
  await settle(600);
  seen.push(lines());
  await type(field(), "note");
  await settle(600);
  seen.push(lines().slice(-3));
  await click(screen.getByRole("option", { name: /^Show all/ }));
  seen.push(lines().slice(-4));
  // From one group to the next, and back.
  for (const key of ["PageDown", "PageUp"]) {
    await press(key, {}, field());
    seen.push(look(document.querySelector("[role=option][aria-selected=true]")!)![0]);
  }
  // What was picked is offered first the next time, its extension still there.
  await click(screen.getAllByTestId("palette-result")[1]);
  await settle(300);
  await open();
  seen.push(palette()!.slice(1, 3));
  expect(seen).toEqual([
    [
      "<square-chevron-right> Commands‹Commands›",
      "[on <layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
      "D Demo‹Demo›",
      "[off <loader-circle> Searching]",
    ],
    [
      "<square-chevron-right> Commands‹Commands›",
      "[on <layout-template> Set up starter pipelines…‹Set up starter pipelines…›]",
      "D Demo‹Demo›",
      "[Note 0]‹Note 0›",
    ],
    ["D Demo‹Demo›", "[on <circle-alert> Search failed the notes are away‹the notes are away› <rotate-ccw>Retry]"],
    ["D Demo‹Demo›", "[on Note 0]‹Note 0›", "[Note 1]‹Note 1›"],
    ["[Note 3]‹Note 3›", "[Note 4]‹Note 4›", "[<chevron-down> Show all 8]"],
    ["[Note 4]‹Note 4›", "[on Note 5]‹Note 5›", "[Note 6]‹Note 6›", "[Note 7]‹Note 7›"],
    "[on <circle-question-mark> Ask the support agent: note‹Ask the support agent: note›]",
    "[on Note 0]‹Note 0›",
    ["<history> Recent‹Recent›", "[on Note 1 D‹Demo›]‹Note 1›"],
  ]);
});

it("asks the support agent that is open, and keeps the keys to itself", async () => {
  const live = { session: "pdo-support-operator", alive: true, agent: { choice: { mode: "profile", profile_id: "default" }, label: "Default", harness: "claude", model: null, effort: null, opened_at: "" }, last_choice: null };
  // Before the daemon has said whether one is open, it offers to open one.
  const late = held(live);
  await openShell("", { ...WORLD, before: (d) => (d.on("GET /sessions/support", () => late.answer()), d.on("POST /sessions/support/ask", live)) });
  await open();
  expect(palette()!.filter((l) => /agent/.test(l))).toEqual(["[<circle-question-mark> Open support agent…‹Open support agent…›]"]);
  await press("Escape", {}, field());
  late.release();
  await settle(500);
  await open();
  const seen: unknown[] = [palette()!.filter((l) => /agent/.test(l))];
  // Tab stays in the box, and the terminal under it does not take the shortcut that enlarges it.
  const enlarged = vi.fn();
  const off = foreground.register({ kind: "target", layer: "terminal", toggle: enlarged });
  const enlarge = (on: Element) => press("Enter", { ctrlKey: true, shiftKey: true }, on);
  seen.push(await press("Tab", {}, field()), document.activeElement === field());
  await enlarge(field());
  seen.push(enlarged.mock.calls.length);
  await press("Escape", {}, field());
  await enlarge(document.body);
  seen.push(enlarged.mock.calls.length);
  off();
  await open();
  await type(field(), "how many pipelines?");
  seen.push(palette());
  await press("Enter", {}, field());
  await settle(300);
  seen.push(daemon.sent());
  // Another one, with the same question.
  await press("Escape");
  await open();
  await type(field(), "how many pipelines?");
  await click(screen.getByRole("option", { name: /Ask another agent/ }));
  await settle(500);
  seen.push((at("support-agent-question") as HTMLTextAreaElement).value);
  // A press outside closes it too.
  await press("Escape");
  await open();
  fireEvent.mouseDown(at("command-palette-scrim"));
  await settle();
  seen.push(palette());
  expect(seen).toEqual([
    [
      "[<icon> Open support agent‹Open support agent› claude · default model · open]",
      "[<circle-question-mark> Open another support agent…‹Open another support agent…›]",
    ],
    false,
    true,
    0,
    1,
    [
      "<search> {Search runs, pipelines, triggers, commands and extensions: how many pipelines?}",
      "<circle-question-mark> Support‹Support›",
      "[on <icon> Ask the open agent: how many pipelines?‹Ask the open agent: how many pipelines?› claude · default model · open]",
      "[<circle-question-mark> Ask another agent: how many pipelines?‹Ask another agent: how many pipelines?›]",
    ],
    [`POST /sessions/support/ask {"question":"how many pipelines?"}`],
    "how many pipelines?",
    null,
  ]);
});
