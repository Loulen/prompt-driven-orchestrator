import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import type { DraftNotice } from "../shared/generated/DraftNotice";
import type { RunState } from "../shared/generated/RunState";
import { clickBackdrop } from "../test/clickBackdrop";
import { cards, daemon, openEditor, picked, startEditor, stopEditor, store, tab, toasts } from "../test/editor";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../test/modalFrame";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step as ran } from "../test/runs";
import { at, click, control, look, press, settle, shown, tap, why } from "../test/steps";
import { refuse } from "../test/workspaceDaemon";
import LaunchDraftModal from "./components/LaunchDraftModal";

/** What stands above the canvas and in front of it: a budget spent, a draft written from elsewhere, an edit that ends, a launch over a draft. */

forgetModalFrames();
const seen: unknown[] = [];
beforeEach(() => (startEditor(), void (seen.length = 0)));
afterEach(stopEditor);

const looped = () => flow([node("a"), node("b")], ["a.out>b.in"], { loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3, max_cost_usd: 5 }] } as object);
const parked = (over: Partial<RunState> = {}) => runOf({ a: ran("completed", { iter: 2 }), b: ran("completed", { iter: 2 }) }, {
  status: "awaiting_user", awaiting_reason: "the budget", awaiting_reason_code: "region_budget_exhausted", awaiting_region_id: "review",
  loop_costs: { review: { usd: 5.12, estimated: true, partial: false, executions: 4, readable_executions: 4, members: [], cap_usd: 5 } }, ...over,
} as never);

it("says which loop spent its budget, and leads to its cap or ends it", async () => {
  const page = await openEditor({ other: flow([node("z")]) }, { runs: { r1: { pipeline: looped(), prompts: {}, run: {} } }, run: parked() });
  const banner = () => look("run-budget-reached", { roles: true });
  seen.push(banner(), shown("run-awaiting-reason"));
  await click("run-budget-end-region");
  daemon.on("POST /runs/r1/commands", refuse("the loop is over"));
  await click("run-budget-end-region");
  await settle(50);
  seen.push([daemon.sent(), toasts()]);
  // Opened by hand, the settings of the pipeline stay in front of what is picked: the name of the loop closes them.
  await click("toolbar-info");
  await click("run-budget-region");
  seen.push([picked(), shown("run-budget-reached"), shown("region-inspector")]);
  await act(async () => store().setSelection({ kind: "none", id: null }));
  await click("toolbar-info");
  await click("run-budget-raise-cap");
  await settle(300);
  seen.push([picked(), tab().runEditing, document.activeElement === at("region-max-cost")]);
  await act(async () => store().setSelection({ kind: "none", id: null }));
  await page.run(parked({ loop_costs: undefined, awaiting_region_id: "gone" }));
  seen.push(banner());
  await page.run(parked({ awaiting_region_id: undefined }));
  seen.push([shown("run-budget-reached"), look("run-awaiting-reason")]);
  // The same loop named by another stop, then the budget of a Run that goes on.
  await page.run(parked({ awaiting_reason_code: "region_exhausted" }));
  seen.push(["laps spent", shown("run-budget-reached")]);
  await page.run(parked({ status: "running" }));
  seen.push(["going on", shown("run-budget-reached")]);
  expect(seen).toEqual([
    [
      "status! <wallet> Budget reached · awaiting you Loop review [raise cap] [end region]‹Loop review›",
      "Loop [review] reached its cost cap: ~$5.12 spent of $5 after lap 2/3. Its exit was not followed. Raise the cap and resume, or end the region.",
    ],
    false,
    [
      [`POST /runs/r1/commands {"kind":"end_region","region_id":"review"}`, `POST /runs/r1/commands {"kind":"end_region","region_id":"review"}`],
      ["<circle-alert> Ending loop failed: the loop is over‹Ending loop failed: the loop is over› [<x> Dismiss]‹Dismiss›"],
    ],
    ["region review", false, true],
    ["region review max_cost_usd", true, true],
    [
      "status! <wallet> Budget reached · awaiting you Loop gone [raise cap] [end region]‹Loop gone›",
      "Loop [gone] reached its cost cap. Its exit was not followed. Raise the cap and resume, or end the region.",
    ],
    [false, ["<circle-question-mark> Interrupted · awaiting you the budget‹the budget›"]],
    ["laps spent", false],
    ["going on", false],
  ]);
});

it("counts the laps a variable allows, by its default then as the Run was launched (CORE-624)", async () => {
  const pipeline = { ...looped(), variables: { laps: { type: "int", default: 5 } }, loops: [{ ...looped().loops![0], max_iter: "$laps" }] } as ReturnType<typeof looped>;
  const page = await openEditor({}, { runs: { r1: { pipeline, prompts: {}, run: {} } }, run: parked() });
  const spent = () => /after lap \S+/.exec(look("run-budget-reached")!.join(" "))?.[0];
  seen.push(spent());
  await page.run(parked({ variables: { laps: 3 } }));
  seen.push(spent());
  expect(seen).toEqual(["after lap 2/5.", "after lap 2/3."]);
});

it("greys the end of the loop for who may not end it", async () => {
  await openEditor({}, { runs: { r1: { pipeline: looped(), prompts: {}, run: {} } }, run: parked(), before: (d) => (d.state.denied["run end_region r1"] = "You may not end a loop.") });
  await settle(50);
  expect(await why("run-budget-end-region")).toEqual("You may not end a loop.");
});

it("says what was written in the draft from outside the page, and by whom", async () => {
  await openEditor({ p: flow([node("a"), node("b")]) });
  const alice = { kind: "identified", namespace: "t", id: "alice" } as const;
  const tell = async (notice: DraftNotice) => {
    await act(async () => daemon.draft("p").tell({ type: "notice", notice } as never));
    await settle(50);
  };
  const lines = () => look(screen.queryByTestId("draft-notices") ?? "none", { roles: true });
  seen.push(lines());
  await tell({ kind: "external_edit", file: "p.yaml", version: { number: 1, title: "external edit" }, fields: ["prompt of a", "edge a → b"] } as never);
  await tell({ kind: "command_line", actor: alice, display: { name: "Alice Martin", avatar_url: null }, fields: ["name of a"] } as never);
  seen.push(lines());
  const me = { connection: tab().draft!.connection!, actor: alice, display: null, can_write: true, assistant: false, selection: null, typing: null };
  const agent = { ...me, connection: "9", display: { name: "Alice Martin", avatar_url: null }, assistant: true, selection: { kind: "node", id: "a" } };
  await act(async () => daemon.draft("p").tell({ type: "participants", participants: [me, agent] } as never));
  await settle(50);
  seen.push(["Alice at home", lines(), look("draft-presence", { roles: true }), cards(/^a$/)]);
  // More from the same hand stays on its line, which one press takes away.
  await tell({ kind: "command_line", actor: alice, display: { name: "Alice Martin", avatar_url: null }, fields: ["name of b"] } as never);
  seen.push(lines()!.slice(1));
  await click(control("button", "Dismiss", screen.getAllByTestId("draft-notice")[1]));
  seen.push(lines());
  await click("draft-notice-see-version");
  await settle(200);
  seen.push(tab().id);
  expect(seen).toEqual([
    null,
    [
      "status! <file-diff> p.yaml changed outside · kept as v1 · external edit · merged: prompt of a and edge a → b‹p.yaml changed outside · kept as v1 · external edit · merged: prompt of a and edge a → b› [See v1] [<x> Dismiss]",
      "status! <square-terminal> Alice Martin wrote from the command line · name of a‹Alice Martin wrote from the command line · name of a› [<x> Dismiss]",
    ],
    [
      "Alice at home",
      [
        "status! <file-diff> p.yaml changed outside · kept as v1 · external edit · merged: prompt of a and edge a → b‹p.yaml changed outside · kept as v1 · external edit · merged: prompt of a and edge a → b› [See v1] [<x> Dismiss]",
        "status! <square-terminal> You wrote from the command line · name of a‹You wrote from the command line · name of a› [<x> Dismiss]",
      ],
      ["(Alice Martin's agent) <bot>‹Alice Martin's agent›"],
      [
        "a @0,0 208x65 | <bot>Agent‹Alice Martin's agent› / <bot: Agent> A‹A› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
      ],
    ],
    ["status! <square-terminal> You wrote from the command line · name of a and name of b‹You wrote from the command line · name of a and name of b› [<x> Dismiss]"],
    [
      "status! <file-diff> p.yaml changed outside · kept as v1 · external edit · merged: prompt of a and edge a → b‹p.yaml changed outside · kept as v1 · external edit · merged: prompt of a and edge a → b› [See v1] [<x> Dismiss]",
    ],
    "__version__p@1",
  ]);
});

it("keeps an edited Run in hand until the reader says what becomes of the edit", async () => {
  const run = runOf({ a: ran("running") });
  await openEditor({}, { runs: { r1: { pipeline: looped(), prompts: {}, run: {} } }, run });
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  await act(async () => store().updateNode("a", { name: "Again" }));
  const modal = () => shown("finish-editing-modal");
  await click("toolbar-finish-editing");
  expectModalFrame(at("finish-editing-modal"), "m");
  // A press that starts in the window and ends beside it closes nothing.
  fireEvent.pointerDown(at("finish-editing-modal"));
  fireEvent.pointerUp(at("finish-editing-backdrop"));
  await click("finish-editing-backdrop");
  seen.push(modal());
  await tap("finish-editing-backdrop");
  seen.push(modal());
  await click("toolbar-finish-editing");
  await click(control("button", "Close", "finish-editing-modal"));
  seen.push(modal());
  await click("toolbar-finish-editing");
  await click("finish-editing-cancel");
  seen.push([modal(), tab().runEditing, tab().dirty]);
  await click("toolbar-finish-editing");
  await press("Escape");
  seen.push([modal(), tab().runEditing, tab().dirty]);
  await click("toolbar-finish-editing");
  expectRememberedAs(at("finish-editing-modal"), "finish-editing-confirm");
  expect(seen).toEqual([true, false, false, [false, true, true], [false, true, true]]);
});

it("asks, before a launch over a draft, whether to save it first", async () => {
  const chosen: string[] = [];
  const show = (changes: number) => render(<LaunchDraftModal draft={{ tabId: "t", pipelineName: "simple", changes, next: 3, last: { number: 2, title: "Add a loop" } }} onChoose={(choice) => void chosen.push(choice)} onCancel={() => void chosen.push("cancelled")} />);
  const view = show(2);
  seen.push(look("launch-draft-modal"));
  expectModalFrame(screen.getByRole("dialog", { name: "Run simple" }), "m");
  await click("launch-draft-confirm");
  await click(control("radio", /Run last version/));
  seen.push(look("launch-draft-modal")!.slice(-6));
  await click("launch-draft-confirm");
  // Escape closes the zoom's menu first, the window then.
  await click("modal-zoom");
  await press("Escape", {}, document.querySelector(".d-pop")!);
  seen.push([...chosen], document.querySelector(".d-pop"));
  await press("Escape", {}, document.body);
  await click("launch-draft-cancel");
  clickBackdrop(at("launch-draft-backdrop"));
  seen.push(chosen);
  expectRememberedAs(at("launch-draft-modal"), "launch-draft");
  view.unmount();
  show(1);
  seen.push(look("launch-draft-modal")!.filter((l) => l.startsWith("The draft has")));
  expect(seen).toEqual([
    [
      "Run simple‹Run simple›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "The draft has 2 changes that are not in a version yet. A Run always launches a saved version.",
      "{on : on} Save as v3 and run Everyone's changes in the draft become v3, then the Run starts on v3.",
      "{: on} Run last version (v2 · Add a loop) The draft stays as it is.",
      "[Cancel] [<play>Save as v3 and run]",
    ],
    [
      "Run simple‹Run simple›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "The draft has 2 changes that are not in a version yet. A Run always launches a saved version.",
      "{: on} Save as v3 and run Everyone's changes in the draft become v3, then the Run starts on v3.",
      "{on : on} Run last version (v2 · Add a loop) The draft stays as it is.",
      "[Cancel] [<play>Run last version]",
    ],
    ["save", "last"],
    null,
    ["save", "last", "cancelled", "cancelled", "cancelled"],
    ["The draft has 1 change that is not in a version yet. A Run always launches a saved version."],
  ]);
});
