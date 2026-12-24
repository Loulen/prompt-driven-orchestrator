import { screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { RunState } from "../shared/generated/RunState";
import { daemon, effect, openEditor, pane, picked, select, startEditor, stopEditor, tab, toasts } from "../test/editor";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step } from "../test/runs";
import { at, click, control, look, settle, type, why, write } from "../test/steps";
import { refuse } from "../test/workspaceDaemon";

/** The panel of a loop: its bound, its cost cap, its members, and what it spent on a Run. */

beforeEach(startEditor);
afterEach(stopEditor);

const harness = (name: string, can_cost: boolean) => ({ name, source: "builtin", installed: true, models: [], efforts: [], has_effort: true, version: "1.0", can_cost });
const loop = (over: Partial<LoopRegion> = {}): LoopRegion => ({ id: "review", kind: "bounded", members: ["impl", "rev"], max_iter: 3, ...over }) as LoopRegion;
const doc = (loops: LoopRegion[], over: object = {}) =>
  flow([node("impl", { name: "Implementer" }), node("rev", { name: "Reviewer" }), node("free", { pin_harness: "opencode" })], ["impl.out>rev.in"], { loops, variables: { budget: { type: "float", default: 2 } }, ...over } as object);
type Options = Parameters<typeof openEditor>[1];
const open = (p: ReturnType<typeof doc>, options: Options = {}) =>
  openEditor({ p }, {
    ...options,
    before: (d) => {
      d.on("GET /settings", { harness_descriptors: { path: null, names: ["claude", "opencode"], harnesses: [harness("claude", true), harness("opencode", false)], rejected: [], reason: null } });
      options.before?.(d);
    },
  });
const cap = () => at("region-max-cost");
/** What the panel draws in amber. */
const amber = () => [...at("pane").querySelectorAll("[data-warn]")].map((el) => el.textContent || "bar");

it("bounds the laps and the cost of a loop, and keeps a refused cap out of the pipeline", async () => {
  await open(doc([loop(), loop({ id: "other", members: ["impl"], max_iter: "$laps", max_cost_usd: 3 })]));
  await select("review");
  // Opened to be read: the keyboard goes to no field.
  expect(document.activeElement).not.toBe(cap());
  const seen: unknown[] = [pane()];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  expect([at("region-max-iter").getAttribute("type"), at("region-max-iter").getAttribute("min")]).toEqual(["number", "1"]);
  await step("eight laps", type("region-max-iter", "8"));
  await step("no bound", type("region-max-iter", ""));
  await step("five dollars", type(cap(), "5"));
  await step("nothing is free", type(cap(), "0"));
  await step("a word", type(cap(), "five"));
  await step("half a dollar", type(cap(), " 0.5 "));
  await step("left", write(cap(), "0.5"));
  await step("a variable nobody declared", type(cap(), "$nope"));
  await step("a variable", type(cap(), "$budget"));
  await step("no cap", click(control("button", "Remove the cost cap")));
  await type(cap(), "0");
  await select("other");
  seen.push(pane());
  await step("a bound that is a variable", type("region-max-iter", "$rounds"));
  await step("a member", click(control("button", /Implementer/, "region-members")));
  expect([seen, picked()]).toEqual([
    [
      [
        "<repeat> review‹review› loop",
        "review · max 3",
        "[open <chevron-down> Bound]",
        "max_iter‹Applies live to a running region, never below the lap it is on›",
        "{: 3}",
        "max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
        "$ {no cap: (no cap)}",
        "[open <chevron-down> Members 2]",
        "[Implementer impl]‹impl› [Reviewer rev]‹rev›",
      ],
      [
        "eight laps",
        `- loop review bounded impl,rev {"max_iter":3}`,
        `+ loop review bounded impl,rev {"max_iter":8}`,
        "in the pane",
        "- review · max 3",
        "- {: 3}",
        "+ review · max 8",
        "+ {: 8}",
      ],
      [
        "no bound",
        `- loop review bounded impl,rev {"max_iter":8}`,
        "+ loop review bounded impl,rev",
        "in the pane",
        "- review · max 8",
        "- {: 8}",
        "+ review · max —",
        "+ {: ()}",
      ],
      [
        "five dollars",
        "- loop review bounded impl,rev",
        `+ loop review bounded impl,rev {"max_cost_usd":5}`,
        "in the pane",
        "- review · max —",
        "- $ {no cap: (no cap)}",
        "+ review · max — · ≤ $5",
        "+ $ {no cap: 5} [<x> Remove the cost cap]",
      ],
      [
        "nothing is free",
        "in the pane",
        "- $ {no cap: 5} [<x> Remove the cost cap]",
        "+ $ {no cap: 0} [<x> Remove the cost cap] alert! <circle-x>Must be above 0",
      ],
      [
        "a word",
        "in the pane",
        "- $ {no cap: 0} [<x> Remove the cost cap] alert! <circle-x>Must be above 0",
        "+ $ {no cap: five} [<x> Remove the cost cap] alert! <circle-x>A number or a $var",
      ],
      [
        "half a dollar",
        `- loop review bounded impl,rev {"max_cost_usd":5}`,
        `+ loop review bounded impl,rev {"max_cost_usd":0.5}`,
        "in the pane",
        "- review · max — · ≤ $5",
        "- $ {no cap: five} [<x> Remove the cost cap] alert! <circle-x>A number or a $var",
        "+ review · max — · ≤ $0.50",
        "+ $ {no cap: 0.5 } [<x> Remove the cost cap]",
      ],
      ["left", "in the pane", "- $ {no cap: 0.5 } [<x> Remove the cost cap]", "+ $ {no cap: 0.5} [<x> Remove the cost cap]"],
      [
        "a variable nobody declared",
        "in the pane",
        "- $ {no cap: 0.5} [<x> Remove the cost cap]",
        "+ $ {no cap: $nope} [<x> Remove the cost cap] alert! <circle-x>No such variable",
      ],
      [
        "a variable",
        `- loop review bounded impl,rev {"max_cost_usd":0.5}`,
        `+ loop review bounded impl,rev {"max_cost_usd":"$budget"}`,
        "in the pane",
        "- review · max — · ≤ $0.50",
        "- $ {no cap: $nope} [<x> Remove the cost cap] alert! <circle-x>No such variable",
        "+ review · max — · ≤ $2",
        "+ $ {no cap: $budget} [<x> Remove the cost cap]",
      ],
      [
        "no cap",
        `- loop review bounded impl,rev {"max_cost_usd":"$budget"}`,
        "+ loop review bounded impl,rev",
        "in the pane",
        "- review · max — · ≤ $2",
        "- $ {no cap: $budget} [<x> Remove the cost cap]",
        "+ review · max —",
        "+ $ {no cap: (no cap)}",
      ],
      [
        "<repeat> other‹other› loop",
        "other · max $laps · ≤ $3",
        "[open <chevron-down> Bound]",
        "max_iter‹Applies live to a running region, never below the lap it is on›",
        "{: $laps}",
        "max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
        "$ {no cap: 3} [<x> Remove the cost cap]",
        "[open <chevron-down> Members 1]",
        "[Implementer impl]‹impl›",
      ],
      [
        "a bound that is a variable",
        `- loop other bounded impl {"max_cost_usd":3,"max_iter":"$laps"}`,
        `+ loop other bounded impl {"max_cost_usd":3,"max_iter":"$rounds"}`,
        "in the pane",
        "- other · max $laps · ≤ $3",
        "- {: $laps}",
        "+ other · max $rounds · ≤ $3",
        "+ {: $rounds}",
      ],
      [
        "a member",
        "in the pane",
        "- <repeat> other‹other› loop",
        "- other · max $rounds · ≤ $3",
        "- [open <chevron-down> Bound]",
        "- max_iter‹Applies live to a running region, never below the lap it is on›",
        "- {: $rounds}",
        "- max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
        "- $ {no cap: 3} [<x> Remove the cost cap]",
        "- [open <chevron-down> Members 1]",
        "- [Implementer impl]‹impl›",
        "+ <bot: Agent> Implementer‹Implementer› impl [<star> Save to library]‹Save to library›",
        "+ [open <chevron-down> Node]",
        "+ Id‹Id›",
        "+ impl‹impl› [<copy> Copy id]",
        "+ Name‹Name›",
        "+ {Name: Implementer}‹Implementer›",
        "+ Type‹Type›",
        "+ <bot> Agent‹agent›",
        "+ Worktree‹Where this node works: the Run's worktree (Shared) or a worktree of its own (Isolated)›",
        "+ (Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
        "+ Path‹The node's working directory›",
        "+ .pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
        "+ On demand‹Never launched by the runtime: it waits for your ▶ in the Run›",
        "+ [ On demand]‹On demand›",
        "+ Interactive‹A human talks to this node · adds the pdo-interactive skill›",
        "+ [ Interactive]‹Interactive›",
        "+ Orchestrator‹Any node can create child runs (pdo run create). This toggle adds the pdo-orchestrate skill and shows the Orchestration tab from the start. Frozen once the node starts.›",
        "+ [ Orchestrator]‹Orchestrator›",
        "+ [open <chevron-down> Agent]",
        "+ Model‹Inherit, a profile, or a combination of its own›",
        "+ (Agent) [on Inherit] [off Profile] [Custom]",
        "+ claude · — · —‹Resolved agent · claude · — · —›",
        "+ Skills‹Skills›",
        "+ [<sparkles> Skills No skill <chevron-down>]",
        "+ [Default (claude floor) <chevron-down>]",
        "+ claude {type a model id…: (type a model id…)}",
        "+ (Effort) [on Default]",
        "+ [open <chevron-down> Prompt]",
        "+ {Prompt: (Role prompt · {{inputs.<port>}})}‹/ inserts a skill; one this node does not receive joins its skills›",
        "+ [open <chevron-down> Outputs 1] [<plus> Add output]",
        "+ [open <chevron-down> Toggle output body]",
        "+ {Port name: out}‹out› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
        "+ [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
        "+ [<plus>field]‹Add a frontmatter field›",
        "+ [open <chevron-down> Live artifacts 0] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [ Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
        "+ status! <radio> None declared",
        "+ ‹Announced to the agent, never checked; shown in the Run while the node works›",
        "+ [open <chevron-down> Inputs 0]",
        "+ status! <inbox> Not wired",
        "+ ‹Wire an output into this node to create one›",
      ],
    ],
    "node impl",
  ]);
});

it("runs once per item of a collection, and takes no cap", async () => {
  await open(doc([loop({ kind: "collection", over: "files", max_iter: undefined }), loop({ id: "bare", kind: "collection", members: ["gone"], max_iter: undefined })]));
  await select("review");
  const seen = [pane()];
  await select("bare");
  seen.push(pane());
  expect(seen).toEqual([
    [
      "<layers> review‹review› collection",
      "review · over files",
      "[open <chevron-down> Bound]",
      "over‹One lap per item›",
      "files‹files›",
      "<info> Collection region: cost caps apply to bounded loops only.",
      "[open <chevron-down> Members 2]",
      "[Implementer impl]‹impl› [Reviewer rev]‹rev›",
    ],
    [
      "<layers> bare‹bare› collection",
      "bare · over —",
      "[open <chevron-down> Bound]",
      "over‹One lap per item›",
      "—",
      "<info> Collection region: cost caps apply to bounded loops only.",
      "[open <chevron-down> Members 1]",
      "[gone gone]‹gone›",
    ],
  ]);
});

it("warns that a member whose cost nobody can read may go over the cap", async () => {
  await open(doc([loop({ members: ["impl", "free"], max_cost_usd: 5 })], { nodes: [node("impl"), node("free", { pin_harness: "opencode" }), node("rev", { pin_harness: "opencode" })] }));
  await select("review");
  const seen: unknown[] = [pane()];
  await click(control("button", "Remove the cost cap"));
  seen.push(effect());
  expect(seen).toEqual([
    [
      "<repeat> review‹review› loop",
      "review · max 3 · ≤ $5",
      "[open <chevron-down> Bound]",
      "max_iter‹Applies live to a running region, never below the lap it is on›",
      "{: 3}",
      "max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
      "$ {no cap: 5} [<x> Remove the cost cap]",
      "<triangle-alert> Cap may be overshot. FREE runs on a harness with no cost source: its spend does not count toward the cap.",
      "[open <chevron-down> Members 2]",
      "[IMPL impl]‹impl› [FREE no cost source]‹free›",
    ],
    [
      `- loop review bounded impl,free {"max_cost_usd":5,"max_iter":3}`,
      `+ loop review bounded impl,free {"max_iter":3}`,
      "in the pane",
      "- review · max 3 · ≤ $5",
      "- $ {no cap: 5} [<x> Remove the cost cap]",
      "- <triangle-alert> Cap may be overshot. FREE runs on a harness with no cost source: its spend does not count toward the cap.",
      "+ review · max 3",
      "+ $ {no cap: (no cap)}",
    ],
  ]);
});

const cost = (usd: number | null, over: object = {}) => ({ usd, estimated: true, partial: false, executions: 8, readable_executions: 8, members: [], ...over });
const lap = (iter: number, over = {}) => step("completed", { iter, ...over });
const parked = { status: "awaiting_user", awaiting_reason_code: "region_budget_exhausted", awaiting_region_id: "review" } as Partial<RunState>;
const run = (spent: object | null, over: Partial<RunState> = {}) => runOf({ impl: lap(4), rev: lap(4) }, { ...(spent ? { loop_costs: { review: spent } as never } : {}), ...over });
/** A Run of the pipeline, its loop selected. */
async function onRun(p: ReturnType<typeof doc>, state: RunState, over: Options = {}) {
  const page = await open(p, { ...over, runs: { r1: { pipeline: p, prompts: {}, run: state } }, run: state });
  await select("review");
  return page;
}
async function edit() {
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
}

it("says what a loop spent on a Run, against its cap, and is only read while the Run is followed", async () => {
  const members = [{ node_id: "impl", usd: 3.1, estimated: true, partial: false, executions: 4 }, { node_id: "rev", usd: 1.1, estimated: false, partial: true, executions: 4 }];
  const p = doc([loop({ max_iter: 5, max_cost_usd: 5 })]);
  const page = await onRun(p, run(cost(3.9, { cap_usd: 5 })));
  const seen: unknown[] = [["under four fifths", pane(), amber()]];
  await page.run(run(cost(4.2, { cap_usd: 5, members })));
  seen.push(["over", effect(), amber(), [at("region-max-iter"), cap()].map((field) => field.closest("fieldset")!.disabled)]);
  await page.run(run(null, { region_max_cost_overrides: { review: 4 } }));
  seen.push(["the cap the Run applies now", effect(), amber()]);
  await page.run(run(cost(null), { region_max_cost_overrides: { review: null } as never, nodes: {} }));
  seen.push(["no cap any more, no lap yet", effect()]);
  await page.run(run(cost(3.9, { cap_usd: 5 }), { region_max_iter_overrides: { review: 7 } }));
  seen.push(["more laps allowed on the Run", effect()]);
  expect(seen).toEqual([
    [
      "under four fifths",
      [
        "<repeat> review‹review› loop · lap 4/5",
        "review · max 5 · ≤ $5",
        "[open <chevron-down> Loop cost]",
        "~$3.90 / $5 78 % of cap · laps 1–4",
        "[open <chevron-down> Bound]",
        "max_iter‹Applies live to a running region, never below the lap it is on›",
        "{: 5}",
        "max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
        "$ {no cap: 5} [<x> Remove the cost cap]",
        "<info> Following this run. To change the bounds, use Edit › Edit for this run.",
        "[open <chevron-down> Members 2]",
        "[Implementer impl]‹impl› [Reviewer rev]‹rev›",
      ],
      [],
    ],
    [
      "over",
      [
        "in the pane",
        "- ~$3.90 / $5 78 % of cap · laps 1–4",
        "- [Implementer impl]‹impl› [Reviewer rev]‹rev›",
        "+ ~$4.20 / $5 84 % of cap · laps 1–4",
        "+ [Implementer ~$3.10]‹impl› [Reviewer $1.10†]‹rev›",
      ],
      ["~$4.20 / $5", "bar"],
      [true, true],
    ],
    [
      "the cap the Run applies now",
      [
        "in the pane",
        "- review · max 5 · ≤ $5",
        "- ~$4.20 / $5 84 % of cap · laps 1–4",
        "- [Implementer ~$3.10]‹impl› [Reviewer $1.10†]‹rev›",
        "+ review · max 5 · ≤ $4",
        "+ — / $4 laps 1–4",
        "+ [Implementer impl]‹impl› [Reviewer rev]‹rev›",
      ],
      [],
    ],
    [
      "no cap any more, no lap yet",
      [
        "in the pane",
        "- <repeat> review‹review› loop · lap 4/5",
        "- review · max 5 · ≤ $4",
        "- — / $4 laps 1–4",
        "+ <repeat> review‹review› loop",
        "+ review · max 5",
        "+ — lap 1",
      ],
    ],
    [
      "more laps allowed on the Run",
      [
        "in the pane",
        "- <repeat> review‹review› loop",
        "- review · max 5",
        "- — lap 1",
        "+ <repeat> review‹review› loop · lap 4/7",
        "+ review · max 7 (declared 5) · ≤ $5",
        "+ ~$3.90 / $5 78 % of cap · laps 1–4",
      ],
    ],
  ]);
});

it("raises the cap of a Run that spent its budget, or ends the loop", async () => {
  const p = doc([loop({ max_iter: 5, max_cost_usd: 5 })]);
  const page = await onRun(p, run(cost(5.12, { cap_usd: 5 }), parked));
  const seen: unknown[] = [["followed", pane()]];
  await click("loop-region-raise-cap");
  await settle(300);
  seen.push(["raise cap", effect(), document.activeElement === cap(), at("region-inspector").dataset.runEdit]);
  await click("region-end-region");
  daemon.on("POST /runs/r1/commands", refuse("the loop is over"));
  await click("region-end-region");
  seen.push([daemon.sent(), toasts()]);
  await type(cap(), "8");
  seen.push(["raised", effect()]);
  await type(cap(), "4");
  seen.push(["under what is spent", effect()]);
  await page.run(run(cost(5.12, { cap_usd: 5 }), { status: "running" }));
  await type(cap(), "5");
  seen.push(["as it was, the Run going on", effect()]);
  expect(seen).toEqual([
    [
      "followed",
      [
        "<repeat> review‹review› loop · lap 4/5",
        "review · max 5 · ≤ $5",
        "[open <chevron-down> Loop cost]",
        "~$5.12 / $5 102 % of cap · laps 1–4",
        "[open <chevron-down> Bound]",
        "max_iter‹Applies live to a running region, never below the lap it is on›",
        "{: 5}",
        "max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
        "$ {no cap: 5} [<x> Remove the cost cap]",
        "<info> Following this run. To change the bounds, use Edit › Edit for this run.",
        "[open <chevron-down> Members 2]",
        "[Implementer impl]‹impl› [Reviewer rev]‹rev›",
      ],
    ],
    [
      "raise cap",
      [
        "in the pane",
        "- <repeat> review‹review› loop · lap 4/5",
        "- <info> Following this run. To change the bounds, use Edit › Edit for this run.",
        "+ <repeat> review‹review› loop · lap 4/5 <pencil>Editing for this run",
        "+ <wallet> Budget reached · Run awaiting you. Raise max_cost_usd and save to run the next lap, or end the region.",
        "+ <info> Applies live. Saving resumes the Run at the next lap.",
        "+ [end region]",
      ],
      true,
      "true",
    ],
    [
      [`POST /runs/r1/commands {"kind":"end_region","region_id":"review"}`, `POST /runs/r1/commands {"kind":"end_region","region_id":"review"}`],
      ["<circle-alert> Ending loop failed: the loop is over‹Ending loop failed: the loop is over› [<x> Dismiss]‹Dismiss›"],
    ],
    [
      "raised",
      [
        `- loop review bounded impl,rev {"max_cost_usd":5,"max_iter":5}`,
        `+ loop review bounded impl,rev {"max_cost_usd":8,"max_iter":5}`,
        "in the pane",
        "- review · max 5 · ≤ $5",
        "- <wallet> Budget reached · Run awaiting you. Raise max_cost_usd and save to run the next lap, or end the region.",
        "- ~$5.12 / $5 102 % of cap · laps 1–4",
        "- $ {no cap: 5} [<x> Remove the cost cap]",
        "- [end region]",
        "+ review · max 5 · ≤ $8",
        "+ ~$5.12 / $8 64 % of cap · laps 1–4",
        "+ $ {no cap: 8} [<x> Remove the cost cap]",
      ],
    ],
    [
      "under what is spent",
      [
        `- loop review bounded impl,rev {"max_cost_usd":8,"max_iter":5}`,
        `+ loop review bounded impl,rev {"max_cost_usd":4,"max_iter":5}`,
        "in the pane",
        "- review · max 5 · ≤ $8",
        "- ~$5.12 / $8 64 % of cap · laps 1–4",
        "- $ {no cap: 8} [<x> Remove the cost cap]",
        "- <info> Applies live. Saving resumes the Run at the next lap.",
        "+ review · max 5 · ≤ $4",
        "+ ~$5.12 / $4 128 % of cap · laps 1–4",
        "+ $ {no cap: 4} [<x> Remove the cost cap]",
        "+ <triangle-alert> Below the ~$5.12 already spent: the loop will stop at the next re-entry.",
      ],
    ],
    [
      "as it was, the Run going on",
      [
        `- loop review bounded impl,rev {"max_cost_usd":4,"max_iter":5}`,
        `+ loop review bounded impl,rev {"max_cost_usd":5,"max_iter":5}`,
        "in the pane",
        "- review · max 5 · ≤ $4",
        "- ~$5.12 / $4 128 % of cap · laps 1–4",
        "- $ {no cap: 4} [<x> Remove the cost cap]",
        "- <triangle-alert> Below the ~$5.12 already spent: the loop will stop at the next re-entry.",
        "+ review · max 5 · ≤ $5",
        "+ ~$5.12 / $5 102 % of cap · laps 1–4",
        "+ $ {no cap: 5} [<x> Remove the cost cap]",
        "+ <info> Applies live. A cap under the spend stops the loop at its next re-entry; the lap in progress always finishes.",
      ],
    ],
  ]);
});

it("shows the amount a variable gives the cap of a Run, the pipeline keeping its name until it is typed over", async () => {
  const page = await onRun(doc([loop({ max_iter: 5, max_cost_usd: "$budget" })]), run(cost(5.12), { ...parked, variables: { budget: 5 } } as Partial<RunState>));
  await edit();
  const seen: unknown[] = [pane()];
  effect();
  // Changed elsewhere meanwhile: a cap nobody touched follows, one typed over stays.
  await page.run(run(cost(5.12), { ...parked, region_max_cost_overrides: { review: 6 } } as Partial<RunState>));
  seen.push([...effect(), tab().dirty]);
  await type(cap(), "8");
  seen.push(effect());
  expect(seen).toEqual([
    [
      "<repeat> review‹review› loop · lap 4/5 <pencil>Editing for this run",
      "review · max 5 · ≤ $5",
      "<wallet> Budget reached · Run awaiting you. Raise max_cost_usd and save to run the next lap, or end the region.",
      "[open <chevron-down> Loop cost]",
      "~$5.12 / $5 102 % of cap · laps 1–4",
      "[open <chevron-down> Bound]",
      "max_iter‹Applies live to a running region, never below the lap it is on›",
      "{: 5}",
      "max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
      "$ {no cap: 5}‹$budget = 5› [<x> Remove the cost cap]",
      "<info> Applies live. Saving resumes the Run at the next lap.",
      "[open <chevron-down> Members 2]",
      "[Implementer impl]‹impl› [Reviewer rev]‹rev›",
      "[end region]",
    ],
    [
      `- loop review bounded impl,rev {"max_cost_usd":"$budget","max_iter":5}`,
      `+ loop review bounded impl,rev {"max_cost_usd":6,"max_iter":5}`,
      "in the pane",
      "- review · max 5 · ≤ $5",
      "- ~$5.12 / $5 102 % of cap · laps 1–4",
      "- $ {no cap: 5}‹$budget = 5› [<x> Remove the cost cap]",
      "+ review · max 5 · ≤ $6",
      "+ ~$5.12 / $6 85 % of cap · laps 1–4",
      "+ $ {no cap: 6} [<x> Remove the cost cap]",
      false,
    ],
    [
      `- loop review bounded impl,rev {"max_cost_usd":6,"max_iter":5}`,
      `+ loop review bounded impl,rev {"max_cost_usd":8,"max_iter":5}`,
      "in the pane",
      "- review · max 5 · ≤ $6",
      "- <wallet> Budget reached · Run awaiting you. Raise max_cost_usd and save to run the next lap, or end the region.",
      "- ~$5.12 / $6 85 % of cap · laps 1–4",
      "- $ {no cap: 6} [<x> Remove the cost cap]",
      "- [end region]",
      "+ review · max 5 · ≤ $8",
      "+ ~$5.12 / $8 64 % of cap · laps 1–4",
      "+ $ {no cap: 8} [<x> Remove the cost cap]",
    ],
  ]);
});

it("shows the laps a variable allows a Run, the field keeping its name (CORE-624)", async () => {
  const p = doc([loop({ max_iter: "$laps" })], { variables: { laps: { type: "int", default: 5 } } });
  const page = await onRun(p, run(null));
  const laps = () => pane()!.filter((line) => /· (lap|max) |\$laps/.test(line));
  const seen: unknown[] = [["by default", ...laps()]];
  await page.run(run(null, { variables: { laps: 3 } }));
  seen.push(["launched with 3", ...laps()]);
  await page.run(run(null, { variables: { laps: 3 }, region_max_iter_overrides: { review: 8 } }));
  seen.push(["then raised", ...laps()]);
  expect(seen).toEqual([
    ["by default", "<repeat> review‹review› loop · lap 4/5", "review · max 5", "{: $laps}"],
    ["launched with 3", "<repeat> review‹review› loop · lap 4/3", "review · max 3", "{: $laps}"],
    ["then raised", "<repeat> review‹review› loop · lap 4/8", "review · max 8 (declared $laps)", "{: $laps}"],
  ]);
});

it("greys the end of a loop for who may not end it", async () => {
  await onRun(doc([loop({ max_cost_usd: 5 })]), run(cost(5.12, { cap_usd: 5 }), parked), { before: (d) => (d.state.denied["run end_region r1"] = "You may not end a loop.") });
  await edit();
  expect([look("region-end-region"), await why("region-end-region"), daemon.sent()]).toEqual([["[off end region]"], "You may not end a loop.", []]);
});

it("shows nothing of a loop that is gone", async () => {
  await open(doc([loop()]));
  await select("review");
  expect(screen.queryByTestId("region-inspector")).not.toBeNull();
  await select("gone");
  expect([pane(), screen.queryByTestId("region-inspector")]).toEqual([[], null]);
});
