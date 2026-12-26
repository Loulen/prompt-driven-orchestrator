import { expect, it } from "vitest";
import type { CostStat } from "../shared/generated/CostStat";
import type { HarnessCost } from "../shared/generated/HarnessCost";
import type { LoopCost } from "../shared/generated/LoopCost";
import type { NodeCost } from "../shared/generated/NodeCost";
import type { TreeCost } from "../shared/generated/TreeCost";
import { table } from "../test/table";
import { formatCostAmount, formatEstCost, nodeCostAmount, nodeCostTitle } from "./model/costLabel";
import { costCapError, costNearCap, formatCostCap, loopCostLabel, loopCostWindow } from "./model/loopCostLabel";
import { childTreeCostLines, runTreeCostLines, treeCostLabel } from "./model/treeCost";

/** What every surface says of a cost: `~` for an estimate, `†` for a lower bound, `—` when it cannot be known, never `$0` for « unknown ». */

/** The three notes a hover starts with. */
const ESTIMATE = "Estimate from local Claude Code token usage × public list prices — not an invoice.";
const CONVERTED = "Reported by the harness in its own billing unit, converted by a published constant — not re-derived from tokens.";
const DOLLARS = "Reported by the harness in dollars per message (conversion constant 1.0) — not an estimate, not re-derived from tokens.";
/** What `says` answers to each case. */
const all = <In, Out>(cases: Record<string, In>, says: (input: In) => Out) => Object.fromEntries(Object.entries(cases).map(([name, input]) => [name, says(input)]));

it("an amount: 4 decimals under a dollar, 2 from there", () => {
  table<[number | null, boolean, boolean], string>(
    {
      "an estimate": [[2, false, true], "~$2.00"],
      "in dollars, as billed": [[2, false, false], "$2.00"],
      "a lower bound": [[12.5, true, true], "~$12.50†"],
      "a billed lower bound": [[1, true, false], "$1.00†"],
      "just under a dollar": [[0.999, false, true], "~$0.9990"],
      "nothing spent": [[0, false, true], "~$0.0000"],
      "nothing could be priced": [[0, true, true], "—"],
      "unknown": [[null, false, false], "—"],
    },
    (args) => formatCostAmount(...args),
  );
});

it("the cost of a node, and what its hover says of it", () => {
  const cases: Record<string, Partial<NodeCost>> = {
    "an estimate": {},
    "reported in another unit": { form: "reported" },
    "reported in dollars": { form: "reported", reported_in_usd: true },
    "of several harnesses": { form: null },
    "a lower bound": { partial: true },
    "a lower bound, its model known": { partial: true, unpriced_models: ["mystery"] },
    "a lower bound, its models known": { partial: true, unpriced_models: ["mystery", "riddle"] },
    "nothing could be priced": { usd: 0, partial: true, unpriced_models: ["mystery"] },
    "unknown": { usd: null, form: null, unavailable_reasons: ["no transcript", "no price"] },
    "unknown, without a word": { usd: null, form: null },
    "known, whatever a reason says": { unavailable_reasons: ["no transcript"] },
    "run twice": { executions: 2 },
  };
  expect(all(cases, (over) => ((cost: NodeCost) => [nodeCostAmount(cost), nodeCostTitle(cost)])({ usd: 1, form: "derived", reported_in_usd: false, partial: false, executions: 1, readable_executions: 1, ...over }))).toEqual({
    "an estimate": ["~$1.00", ESTIMATE],
    "reported in another unit": ["~$1.00", CONVERTED],
    "reported in dollars": ["$1.00", DOLLARS],
    "of several harnesses": ["~$1.00", "Includes derived estimates and harness-reported costs; reported portions are not re-derived from tokens."],
    "a lower bound": ["~$1.00†", `${ESTIMATE} Lower bound: an unpriced model was excluded.`],
    "a lower bound, its model known": ["~$1.00†", `${ESTIMATE} Lower bound: unpriced model excluded: mystery.`],
    "a lower bound, its models known": ["~$1.00†", `${ESTIMATE} Lower bound: unpriced models excluded: mystery, riddle.`],
    "nothing could be priced": ["—", `${ESTIMATE} Lower bound: unpriced model excluded: mystery.`],
    "unknown": ["—", "Cost projected from attributed harness contributions. Cost unavailable: no transcript; no price."],
    "unknown, without a word": ["—", "Cost projected from attributed harness contributions."],
    "known, whatever a reason says": ["~$1.00", ESTIMATE],
    "run twice": ["~$1.00", `${ESTIMATE} Covers 2 executions of this node.`],
  });
});

const claude = (usd: number, over: Partial<HarnessCost> = {}): HarnessCost => ({ harness: "claude", usd, form: "derived", partial: false, unpriced_models: [], reported_in_usd: false, ...over });
const copilot = (usd: number): HarnessCost => ({ ...claude(usd), harness: "copilot", form: "reported" });
const pi = (usd: number): HarnessCost => ({ ...copilot(usd), harness: "pi", reported_in_usd: true });

it("the cost of a Run: one figure, or one per harness", () => {
  const cases: Record<string, Parameters<typeof formatEstCost>> = {
    "an estimate": [1.23, false],
    "a lower bound": [2.5, true],
    "a lower bound, its model known": [2.5, true, ["mystery"]],
    "nothing could be priced": [0, true, ["mystery", "riddle"]],
    "nothing could be priced, by whom unknown": [0, true],
    "a harness without a cost": [4.2, true, ["mystery"], ["opencode"]],
    "two harnesses without a cost": [0, false, [], ["opencode", "codex"]],
    "two harnesses": [7, false, [], [], [claude(5), copilot(2)]],
    "two harnesses, one a lower bound": [7, true, ["mystery"], [], [claude(5, { partial: true, unpriced_models: ["mystery"] }), copilot(2)]],
    "two harnesses, one not priced": [0.0302, true, ["mystery"], [], [claude(0, { partial: true, unpriced_models: ["mystery"] }), copilot(0.0302)]],
    "two harnesses, a third without a cost": [0, false, [], ["opencode"], [claude(0.342386), copilot(0.1005058)]],
    "an estimate and dollars": [5.02, false, [], [], [claude(5), pi(0.020682)]],
    "dollars alone": [0.020682, false, [], [], [pi(0.020682)]],
    "a converted unit alone": [1, false, [], [], [copilot(1)]],
    "one harness, not priced": [0, true, ["mystery"], [], [claude(0, { partial: true, unpriced_models: ["mystery"] })]],
    "dollars, another harness without a cost": [0, false, [], ["opencode"], [pi(0.5)]],
  };
  expect(all(cases, (args) => formatEstCost(...args))).toEqual({
    "an estimate": { text: "~$1.23", dagger: false, title: ESTIMATE },
    "a lower bound": { text: "~$2.50", dagger: true, title: `${ESTIMATE} Lower bound: an unpriced model was excluded.` },
    "a lower bound, its model known": { text: "~$2.50", dagger: true, title: `${ESTIMATE} Lower bound: unpriced model excluded: mystery.` },
    "nothing could be priced": { text: "—", dagger: false, title: `${ESTIMATE} Not priced: mystery, riddle has no price in the table, so this cost cannot be estimated.` },
    "nothing could be priced, by whom unknown": { text: "—", dagger: false, title: `${ESTIMATE} Not priced: an unpriced model has no price in the table, so this cost cannot be estimated.` },
    "a harness without a cost": { text: "—", dagger: false, title: `${ESTIMATE} Cost unavailable: harness opencode has no cost source, so this Run's cost cannot be estimated.` },
    "two harnesses without a cost": { text: "—", dagger: false, title: `${ESTIMATE} Cost unavailable: harnesses opencode, codex have no cost source, so this Run's cost cannot be estimated.` },
    "two harnesses": {
      text: "~$7.00",
      dagger: false,
      title: `~$5.00 via \`claude\` (derived). ${ESTIMATE} ~$2.00 via \`copilot\` (reported). ${CONVERTED}`,
      ventilation: [{ harness: "claude", text: "~$5.00", form: "derived" }, { harness: "copilot", text: "~$2.00", form: "reported" }],
    },
    "two harnesses, one a lower bound": {
      text: "~$7.00",
      dagger: true,
      title: `~$5.00 via \`claude\` (derived). ${ESTIMATE} Lower bound: unpriced model excluded: mystery. ~$2.00 via \`copilot\` (reported). ${CONVERTED}`,
      ventilation: [{ harness: "claude", text: "~$5.00", form: "derived" }, { harness: "copilot", text: "~$2.00", form: "reported" }],
    },
    "two harnesses, one not priced": {
      text: "~$0.0302",
      dagger: true,
      title: `— via \`claude\` (derived). ${ESTIMATE} Lower bound: unpriced model excluded: mystery. ~$0.0302 via \`copilot\` (reported). ${CONVERTED}`,
      ventilation: [{ harness: "claude", text: "—", form: "derived" }, { harness: "copilot", text: "~$0.0302", form: "reported" }],
    },
    "two harnesses, a third without a cost": {
      text: "—",
      dagger: false,
      title: `Cost unavailable: harness opencode has no cost source, so this Run's cost cannot be estimated. ~$0.3424 via \`claude\` (derived). ${ESTIMATE} ~$0.1005 via \`copilot\` (reported). ${CONVERTED}`,
      ventilation: [{ harness: "claude", text: "~$0.3424", form: "derived" }, { harness: "copilot", text: "~$0.1005", form: "reported" }],
    },
    "an estimate and dollars": {
      text: "~$5.02",
      dagger: false,
      title: `~$5.00 via \`claude\` (derived). ${ESTIMATE} $0.0207 via \`pi\` (reported). ${DOLLARS}`,
      ventilation: [{ harness: "claude", text: "~$5.00", form: "derived" }, { harness: "pi", text: "$0.0207", form: "reported" }],
    },
    "dollars alone": { text: "$0.0207", dagger: false, title: `$0.0207 via \`pi\` (reported). ${DOLLARS}`, ventilation: [{ harness: "pi", text: "$0.0207", form: "reported" }] },
    "a converted unit alone": { text: "~$1.00", dagger: false, title: `~$1.00 via \`copilot\` (reported). ${CONVERTED}`, ventilation: [{ harness: "copilot", text: "~$1.00", form: "reported" }] },
    "one harness, not priced": { text: "—", dagger: false, title: `${ESTIMATE} Not priced: mystery has no price in the table, so this cost cannot be estimated.` },
    "dollars, another harness without a cost": {
      text: "—",
      dagger: false,
      title: `Cost unavailable: harness opencode has no cost source, so this Run's cost cannot be estimated. $0.5000 via \`pi\` (reported). ${DOLLARS}`,
      ventilation: [{ harness: "pi", text: "$0.5000", form: "reported" }],
    },
  });
});

const loop = (over: Partial<LoopCost> = {}): LoopCost => ({
  usd: 1.2,
  estimated: true,
  partial: false,
  executions: 3,
  readable_executions: 3,
  members: [{ node_id: "impl", usd: 0.7, estimated: true, partial: false, executions: 2 }, { node_id: "rev", usd: 0.5, estimated: true, partial: false, executions: 1 }],
  ...over,
});

it("the cost of a loop, what it covers and the share of each member", () => {
  const cases: Record<string, Partial<LoopCost>> = {
    "an estimate": {},
    "in dollars": { estimated: false, members: [{ node_id: "impl", usd: 1.2, estimated: false, partial: false, executions: 3 }] },
    "without a member": { members: [] },
    "a lower bound": { partial: true, members: [{ node_id: "impl", usd: 0.7, estimated: true, partial: true, executions: 2 }, { node_id: "rev", usd: null, estimated: true, partial: true, executions: 1 }] },
    "a model not priced": { partial: true, unpriced_models: ["mystery"] },
    "a member's run not read": { partial: true, readable_executions: 2 },
    "every cause at once": { partial: true, readable_executions: 1, unavailable_reasons: ["no transcript", "no price"], unpriced_models: ["mystery", "riddle"] },
    "unknown": { usd: null, readable_executions: 0, unavailable_reasons: ["no transcript"] },
    "unknown, without a word": { usd: null },
  };
  expect(all(cases, (over) => Object.values(loopCostLabel(loop(over), "laps 1–3", (id) => ({ impl: "Implement" })[id] ?? id)))).toEqual({
    "an estimate": ["~$1.20", `Loop cost, laps 1–3: ${ESTIMATE}\nImplement ~$0.7000 · rev ~$0.5000`],
    "in dollars": ["$1.20", `Loop cost, laps 1–3: ${DOLLARS}\nImplement $1.20`],
    "without a member": ["~$1.20", `Loop cost, laps 1–3: ${ESTIMATE}`],
    "a lower bound": ["~$1.20†", `Loop cost, laps 1–3: ${ESTIMATE} Lower bound: an unpriced model was excluded.\nImplement ~$0.7000† · rev —`],
    "a model not priced": ["~$1.20†", `Loop cost, laps 1–3: ${ESTIMATE} Lower bound: unpriced model excluded: mystery.\nImplement ~$0.7000 · rev ~$0.5000`],
    "a member's run not read": ["~$1.20†", `Loop cost, laps 1–3: ${ESTIMATE} Lower bound: 1 member execution has no readable cost.\nImplement ~$0.7000 · rev ~$0.5000`],
    "every cause at once": [
      "~$1.20†",
      `Loop cost, laps 1–3: ${ESTIMATE} Lower bound: unpriced models excluded: mystery, riddle. Lower bound: 2 member executions have no readable cost (no transcript; no price).\nImplement ~$0.7000 · rev ~$0.5000`,
    ],
    "unknown": ["—", "Loop cost, laps 1–3: Cost projected from attributed harness contributions. Cost unavailable: no transcript.\nImplement ~$0.7000 · rev ~$0.5000"],
    "unknown, without a word": ["—", "Loop cost, laps 1–3: Cost projected from attributed harness contributions.\nImplement ~$0.7000 · rev ~$0.5000"],
  });
  expect(loopCostLabel(loop({ partial: true, executions: 3, readable_executions: 2, unavailable_reasons: ["no price"] } as never), "lap 1").title).toContain("1 member execution has no readable cost (no price).");
  expect(loopCostLabel(loop(), "lap 1").title.split("\n")[1]).toEqual("impl ~$0.7000 · rev ~$0.5000");
  table<[boolean, number], string>(
    { "one lap": [[false, 1], "lap 1"], "laps": [[false, 3], "laps 1–3"], "one item": [[true, 1], "1 item"], "items": [[true, 2], "2 items"] },
    (args) => loopCostWindow(...args),
  );
});

it("a cost cap: how it is written, when the spend turns amber, what is refused", () => {
  table({ "whole": [5, "$5"], "cents": [2.5, "$2.50"], "one cent": [0.01, "$0.01"], "under a cent": [0.005, "$0.0050"] }, formatCostCap);
  table<[number | null, number | null], boolean>(
    { "under 80 %": [[3.99, 5], false], "at 80 %": [[4, 5], true], "past it": [[9, 5], true], "nothing known": [[null, 5], false], "no cap": [[4, null], false] },
    (args) => costNearCap(...args),
  );
  const number = "A number or a $var";
  table<[string, string[]?], string | null>(
    {
      "no cap": [[" "], null],
      "a number": [[" 0.5 "], null],
      "zero": [["0"], "Must be above 0"],
      "below": [["-2"], "Must be above 0"],
      "a word": [["five"], number],
      "without an end": [["Infinity"], number],
      "a variable": [["$budget_2"], null],
      "a variable declared": [["$budget", ["budget"]], null],
      "a variable not declared": [["$nope", ["budget"]], "No such variable"],
      "a dollar alone": [["$"], number],
      "a dollar amount": [["$5"], number],
      "two words": [["$a b"], number],
    },
    (args) => costCapError(...args),
  );
});

it("the cost of a Run and its child runs", () => {
  const usd = (amount: number, over: Partial<CostStat> = {}): CostStat => ({ usd: amount, partial: false, unpriced_models: [], uncosted_harnesses: [], by_harness: [], ...over });
  const cases: Record<string, Partial<TreeCost>> = {
    "one level": {},
    "two levels": { by_depth: [{ depth: 1, runs: 3, cost: usd(1.1, { partial: true }) }, { depth: 2, runs: 1, cost: null }] },
    "a run without a cost": { total: null, children: null, unavailable_runs: 1, descendants: 1 },
    "runs without a cost": { total: null, children: null, unavailable_runs: 2 },
    "one child run": { descendants: 1 },
    "without a cost, by which unknown": { total: null, unavailable_runs: 0 },
    "a harness without a cost": { total: usd(0, { uncosted_harnesses: ["opencode"] }) },
    "harnesses without a cost": { total: usd(0, { partial: true, uncosted_harnesses: ["opencode", "codex"] }) },
    "a lower bound": { total: usd(4.2, { partial: true, unpriced_models: ["mystery"] }), children: usd(2.4, { partial: true }) },
    "a lower bound, of two models": { total: usd(4.2, { partial: true, unpriced_models: ["mystery", "riddle"] }) },
    "a lower bound, by whom unknown": { total: usd(4.2, { partial: true }) },
    "nothing could be priced": { total: usd(0, { partial: true, unpriced_models: ["mystery"] }) },
    "dollars": { total: usd(4.2, { by_harness: [pi(4.2)] }) },
  };
  const tree = (over: Partial<TreeCost>): TreeCost => ({ total: usd(4.2), parent: usd(1.8), children: usd(2.4), descendants: 4, by_depth: [{ depth: 1, runs: 4, cost: usd(2.4) }], unavailable_runs: 0, ...over });
  expect(all(cases, (over) => runTreeCostLines(treeCostLabel(tree(over))))).toEqual({
    "one level": ["Est. cost · tree ~$4.20", "Parent run ~$1.80", "Child runs (4) ~$2.40", "Includes this run and its 4 child runs."],
    "one child run": ["Est. cost · tree ~$4.20", "Parent run ~$1.80", "Child runs (1) ~$2.40", "Includes this run and its 1 child run."],
    "two levels": ["Est. cost · tree ~$4.20", "Parent run ~$1.80", "Child runs (4) ~$2.40", "Depth 1 ~$1.10† · Depth 2 —", "Includes this run and its 4 child runs."],
    "a run without a cost": ["Cost unavailable", "The cost of 1 run in this tree cannot be computed.", "Parent run ~$1.80", "Child runs (1) —"],
    "runs without a cost": ["Cost unavailable", "The cost of 2 runs in this tree cannot be computed.", "Parent run ~$1.80", "Child runs (4) —"],
    "without a cost, by which unknown": ["Cost unavailable", "The cost of 1 run in this tree cannot be computed.", "Parent run ~$1.80", "Child runs (4) ~$2.40"],
    "a harness without a cost": ["Cost unavailable", "Harness opencode has no cost source, so this tree's cost cannot be estimated.", "Parent run ~$1.80", "Child runs (4) ~$2.40"],
    "harnesses without a cost": ["Cost unavailable", "Harnesses opencode, codex have no cost source, so this tree's cost cannot be estimated.", "Parent run ~$1.80", "Child runs (4) ~$2.40"],
    "a lower bound": ["Est. cost · tree ~$4.20†", "Parent run ~$1.80", "Child runs (4) ~$2.40†", "Lower bound: unpriced model excluded: mystery.", "Includes this run and its 4 child runs."],
    "a lower bound, of two models": [
      "Est. cost · tree ~$4.20†",
      "Parent run ~$1.80",
      "Child runs (4) ~$2.40",
      "Lower bound: unpriced models excluded: mystery, riddle.",
      "Includes this run and its 4 child runs.",
    ],
    "a lower bound, by whom unknown": ["Est. cost · tree ~$4.20†", "Parent run ~$1.80", "Child runs (4) ~$2.40", "Lower bound: an unpriced model was excluded.", "Includes this run and its 4 child runs."],
    "nothing could be priced": ["Est. cost · tree —", "Parent run ~$1.80", "Child runs (4) ~$2.40", "Includes this run and its 4 child runs."],
    "dollars": ["Est. cost · tree $4.20", "Parent run ~$1.80", "Child runs (4) ~$2.40", "Includes this run and its 4 child runs."],
  });
  expect(all(cases, (over) => childTreeCostLines(treeCostLabel(tree(over))))).toEqual({
    "one level": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "Tree cost: this child run and its descendants."],
    "one child run": ["Parent run ~$1.80 · Child runs (1) ~$2.40", "Tree cost: this child run and its descendants."],
    "two levels": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "Tree cost: this child run and its descendants."],
    "a run without a cost": ["Parent run ~$1.80 · Child runs (1) —", "The cost of 1 run in this tree cannot be computed.", "Tree cost: this child run and its descendants."],
    "runs without a cost": ["Parent run ~$1.80 · Child runs (4) —", "The cost of 2 runs in this tree cannot be computed.", "Tree cost: this child run and its descendants."],
    "without a cost, by which unknown": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "The cost of 1 run in this tree cannot be computed.", "Tree cost: this child run and its descendants."],
    "a harness without a cost": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "Harness opencode has no cost source, so this tree's cost cannot be estimated.", "Tree cost: this child run and its descendants."],
    "harnesses without a cost": [
      "Parent run ~$1.80 · Child runs (4) ~$2.40",
      "Harnesses opencode, codex have no cost source, so this tree's cost cannot be estimated.",
      "Tree cost: this child run and its descendants.",
    ],
    "a lower bound": ["Parent run ~$1.80 · Child runs (4) ~$2.40†", "Lower bound: unpriced model excluded: mystery.", "Tree cost: this child run and its descendants."],
    "a lower bound, of two models": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "Lower bound: unpriced models excluded: mystery, riddle.", "Tree cost: this child run and its descendants."],
    "a lower bound, by whom unknown": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "Lower bound: an unpriced model was excluded.", "Tree cost: this child run and its descendants."],
    "nothing could be priced": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "Tree cost: this child run and its descendants."],
    "dollars": ["Parent run ~$1.80 · Child runs (4) ~$2.40", "Tree cost: this child run and its descendants."],
  });
});
