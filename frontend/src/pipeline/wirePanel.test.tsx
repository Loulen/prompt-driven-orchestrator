import { screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { formatWhenPill } from "./components/editEdgeDerivation";
import { pipelineToYamlObject } from "../lib/serializePipeline";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import { effect, openEditor, pane, select, startEditor, stopEditor, tab } from "../test/editor";
import { flow, node, wire } from "../test/pipelineDoc";
import { runOf, step as ran } from "../test/runs";
import { at, choose, click, control, look, settle, type } from "../test/steps";

/** The panel of a wire: what it carries, when it fires, how it goes and how it is drawn. */

beforeEach(startEditor);
afterEach(stopEditor);

const reviewer = () => node("rev", {
  name: "Reviewer",
  outputs: [
    { name: "verdict", frontmatter: { verdict: { type: "enum", allowed: ["PASS", "FAIL"] }, blocking: { type: "bool" }, level: { type: "enum", allowed: ["1", "2"] } } },
    { name: "spec", frontmatter: { ready: { type: "bool" }, title: { type: "string" } } },
    { name: "notes" },
  ] as never,
  live_artifacts: [{ name: "progress" }] as never,
});
const doc = (...edges: EdgeDef[]) => flow([reviewer(), node("impl", { name: "Implementer", outputs: [{ name: "diff" }] })], edges, { variables: { max: { type: "int", default: 5 } } as never });
const to = (over: Partial<EdgeDef> = {}, text = "rev.verdict>impl.review") => wire(text, over);
const when = (clause: object, text?: string) => to({ when: clause as EdgeDef["when"] }, text);
const open = async (...edges: EdgeDef[]) => {
  await openEditor({ p: doc(...edges) });
  await select(0);
};
const first = () => tab().pipeline.edges[0];
/** The wire as it goes in the file. */
const filed = () => (pipelineToYamlObject(tab().pipeline).edges as object[])[0];
const rows = (area: string | Element = "when-editor") => [...at(area).querySelectorAll<HTMLElement>("[data-testid=condition-row]")];
const conditions = () => look("when-editor", { titles: false });
const label = { Field: /^Field/, Op: /^Operator/, Output: /^Output/, Value: /^Value/ };

it("shows the way of a wire, the outputs it carries, and nothing of a run yet", async () => {
  await open(to());
  const seen: unknown[] = [pane()];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  const box = (port: string) => at(`output-checkbox-${port}`).querySelector("input")!;
  await step("the only one stays", click(box("verdict")));
  await step("one more", click(box("notes")));
  await step("one before it", click(box("spec")));
  seen.push(filed());
  await step("the first goes", click(box("verdict")));
  await step("back to one", click(box("notes")));
  seen.push(filed());
  expect(seen).toEqual([
    [
      "<arrow-right> Reviewer‹Reviewer› .verdict <arrow-right> Implementer‹Implementer›",
      "Reviewer.verdict → Implementer.review‹Reviewer.verdict → Implementer.review›",
      "[open <chevron-down> Outputs 1]",
      "{on } verdict <lock>‹An edge always carries at least one output›",
      "{} spec‹spec›",
      "{} notes‹notes›",
      "[open <chevron-down> Conditions 0]",
      "Else‹Default branch: fires only when no sibling edge matched›",
      "[ Default branch: fires only when no sibling edge matched]‹Default branch: fires only when no sibling edge matched›",
      "status! <infinity> Always",
      "‹No condition: this edge always fires›",
      "[<plus>Add condition] [<list-plus>Add « Any of »]‹A group of conditions of which one is enough›",
      "[open <chevron-down> Routing]",
      "Route‹Right-angle route on the wiring grid, recomputed on every node move›",
      "Automatic",
      "[open <chevron-down> Display] (Layout only) <layout-template>‹Layout only: saved in the file, ignored by the semantic diff›",
      "Labels‹Output labels: the name of each carried output near the arrow's base›",
      "[on Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base› · default",
      "Under nodes‹Draw under nodes: edges draw above nodes by default›",
      "[ Draw under nodes: edges draw above nodes by default]‹Draw under nodes: edges draw above nodes by default›",
      "[open <chevron-down> Runtime]",
      "status! <activity> No run yet",
      "‹Shown here while a run evaluates this edge, never on the canvas›",
    ],
    ["the only one stays"],
    [
      "one more",
      "- rev.verdict>impl.review",
      "+ rev.verdict+notes>impl.review",
      "in the pane",
      "- <arrow-right> Reviewer‹Reviewer› .verdict <arrow-right> Implementer‹Implementer›",
      "- Reviewer.verdict → Implementer.review‹Reviewer.verdict → Implementer.review›",
      "- [open <chevron-down> Outputs 1]",
      "- {on } verdict <lock>‹An edge always carries at least one output›",
      "- {} notes‹notes›",
      "+ <arrow-right> Reviewer‹Reviewer› .verdict+notes <arrow-right> Implementer‹Implementer›",
      "+ Reviewer.verdict+notes → Implementer.verdict+notes‹Reviewer.verdict+notes → Implementer.verdict+notes›",
      "+ [open <chevron-down> Outputs 2]",
      "+ {on } verdict‹verdict›",
      "+ {on } notes‹notes›",
      "+ One emergent input per carried port on Implementer‹One edge, one firing: one emergent input per carried port on Implementer (ADR-0073)›",
    ],
    [
      "one before it",
      "- rev.verdict+notes>impl.review",
      "+ rev.verdict+spec+notes>impl.review",
      "in the pane",
      "- <arrow-right> Reviewer‹Reviewer› .verdict+notes <arrow-right> Implementer‹Implementer›",
      "- Reviewer.verdict+notes → Implementer.verdict+notes‹Reviewer.verdict+notes → Implementer.verdict+notes›",
      "- [open <chevron-down> Outputs 2]",
      "- {} spec‹spec›",
      "+ <arrow-right> Reviewer‹Reviewer› .verdict+spec+notes <arrow-right> Implementer‹Implementer›",
      "+ Reviewer.verdict+spec+notes → Implementer.verdict+spec+notes‹Reviewer.verdict+spec+notes → Implementer.verdict+spec+notes›",
      "+ [open <chevron-down> Outputs 3]",
      "+ {on } spec‹spec›",
    ],
    { source: { node: "rev", ports: ["verdict", "spec", "notes"] }, target: { node: "impl", port: "review" } },
    [
      "the first goes",
      "- rev.verdict+spec+notes>impl.review",
      "+ rev.spec+notes>impl.review",
      "in the pane",
      "- <arrow-right> Reviewer‹Reviewer› .verdict+spec+notes <arrow-right> Implementer‹Implementer›",
      "- Reviewer.verdict+spec+notes → Implementer.verdict+spec+notes‹Reviewer.verdict+spec+notes → Implementer.verdict+spec+notes›",
      "- [open <chevron-down> Outputs 3]",
      "- {on } verdict‹verdict›",
      "+ <arrow-right> Reviewer‹Reviewer› .spec+notes <arrow-right> Implementer‹Implementer›",
      "+ Reviewer.spec+notes → Implementer.spec+notes‹Reviewer.spec+notes → Implementer.spec+notes›",
      "+ [open <chevron-down> Outputs 2]",
      "+ {} verdict‹verdict›",
    ],
    [
      "back to one",
      "- rev.spec+notes>impl.review",
      "+ rev.spec>impl.review",
      "in the pane",
      "- <arrow-right> Reviewer‹Reviewer› .spec+notes <arrow-right> Implementer‹Implementer›",
      "- Reviewer.spec+notes → Implementer.spec+notes‹Reviewer.spec+notes → Implementer.spec+notes›",
      "- [open <chevron-down> Outputs 2]",
      "- {on } spec‹spec›",
      "- {on } notes‹notes›",
      "- One emergent input per carried port on Implementer‹One edge, one firing: one emergent input per carried port on Implementer (ADR-0073)›",
      "+ <arrow-right> Reviewer‹Reviewer› .spec <arrow-right> Implementer‹Implementer›",
      "+ Reviewer.spec → Implementer.review‹Reviewer.spec → Implementer.review›",
      "+ [open <chevron-down> Outputs 1]",
      "+ {on } spec <lock>‹An edge always carries at least one output›",
      "+ {} notes‹notes›",
    ],
    { source: { node: "rev", port: "spec" }, target: { node: "impl", port: "review" } },
  ]);
});

it("keeps an output the node no longer declares, and says when it declares none", async () => {
  await openEditor({ p: flow([node("a", { outputs: [{ name: "out" }] }), node("bare", { outputs: [] }), node("b")], ["a.out+gone>b.in", "bare.old>b.x"]) });
  const seen = [];
  for (const wire of [0, 1]) {
    await select(wire);
    seen.push(pane()!.slice(0, 7));
  }
  expect(seen).toEqual([
    [
      "<arrow-right> A‹A› .out+gone <arrow-right> B‹B›",
      "A.out+gone → B.out+gone‹A.out+gone → B.out+gone›",
      "[open <chevron-down> Outputs 2]",
      "{on } out‹out›",
      "{on } gone‹gone›",
      "One emergent input per carried port on B‹One edge, one firing: one emergent input per carried port on B (ADR-0073)›",
      "[open <chevron-down> Conditions 0]",
    ],
    [
      "<arrow-right> BARE‹BARE› .old <arrow-right> B‹B›",
      "BARE.old → B.x‹BARE.old → B.x›",
      "[open <chevron-down> Outputs 1]",
      "{on } old <lock>‹An edge always carries at least one output›",
      "[open <chevron-down> Conditions 0]",
      "Else‹Default branch: fires only when no sibling edge matched›",
      "[ Default branch: fires only when no sibling edge matched]‹Default branch: fires only when no sibling edge matched›",
    ],
  ]);
});

it("writes a condition field by field, each with the operators and the values it takes", async () => {
  await open(to());
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => {
    const offered = await gesture;
    seen.push([what, ...(Array.isArray(offered) ? [offered] : []), first().when ?? null, conditions()]);
  };
  await step("the first field free", click("add-condition"));
  await step("a value of its list", choose(label.Value, "FAIL"));
  await step("yes or no", choose(label.Field, /^blocking/));
  await step("false", click(control("radio", "false")));
  await step("only equal or not", choose(label.Op, "≠"));
  await step("the lap", choose(label.Field, /^iter/));
  await step("every operator", choose(label.Op, "≥"));
  await step("a number", type("value-input", "3"));
  // What the field shows of a list is a bug, noted apart: only the pipeline is read here.
  await choose(label.Op, "in");
  await type("value-input", "PASS, FAIL");
  seen.push(["a list", first().when]);
  await step("a yes or no does not take ≥ nor a list", choose(label.Field, /^blocking/));
  await step("a list value that reads as a number", choose(label.Field, /^level/).then(() => choose(label.Value, "2")));
  await step("a variable of the pipeline", choose(label.Field, /max/));
  await step("none", click("delete-condition"));
  expect(seen).toEqual([
    [
      "the first field free",
      { verdict: { eq: "" } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "a value of its list",
      ["[on <check> —]", "[PASS]", "[FAIL]"],
      { verdict: { eq: "FAIL" } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [FAIL <chevron-down>] [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "yes or no",
      [
        "Output · verdict",
        "[on <check> verdict enum · PASS | FAIL]",
        "[blocking bool]",
        "[level enum · 1 | 2]",
        "Loop",
        "[iter int · loop iteration]",
        "Pipeline variables",
        "[$max int · default 5]",
      ],
      { blocking: { eq: true } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [blocking <chevron-down>] [= <chevron-down>]",
        "[on true] [false]",
        "[<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "false",
      { blocking: { eq: false } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [blocking <chevron-down>] [= <chevron-down>]",
        "[true] [on false]",
        "[<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "only equal or not",
      ["[on <check> =]", "[≠]"],
      { blocking: { neq: false } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [blocking <chevron-down>] [≠ <chevron-down>]",
        "[true] [on false]",
        "[<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "the lap",
      [
        "Output · verdict",
        "[verdict enum · PASS | FAIL]",
        "[on <check> blocking bool]",
        "[level enum · 1 | 2]",
        "Loop",
        "[iter int · loop iteration]",
        "Pipeline variables",
        "[$max int · default 5]",
      ],
      { iter: { neq: "" } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [iter <chevron-down>] [≠ <chevron-down>] {Value: (value)} [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "every operator",
      ["[=]", "[on <check> ≠]", "[<]", "[≤]", "[>]", "[≥]", "[in]", "[not in]"],
      { iter: { gte: "" } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [iter <chevron-down>] [≥ <chevron-down>] {Value: (value)} [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "a number",
      { iter: { gte: 3 } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [iter <chevron-down>] [≥ <chevron-down>] {Value: 3} [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    ["a list", { iter: { in: ["PASS", "FAIL"] } }],
    [
      "a yes or no does not take ≥ nor a list",
      [
        "Output · verdict",
        "[verdict enum · PASS | FAIL]",
        "[blocking bool]",
        "[level enum · 1 | 2]",
        "Loop",
        "[on <check> iter int · loop iteration]",
        "Pipeline variables",
        "[$max int · default 5]",
      ],
      { blocking: { eq: true } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [blocking <chevron-down>] [= <chevron-down>]",
        "[on true] [false]",
        "[<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "a list value that reads as a number",
      ["[on <check> —]", "[1]", "[2]"],
      { level: { eq: "2" } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [level <chevron-down>] [= <chevron-down>] [2 <chevron-down>] [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    [
      "a variable of the pipeline",
      [
        "Output · verdict",
        "[verdict enum · PASS | FAIL]",
        "[blocking bool]",
        "[on <check> level enum · 1 | 2]",
        "Loop",
        "[iter int · loop iteration]",
        "Pipeline variables",
        "[$max int · default 5]",
      ],
      { "$max": { eq: "" } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [$max <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
    ["none", null, ["<infinity> Always", "[<plus>Add condition] [<list-plus>Add « Any of »]"]],
  ]);
});

it("adds conditions one under the other, never two on the same field and operator", async () => {
  await open(when({ verdict: { eq: "FAIL" } }));
  const shown = () => rows().map((row) => look(row, { titles: false })!.join(" "));
  const seen: unknown[] = [];
  for (let i = 0; i < 4; i++) {
    await click("add-condition");
    seen.push([first().when, shown()]);
  }
  // A row moved onto a pair another one holds takes another operator.
  await choose(label.Field, /^verdict/, rows()[1]);
  seen.push(["moved onto a held pair", first().when, shown()]);
  await choose(label.Op, "=", rows()[1]);
  seen.push(["the operator another row holds", first().when]);
  await click(control("button", "Delete condition", rows()[0]));
  seen.push(["the first deleted", first().when, shown()]);
  expect(seen).toEqual([
    [
      { verdict: { eq: "FAIL" }, blocking: { eq: true } },
      [
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [FAIL <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [blocking <chevron-down>] [= <chevron-down>] [on true] [false] [<x> Delete condition]",
      ],
    ],
    [
      { verdict: { eq: "FAIL" }, blocking: { eq: true }, level: { eq: "" } },
      [
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [FAIL <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [blocking <chevron-down>] [= <chevron-down>] [on true] [false] [<x> Delete condition]",
        "[verdict <chevron-down>] [level <chevron-down>] [= <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
      ],
    ],
    [
      { verdict: { eq: "FAIL" }, blocking: { eq: true }, level: { eq: "" }, iter: { eq: "" } },
      [
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [FAIL <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [blocking <chevron-down>] [= <chevron-down>] [on true] [false] [<x> Delete condition]",
        "[verdict <chevron-down>] [level <chevron-down>] [= <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [iter <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
      ],
    ],
    [
      { verdict: { eq: "FAIL" }, blocking: { eq: true }, level: { eq: "" }, iter: { eq: "" }, "$max": { eq: "" } },
      [
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [FAIL <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [blocking <chevron-down>] [= <chevron-down>] [on true] [false] [<x> Delete condition]",
        "[verdict <chevron-down>] [level <chevron-down>] [= <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [iter <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
        "[verdict <chevron-down>] [$max <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
      ],
    ],
    [
      "moved onto a held pair",
      { verdict: { eq: "FAIL", neq: "" }, level: { eq: "" }, iter: { eq: "" }, "$max": { eq: "" } },
      [
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [FAIL <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [verdict <chevron-down>] [≠ <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [level <chevron-down>] [= <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [iter <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
        "[verdict <chevron-down>] [$max <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
      ],
    ],
    ["the operator another row holds", { verdict: { eq: "FAIL", neq: "" }, level: { eq: "" }, iter: { eq: "" }, "$max": { eq: "" } }],
    [
      "the first deleted",
      { verdict: { neq: "" }, level: { eq: "" }, iter: { eq: "" }, "$max": { eq: "" } },
      [
        "[verdict <chevron-down>] [verdict <chevron-down>] [≠ <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [level <chevron-down>] [= <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [iter <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
        "[verdict <chevron-down>] [$max <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
      ],
    ],
  ]);
  // Moved onto the field of a row further up, a row stays under the hand.
  await choose(label.Field, /^verdict/, rows()[2]);
  expect(shown().map((row) => /\[([$\w]+) <chevron-down>\] \[[=≠]/.exec(row)![1])).toEqual(["verdict", "level", "verdict", "$max"]);
});

it("says why no condition can be added once every pair is held", async () => {
  await openEditor({ p: flow([node("a"), node("b")], [wire("a.out>b.in", { when: { iter: { eq: 1, neq: 2, lt: 3, lte: 4, gt: 5, gte: 6, in: [1] } } as never })]) });
  await select(0);
  const add = () => [look("add-condition"), look(at("add-condition").parentElement!), look("add-condition-why")];
  const seen: unknown[] = [add()];
  await click("add-condition");
  seen.push(add(), first().when);
  // No other pair left to move to: the row stays as it was.
  await choose(label.Op, "=", rows().at(-1)!);
  seen.push(first().when);
  expect(seen).toEqual([
    [["[<plus>Add condition]"], ["[<plus>Add condition]"], null],
    [
      ["[off <plus>Add condition]"],
      ["[off <plus>Add condition]‹Every field already has a condition on each of its operators›"],
      ["Every field already has a condition on each of its operators"],
    ],
    { iter: { eq: 1, neq: 2, lt: 3, lte: 4, gt: 5, gte: 6, in: [1], not_in: [] } },
    { iter: { eq: 1, neq: 2, lt: 3, lte: 4, gt: 5, gte: 6, in: [1], not_in: [] } },
  ]);
});

it("keeps the type of a value nobody touched", async () => {
  const seen: unknown[] = [];
  for (const clause of [{ iter: { eq: "42" } }, { flag: { eq: true } }, { verdict: { eq: "42" }, blocking: { eq: false }, iter: { gte: 2 } }, { blocking: { gte: true } }]) {
    await openEditor({ p: doc(when(clause)) });
    await select(0);
    const held = control("button", label.Op, rows()[0]).textContent;
    const offered = await choose(label.Op, undefined, rows()[0]);
    await choose(label.Op, "≠", rows()[0]);
    const turned = first().when;
    await click("add-condition");
    seen.push([clause, held, offered!.length, turned, first().when]);
    await stopEditor();
    startEditor();
  }
  expect(seen).toEqual([
    [{ iter: { eq: "42" } }, "=", 8, { iter: { neq: "42" } }, { iter: { neq: "42" }, verdict: { eq: "" } }],
    [{ flag: { eq: true } }, "=", 8, { flag: { neq: true } }, { flag: { neq: true }, verdict: { eq: "" } }],
    [
      { verdict: { eq: "42" }, blocking: { eq: false }, iter: { gte: 2 } },
      "=",
      8,
      { verdict: { neq: "42" }, blocking: { eq: false }, iter: { gte: 2 } },
      { verdict: { neq: "42", eq: "" }, blocking: { eq: false }, iter: { gte: 2 } },
    ],
    [{ blocking: { gte: true } }, "≥", 3, { blocking: { neq: true } }, { blocking: { neq: true }, verdict: { eq: "" } }],
  ]);
});

it("reads each condition on one of the outputs carried", async () => {
  await open(when({ blocking: { eq: true } }));
  const spec = () => click(at("output-checkbox-spec").querySelector("input")!);
  const seen: unknown[] = [[await choose(label.Output, undefined, rows()[0]), first().when]];
  await spec();
  seen.push(["a second output", first().when, await choose(label.Output, undefined, rows()[0])]);
  seen.push(["on the other one", await choose(label.Output, "spec", rows()[0]), first().when, await choose(label.Field, undefined, rows()[0])]);
  await click("add-condition");
  seen.push(["a new one starts on the first", first().when]);
  await choose(label.Field, /^title/, rows().find((row) => look(row)!.join().includes("ready"))!);
  await spec();
  seen.push(["back to one output", first().when, conditions()]);
  expect(seen).toEqual([
    [["[on <check> verdict]"], { blocking: { eq: true } }],
    ["a second output", { "verdict.blocking": { eq: true } }, ["[on <check> verdict]", "[spec]"]],
    [
      "on the other one",
      ["[on <check> verdict]", "[spec]"],
      { "spec.ready": { eq: true } },
      ["Output · spec", "[on <check> ready bool]", "[title string]", "Loop", "[iter int · loop iteration]", "Pipeline variables", "[$max int · default 5]"],
    ],
    ["a new one starts on the first", { "spec.ready": { eq: true }, "verdict.verdict": { eq: "" } }],
    [
      "back to one output",
      { verdict: { eq: "" }, title: { eq: "" } },
      [
        "Output Field Op Value",
        "[verdict <chevron-down>] [verdict <chevron-down>] [= <chevron-down>] [— <chevron-down>] [<x> Delete condition]",
        "[verdict <chevron-down>] [title <chevron-down>] [= <chevron-down>] {Value: (value)} [<x> Delete condition]",
        "[<plus>Add condition] [<list-plus>Add « Any of »]",
      ],
    ],
  ]);
});

const ANY = { any: [{ verdict: { eq: "PASS" } }, { iter: { gte: 5 } }] };
it("groups conditions of which one is enough", async () => {
  await open(to());
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, first().when ?? null, formatWhenPill(first().when)]));
  await step("a group", click("add-any-group"));
  await step("a second clause", click("add-any-member"));
  const members = () => rows("any-group");
  await step("its value", choose(label.Value, "PASS", members()[0]));
  await choose(label.Field, /^iter/, members()[1]);
  await choose(label.Op, "≥", members()[1]);
  await step("the lap", type(members()[1].querySelector("input")!, "5"));
  expect(first().when).toEqual(ANY);
  seen.push(pane()!.filter((l) => /Conditions|Any of/.test(l)), look("any-group", { roles: true }));
  await step("and another beside", click("add-condition"));
  seen.push(pane()!.filter((l) => /Conditions|Any of/.test(l)));
  await step("one clause less", click(control("button", "Delete condition", members()[0])));
  await step("the last one takes the group away", click(control("button", "Delete condition", members()[0])));
  await step("a group again", click("add-any-group"));
  await step("deleted whole", click("delete-any-group"));
  expect(seen).toEqual([
    ["a group", { any: [{ verdict: { eq: "" } }] }, "verdict = "],
    ["a second clause", { any: [{ verdict: { eq: "" } }, { verdict: { eq: "" } }] }, "verdict =  or verdict = "],
    ["its value", { any: [{ verdict: { eq: "PASS" } }, { verdict: { eq: "" } }] }, "verdict = PASS or verdict = "],
    ["the lap", { any: [{ verdict: { eq: "PASS" } }, { iter: { gte: 5 } }] }, "verdict = PASS or iter ≥ 5"],
    [
      "[open <chevron-down> Conditions 1]",
      "(Any of)",
      "Any of‹The edge fires when at least one of these conditions holds› [<x> Delete the « Any of » group]",
    ],
    [
      "(Any of)",
      "Any of‹The edge fires when at least one of these conditions holds› [<x> Delete the « Any of » group]",
      "[verdict <chevron-down> =Output]‹verdict›‹Reads the frontmatter of verdict› [verdict <chevron-down> =Field]‹verdict› [= <chevron-down> =Operator]‹=› [PASS <chevron-down> =Value]‹PASS› [<x> Delete condition]",
      "[verdict <chevron-down> =Output]‹verdict›‹Reads the frontmatter of verdict› [iter <chevron-down> =Field]‹iter› [≥ <chevron-down> =Operator]‹≥› {Value: 5} [<x> Delete condition]",
      "[<plus>Add clause]",
    ],
    [
      "and another beside",
      { any: [{ verdict: { eq: "PASS" } }, { iter: { gte: 5 } }], verdict: { eq: "" } },
      "(verdict = PASS or iter ≥ 5) and verdict = ",
    ],
    [
      "[open <chevron-down> Conditions 2]",
      "(Any of)",
      "Any of‹The edge fires when at least one of these conditions holds› [<x> Delete the « Any of » group]",
    ],
    ["one clause less", { any: [{ iter: { gte: 5 } }], verdict: { eq: "" } }, "iter ≥ 5 and verdict = "],
    ["the last one takes the group away", { verdict: { eq: "" } }, "verdict = "],
    ["a group again", { verdict: { eq: "" }, any: [{ verdict: { eq: "" } }] }, "verdict =  and verdict = "],
    ["deleted whole", { verdict: { eq: "" } }, "verdict = "],
  ]);
});

it("keeps as it is written what it cannot edit", async () => {
  const seen: unknown[] = [];
  for (const clause of [
    { x: { between: [1, 2] }, any: [{ a: { eq: 1 }, b: { eq: 2 } }, { iter: { gte: 5 } }] },
    { verdict: "PASS" },
    { any: { verdict: { eq: "PASS" } } },
    "verdict == PASS",
  ]) {
    await openEditor({ p: doc(when(clause as object)) });
    await select(0);
    seen.push(conditions());
    if (screen.queryByTestId("any-group")) await type("value-input", "7");
    else if (screen.queryByTestId("add-condition")) await click("add-condition");
    seen.push(first().when);
    const kept = screen.queryAllByTestId("delete-kept-condition");
    if (kept.length) {
      await click(kept[0]);
      seen.push(["deleted", first().when]);
    }
    await stopEditor();
    startEditor();
  }
  expect(seen).toEqual([
    [
      "Output Field Op Value",
      `x: {"between":[1,2]} [<x> Delete condition]`,
      "Any of [<x> Delete the « Any of » group]",
      `{"a":{"eq":1},"b":{"eq":2}} [<x> Delete condition]`,
      "[verdict <chevron-down>] [iter <chevron-down>] [≥ <chevron-down>] {Value: 5} [<x> Delete condition]",
      "[<plus>Add clause]",
      "[<plus>Add condition]",
    ],
    { x: { between: [1, 2] }, any: [{ a: { eq: 1 }, b: { eq: 2 } }, { iter: { gte: 7 } }] },
    ["deleted", { any: [{ a: { eq: 1 }, b: { eq: 2 } }, { iter: { gte: 7 } }] }],
    [`verdict: "PASS" [<x> Delete condition]`, "[<plus>Add condition] [<list-plus>Add « Any of »]"],
    { verdict: "PASS", blocking: { eq: true } },
    ["deleted", { blocking: { eq: true } }],
    [`any: {"verdict":{"eq":"PASS"}} [<x> Delete condition]`, "[<plus>Add condition]"],
    { any: { verdict: { eq: "PASS" } }, verdict: { eq: "" } },
    ["deleted", { verdict: { eq: "" } }],
    [`"verdict == PASS"`],
    "verdict == PASS",
  ]);
});

it("fires when no other wire does, in place of a condition", async () => {
  await open(when({ verdict: { eq: "FAIL" } }));
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect(), filed()]));
  await step("else", click("else-toggle"));
  await step("no longer", click("else-toggle"));
  await stopEditor();
  startEditor();
  await openEditor({ q: doc(to({ else: true, when: { verdict: { eq: "FAIL" } } as never })) });
  await select(0);
  seen.push(pane()!.filter((l) => /Conditions|Else|Fires|verdict/.test(l)));
  expect(seen).toEqual([
    [
      "else",
      `- rev.verdict>impl.review {"when":{"verdict":{"eq":"FAIL"}}}`,
      `+ rev.verdict>impl.review {"else":true}`,
      "in the pane",
      "- [open <chevron-down> Conditions 1]",
      "- [ Default branch: fires only when no sibling edge matched]‹Default branch: fires only when no sibling edge matched›",
      "- Output Field Op Value",
      "- [verdict <chevron-down> =Output]‹verdict›‹Reads the frontmatter of verdict› [verdict <chevron-down> =Field]‹verdict› [= <chevron-down> =Operator]‹=› [FAIL <chevron-down> =Value]‹FAIL› [<x> Delete condition]",
      "- [<plus>Add condition] [<list-plus>Add « Any of »]‹A group of conditions of which one is enough›",
      "+ [open <chevron-down> Conditions]",
      "+ [on Default branch: fires only when no sibling edge matched]‹Default branch: fires only when no sibling edge matched›",
      "+ Fires when no sibling edge matched‹A default edge carries no condition: turn Else off to author a when: predicate›",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" }, else: true },
    ],
    [
      "no longer",
      `- rev.verdict>impl.review {"else":true}`,
      `+ rev.verdict>impl.review {"else":false}`,
      "in the pane",
      "- [open <chevron-down> Conditions]",
      "- [on Default branch: fires only when no sibling edge matched]‹Default branch: fires only when no sibling edge matched›",
      "- Fires when no sibling edge matched‹A default edge carries no condition: turn Else off to author a when: predicate›",
      "+ [open <chevron-down> Conditions 0]",
      "+ [ Default branch: fires only when no sibling edge matched]‹Default branch: fires only when no sibling edge matched›",
      "+ status! <infinity> Always",
      "+ ‹No condition: this edge always fires›",
      "+ [<plus>Add condition] [<list-plus>Add « Any of »]‹A group of conditions of which one is enough›",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" } },
    ],
    [
      "<arrow-right> Reviewer‹Reviewer› .verdict <arrow-right> Implementer‹Implementer›",
      "Reviewer.verdict → Implementer.review‹Reviewer.verdict → Implementer.review›",
      "{on } verdict <lock>‹An edge always carries at least one output›",
      "[open <chevron-down> Conditions]",
      "Else‹Default branch: fires only when no sibling edge matched›",
      "Fires when no sibling edge matched‹A default edge carries no condition: turn Else off to author a when: predicate›",
    ],
  ]);
});

it("says how the wire goes and how it is drawn", async () => {
  await openEditor({ p: doc(to({ mode: "manual", waypoints: [{ x: 10, y: 20 }, { x: 10, y: 80 }] }), to({ mode: "manual", waypoints: [{ x: 1, y: 2 }] }, "impl.diff>rev.task")) });
  await select(0);
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect(), filed()]));
  await step("the route left to the page", click("reroute-auto"));
  await step("without its labels", click("toggle-output-labels"));
  await step("with them, by choice", click("toggle-output-labels"));
  await step("under the cards", click("toggle-under-nodes"));
  await step("over them again", click("toggle-under-nodes"));
  // One output declared: no label unless asked.
  await select(1);
  seen.push(pane()!.slice(-12));
  await step("one output, with its label", click("toggle-output-labels"));
  expect(seen).toEqual([
    [
      "the route left to the page",
      `- rev.verdict>impl.review {"mode":"manual","waypoints":[{"x":10,"y":20},{"x":10,"y":80}]}`,
      `+ rev.verdict>impl.review {"mode":"auto"}`,
      "in the pane",
      "- Route‹Persisted waypoints: the route survives node moves›",
      "- Manually pinned · 2 waypoints [<refresh-cw> Re-route automatically]",
      "+ Route‹Right-angle route on the wiring grid, recomputed on every node move›",
      "+ Automatic",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" } },
    ],
    [
      "without its labels",
      `- rev.verdict>impl.review {"mode":"auto"}`,
      `+ rev.verdict>impl.review {"mode":"auto","show_output_labels":false}`,
      "in the pane",
      "- [on Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base› · default",
      "+ [ Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base›",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" }, show_output_labels: false },
    ],
    [
      "with them, by choice",
      `- rev.verdict>impl.review {"mode":"auto","show_output_labels":false}`,
      `+ rev.verdict>impl.review {"mode":"auto","show_output_labels":true}`,
      "in the pane",
      "- [ Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base›",
      "+ [on Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base›",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" }, show_output_labels: true },
    ],
    [
      "under the cards",
      `- rev.verdict>impl.review {"mode":"auto","show_output_labels":true}`,
      `+ rev.verdict>impl.review {"below_nodes":true,"mode":"auto","show_output_labels":true}`,
      "in the pane",
      "- [ Draw under nodes: edges draw above nodes by default]‹Draw under nodes: edges draw above nodes by default›",
      "+ [on Draw under nodes: edges draw above nodes by default]‹Draw under nodes: edges draw above nodes by default›",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" }, show_output_labels: true, below_nodes: true },
    ],
    [
      "over them again",
      `- rev.verdict>impl.review {"below_nodes":true,"mode":"auto","show_output_labels":true}`,
      `+ rev.verdict>impl.review {"below_nodes":false,"mode":"auto","show_output_labels":true}`,
      "in the pane",
      "- [on Draw under nodes: edges draw above nodes by default]‹Draw under nodes: edges draw above nodes by default›",
      "+ [ Draw under nodes: edges draw above nodes by default]‹Draw under nodes: edges draw above nodes by default›",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" }, show_output_labels: true },
    ],
    [
      "[<plus>Add condition] [<list-plus>Add « Any of »]‹A group of conditions of which one is enough›",
      "[open <chevron-down> Routing]",
      "Route‹Persisted waypoints: the route survives node moves›",
      "Manually pinned · 1 waypoint [<refresh-cw> Re-route automatically]",
      "[open <chevron-down> Display] (Layout only) <layout-template>‹Layout only: saved in the file, ignored by the semantic diff›",
      "Labels‹Output labels: the name of each carried output near the arrow's base›",
      "[ Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base› · default",
      "Under nodes‹Draw under nodes: edges draw above nodes by default›",
      "[ Draw under nodes: edges draw above nodes by default]‹Draw under nodes: edges draw above nodes by default›",
      "[open <chevron-down> Runtime]",
      "status! <activity> No run yet",
      "‹Shown here while a run evaluates this edge, never on the canvas›",
    ],
    [
      "one output, with its label",
      `- impl.diff>rev.task {"mode":"manual","waypoints":[{"x":1,"y":2}]}`,
      `+ impl.diff>rev.task {"mode":"manual","show_output_labels":true,"waypoints":[{"x":1,"y":2}]}`,
      "in the pane",
      "- [ Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base› · default",
      "+ [on Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base›",
      { source: { node: "rev", port: "verdict" }, target: { node: "impl", port: "review" }, show_output_labels: true },
    ],
  ]);
});

it("says on a Run whether the wire fired, and is only read while the Run is followed", async () => {
  // The value of the variable, not its name (CORE-624).
  const p = doc(when({ verdict: { eq: "FAIL" }, iter: { lt: "$max" } }));
  const page = await openEditor({}, { runs: { r1: { pipeline: p, prompts: {}, run: {} } }, run: runOf({ rev: ran("running") }) });
  await select(0);
  const seen: unknown[] = [pane()!.slice(-6), at("inspector-locked").matches(":disabled")];
  await page.run(runOf({ rev: ran("completed"), impl: ran("running") }));
  seen.push(effect());
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  seen.push(at("inspector-locked").matches(":disabled"));
  expect(seen).toEqual([
    [
      "[on Output labels: the name of each carried output near the arrow's base]‹Output labels: the name of each carried output near the arrow's base› · default",
      "Under nodes‹Draw under nodes: edges draw above nodes by default›",
      "[ Draw under nodes: edges draw above nodes by default]‹Draw under nodes: edges draw above nodes by default›",
      "[open <chevron-down> Runtime]",
      "status! <activity> No run yet",
      "‹Shown here while a run evaluates this edge, never on the canvas›",
    ],
    true,
    [
      "in the pane",
      "- status! <activity> No run yet",
      "- ‹Shown here while a run evaluates this edge, never on the canvas›",
      "+ Fired‹Fired› fired‹fired›",
      "+ Last value‹Last value› verdict = FAIL and iter < 5‹verdict = FAIL and iter < 5›",
      "+ Evaluated‹Evaluated› <repeat> 1‹Iteration› · 09:58:00 AM",
    ],
    false,
  ]);
});
