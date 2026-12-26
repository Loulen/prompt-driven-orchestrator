import { expect, it } from "vitest";
import type { EditorNodeDef, EditorPipelineDef } from "../pipeline/model/pipeline";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { RunState } from "../shared/generated/RunState";
import { box, faults, line, poly } from "../test/polyline";
import { table } from "../test/table";
import { autoEdgeRoute } from "./edgeAutoRoute";
import {
  clampOperator, declaredValueType, edgeConditionFields, isBoolField, isConditionHeld, nextFreeCondition, operatorsForField,
} from "./edgeFields";
import {
  conditionPillPlacement, conditionPillRect, conditionPillSpot, departureHeading, midpointAxis, outputLabelPlacement, outputLabelSlots,
  resolveOutputLabels, segmentAxis,
} from "./edgeLabels";
import {
  canonicalizeCarriedPorts, carriedPorts, carries, declaredOutputs, defaultConditionPort, emergentInputs, inDeclarationOrder,
  missingCarriedPorts, outputRenameImpact, primaryPort, withCarriedPorts,
} from "./edgePorts";
import { deriveEdgeTrigger } from "./edgeTrigger";
import {
  conditionKey, decodeWhen, encodeWhen, fieldKey, inShownOrder, OPERATORS, renameWhenPorts, requalifyWhen, splitFieldKey,
  type ConditionRow, type Operator, type WhenModel,
} from "./whenClause";

const node = (id: string, type: EditorNodeDef["type"], outputs: EditorNodeDef["outputs"] = [], name = id): EditorNodeDef => ({
  id, name, type, inputs: [], outputs, interactive: false,
});
const wire = (from: string, to: string, extra: Partial<EdgeDef> = {}): EdgeDef => {
  const [[source, ports], [target, port]] = [from, to].map((end) => end.split("."));
  const carried = ports.split("+");
  return { source: carried.length > 1 ? { node: source, ports: carried } : { node: source, port: ports }, target: { node: target, port }, ...extra };
};
const pipeline: EditorPipelineDef = {
  name: "p", version: "1.0",
  variables: { threshold: { type: "int", default: 5 }, branch: { type: "string", default: null }, blank: { type: "string", default: "" }, tags: { type: "list", default: ["a"] }, lang: { type: "string", default: "fr" } },
  nodes: [
    {
      ...node("reviewer", "agent", [
        { name: "verdict", frontmatter: { verdict: { type: "enum", allowed: ["PASS", "FAIL"] }, blocking: { type: "bool" }, notes: { type: "string", allowed: [] } } },
        { name: "spec", frontmatter: { score: { type: "float" } } },
        { name: "plain" },
      ]),
      live_artifacts: [{ name: "preview" }],
    },
    node("builder", "agent", [], "Builder"), node("checker", "script", [], ""), node("end", "end"),
  ],
  edges: [
    wire("reviewer.spec", "builder.spec"), wire("reviewer.spec+verdict", "checker.spec"), wire("reviewer.spec", "end.spec"),
    wire("reviewer.spec", "builder.other"), wire("reviewer.spec+plain", "builder.spec"), wire("reviewer.draft+spec", "builder.draft"),
  ],
};

it("the outputs an edge carries: read from both shapes, written back in the one that fits, named on the other side", () => {
  const [one, two] = [wire("a.out", "b.review").source, wire("a.out+spec", "b.out").source];
  expect([one, two, { node: "a" }, { node: "a", ports: [] }, { node: "a", port: "out", ports: ["x", "y"] }].map((s) => [carriedPorts(s), primaryPort(s)])).toEqual([
    [["out"], "out"], [["out", "spec"], "out"], [[], ""], [[], ""], [["x", "y"], "x"],
  ]);
  expect([carries(two, "spec"), carries(two, "x"), carries(one, "spec")]).toEqual([true, false, false]);
  expect(withCarriedPorts(two, ["spec"])).toEqual({ node: "a", port: "spec" });
  expect(withCarriedPorts(one, ["out", "spec"])).toEqual({ node: "a", ports: ["out", "spec"] });
  expect(withCarriedPorts(two, [])).toBe(two);
  expect([["spec", "out"], ["spec", "design"], []].map(defaultConditionPort)).toEqual(["out", "spec", ""]);
  expect([wire("a.out", "b.review"), wire("a.out+spec", "b.out")].map(emergentInputs)).toEqual([
    [{ port: "out", input: "review" }],
    [{ port: "out", input: "out" }, { port: "spec", input: "spec" }],
  ]);
  // A live artifact is no output, a port gone from the node stays, last.
  expect(declaredOutputs(pipeline, pipeline.edges[0])).toEqual(["verdict", "spec", "plain"]);
  expect(declaredOutputs(pipeline, wire("ghost.x", "builder.x"))).toEqual([]);
  expect(inDeclarationOrder(["gone", "plain", "verdict"], ["verdict", "spec", "plain"])).toEqual(["verdict", "plain", "gone"]);
  expect(pipeline.edges.map((edge) => missingCarriedPorts(pipeline, edge))).toEqual([[], [], [], [], [], ["draft"]]);
  expect(missingCarriedPorts(pipeline, wire("ghost.x", "builder.x"))).toEqual([]);

  // Renaming an output renames the inputs that took its name: each node once, not End, not an input named otherwise.
  table(
    {
      "carried by six edges": ["spec", { edges: 6, inputsOf: ["Builder", "checker"] }],
      "carried, no input of its name": ["verdict", { edges: 1, inputsOf: [] }],
      "carried by none": ["nothing", { edges: 0, inputsOf: [] }],
    },
    (port) => outputRenameImpact(pipeline, "reviewer", port),
  );
  expect(outputRenameImpact(pipeline, "builder", "spec")).toEqual({ edges: 0, inputsOf: [] });

  // For a comparison the carried outputs are a set; nothing else moves.
  const file = () => ({ name: "p", edges: [{ source: two, target: {} }, { source: { node: "a", ports: ["spec", "out"] }, else: true }, { source: one }, {}] });
  expect(canonicalizeCarriedPorts(file())).toEqual({ name: "p", edges: [{ source: two, target: {} }, { source: two, else: true }, { source: one }, {}] });
  expect(canonicalizeCarriedPorts({ name: "p" })).toEqual({ name: "p" });
});

it("the fields a condition can read, the operators and the type each takes, and the first pair left free", () => {
  const loop = { name: "iter", decl: null, isIter: true, group: "Loop", hint: "int · loop iteration" };
  const variables = [["$threshold", "int · default 5"], ["$branch", "string"], ["$blank", "string"], ["$tags", 'list · default ["a"]'], ["$lang", "string · default fr"]].map(
    ([name, hint]) => ({ name, decl: null, group: "Pipeline variables", hint }),
  );
  const score = { name: "score", decl: { type: "float" }, group: "Output · spec", hint: "float" };
  const fields = edgeConditionFields(pipeline, wire("reviewer.verdict+spec", "builder.x"));
  expect(fields).toEqual([
    { name: "verdict", decl: { type: "enum", allowed: ["PASS", "FAIL"] }, group: "Output · verdict", hint: "enum · PASS | FAIL" },
    { name: "blocking", decl: { type: "bool" }, group: "Output · verdict", hint: "bool" },
    { name: "notes", decl: { type: "string", allowed: [] }, group: "Output · verdict", hint: "string" },
    loop, ...variables,
  ]);
  expect(edgeConditionFields(pipeline, wire("reviewer.verdict+spec", "builder.x"), "spec")).toEqual([score, loop, ...variables]);
  expect(edgeConditionFields(pipeline, wire("reviewer.plain", "builder.x"))).toEqual([loop, ...variables]);
  expect(edgeConditionFields(pipeline, wire("ghost.x", "builder.x"))).toEqual([loop, ...variables]);

  const all = [...fields, score, { ...score, name: "count", decl: { type: "int" } }];
  table(
    {
      blocking: ["blocking", [["eq", "neq"], "bool"]], verdict: ["verdict", [OPERATORS, "string"]], notes: ["notes", [OPERATORS, "string"]],
      score: ["score", [OPERATORS, undefined]], count: ["count", [OPERATORS, undefined]], iter: ["iter", [OPERATORS, undefined]],
      "$threshold": ["$threshold", [OPERATORS, undefined]], "a field nobody declares": ["gone", [OPERATORS, undefined]],
    },
    (name) => {
      expect(isBoolField(all, name)).toBe(name === "blocking");
      return [operatorsForField(all, name), declaredValueType(all, name)];
    },
  );
  expect((["gte", "in", "neq", "eq"] as const).map((op) => clampOperator(all, "blocking", op))).toEqual(["eq", "eq", "neq", "eq"]);
  expect(clampOperator(all, "iter", "gte")).toBe("gte");
  expect(OPERATORS).toEqual(["eq", "neq", "lt", "lte", "gt", "gte", "in", "not_in"]);

  const few = [fields[0], fields[1], loop];
  const row = (field: string, op: Operator = "eq", port = "out") => ({ port, field, op, value: "x" });
  const every = few.flatMap((f) => operatorsForField(few, f.name).map((op) => row(f.name, op)));
  table<ConditionRow[], object | null>(
    {
      "no row yet": [[], { field: "verdict", op: "eq" }],
      "the first is held": [[row("verdict")], { field: "blocking", op: "eq" }],
      "held for another output": [[row("verdict", "eq", "spec")], { field: "verdict", op: "eq" }],
      "a loop counter is held for all of them": [[row("verdict"), row("blocking"), row("iter", "eq", "spec")], { field: "verdict", op: "neq" }],
      "a flag has no order": [[...every.filter((r) => ["eq", "neq"].includes(r.op)), row("verdict", "lt")], { field: "iter", op: "lt" }],
      "all of them": [every, null],
    },
    (rows) => nextFreeCondition(rows, "out", few),
  );
  expect(nextFreeCondition([], "out", [])).toEqual({ field: "iter", op: "eq" });
  expect(isConditionHeld([row("$x", "eq", "spec")], { port: "out", field: "$x", op: "eq" })).toBe(true);
});

// The rows of a clause as the panel shows them: « port.field op value:type », a kept member as it is.
const shown = (r: ConditionRow) => `${r.port}/${r.field} ${r.op} ${r.value}${r.valueType ? `:${r.valueType}` : ""}`;
const read = (when: unknown, ports: string[]) => {
  const { rows, any, kept } = decodeWhen(when, ports);
  return [rows.map(shown), any && any.map((m) => ("row" in m ? shown(m.row) : m)), kept];
};

it("a condition clause opens as rows and goes back as it was written, whatever the panel cannot edit", () => {
  const [one, two] = [["out"], ["out", "design"]];
  table<[unknown, string[]], unknown>(
    {
      "no clause": [[null, one], [[], null, {}]],
      "an empty one": [[{}, one], [[], null, {}]],
      "text, a flag, a list": [
        [{ verdict: { eq: "FAIL" }, blocking: { neq: false }, tag: { in: ["a", 2] } }, one],
        [["out/verdict eq FAIL", "out/blocking neq false:bool", "out/tag in a, 2"], null, {}],
      ],
      "a text that reads as a number, an empty one": [[{ code: { eq: "42" }, blank: { eq: " " } }, one], [["out/code eq 42:string", "out/blank eq  "], null, {}]],
      "the output is in the key": [[{ "design.ready": { eq: true }, verdict: { eq: "A" } }, two], [["design/ready eq true:bool", "out/verdict eq A"], null, {}]],
      "a dot that names no output": [[{ "meta.score": { gte: 3 }, ".x": { eq: 1 } }, two], [["out/meta.score gte 3", "out/.x eq 1"], null, {}]],
      "either of": [
        [{ any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }, { a: { eq: 1 }, b: { eq: 2 } }, { d: { eq: 1, neq: 2 } }, { any: { eq: 1 } }, { e: "text" }, "raw", null] }, one],
        [
          [],
          [
            "out/Verdict eq Pass", "out/iter gte 5", { kept: { a: { eq: 1 }, b: { eq: 2 } } }, { kept: { d: { eq: 1, neq: 2 } } }, { kept: { any: { eq: 1 } } },
            { kept: { e: "text" } }, { kept: "raw" }, { kept: null },
          ],
          {},
        ],
      ],
      "what no row can hold": [
        [{ x: { eq: 1, between: [1, 2] }, y: { eq: { nested: 1 } }, z: 5, any: "text", t: { in: "a,b" }, s: { in: ["a", true] }, v: { eq: [1] } }, one],
        [["out/x eq 1"], null, { x: { between: [1, 2] }, y: { eq: { nested: 1 } }, z: 5, any: "text", t: { in: "a,b" }, s: { in: ["a", true] }, v: { eq: [1] } }],
      ],
    },
    ([when, ports]) => read(when, ports),
  );

  expect([null, "iter >= max"].map((when) => decodeWhen(when, one))).toEqual([{ rows: [], any: null, kept: {}, source: null }, { rows: [], any: null, kept: {}, source: null, opaque: "iter >= max" }]);

  // Not one byte moves when nothing was edited, on one output or on two.
  const clauses: unknown[] = [
    { Verdict: { eq: "Pass" }, any: [{ iter: { gte: 5 } }], Decision: { neq: "No" } },
    { any: [] }, { any: "not a list" }, { any: [{ a: { eq: 1 }, b: { eq: 2 } }, { any: [{ c: { eq: 3 } }] }, { d: { eq: 1, neq: 2 } }, { e: { near: 1 } }, "raw", null] },
    { x: { eq: { nested: true } }, y: { between: [1, 2] }, z: 5, w: { eq: null } },
    { v: { eq: [1, 2] }, u: { in: "a,b" }, t: { in: ["a", 2] }, s: { not_in: [true] } },
    { flag: { eq: true }, code: { eq: "42" }, ratio: { neq: "0.5" }, text: { eq: "true" }, n: { lt: 1.5 }, m: { gt: -3 } },
    { iter: { gte: 2, lt: 9 }, "design.verdict": { neq: "FAIL" } },
    "iter >= max", ["a"],
  ];
  for (const when of clauses) {
    for (const ports of [one, two]) expect(JSON.stringify(encodeWhen(decodeWhen(when, ports), ports))).toBe(JSON.stringify(when));
  }
  // A list too, whatever the text it is shown with, in a row or in a group (CORE-698).
  for (const list of [["PASS", "FAIL"], [3, 4], [], ["3", "4"], ["a, b"], [""], ["a", 2], ["$max", 3], ["[1]"], [" a"]]) {
    for (const op of ["in", "not_in"]) {
      const when = { b: { [op]: list, eq: "x" }, any: [{ iter: { [op]: list } }], a: { [op]: list } };
      expect(JSON.stringify(encodeWhen(decodeWhen(when, one), one))).toBe(JSON.stringify(when));
    }
  }
  expect([null, undefined, {}].map((when) => encodeWhen(decodeWhen(when, one), one))).toEqual([null, null, null]);

  // What a gesture on one row writes.
  const edit = (when: unknown, ports: string[], change: (model: WhenModel) => Partial<WhenModel>) => {
    const model = decodeWhen(when, ports);
    return encodeWhen({ ...model, ...change(model) }, ports);
  };
  const add = (...rows: ConditionRow[]) => (model: WhenModel) => ({ rows: [...model.rows, ...rows] });
  const row = (key: string, op: Operator, value: string, valueType?: ConditionRow["valueType"]): ConditionRow => {
    const [port, field] = key.split("/");
    return { port, field, op, value, valueType };
  };
  table(
    {
      "a number, a text, flags": [
        edit(null, one, add(row("out/iter", "gte", "3"), row("out/label", "eq", "true"), row("out/ok", "eq", "true", "bool"), row("out/ko", "eq", "false", "bool"))),
        { iter: { gte: 3 }, label: { eq: "true" }, ok: { eq: true }, ko: { eq: false } },
      ],
      "a text that reads as a number": [edit(null, one, add(row("out/code", "eq", "42", "string"), row("out/x", "eq", ""))), { code: { eq: "42" }, x: { eq: "" } }],
      "a list typed or pasted": [
        edit(null, one, add(row("out/a", "in", "PASS, FAIL,"), row("out/b", "not_in", '["x",2]'), row("out/c", "in", "{}"))),
        { a: { in: ["PASS", "FAIL"] }, b: { not_in: ["x", 2] }, c: { in: ["{}"] } },
      ],
      "on two outputs each names its own, the loop and the variables none": [
        edit(null, two, add(row("out/ready", "eq", "a"), row("design/ready", "eq", "b"), row("design/iter", "gte", "3"), row("design/$x", "lt", "5"), row("/lost", "eq", "c"))),
        { "out.ready": { eq: "a" }, "design.ready": { eq: "b" }, iter: { gte: 3 }, $x: { lt: 5 }, lost: { eq: "c" } },
      ],
      "beside a group": [
        edit({ any: [{ iter: { gte: 5 } }] }, one, add(row("out/Decision", "eq", "Shipped"))),
        { any: [{ iter: { gte: 5 } }], Decision: { eq: "Shipped" } },
      ],
      "inside a group": [
        edit({ Verdict: { eq: "Pass" }, any: [{ iter: { gte: 5 } }, { a: { eq: 1 }, b: { eq: 2 } }] }, one, ({ any }) => ({
          any: any!.map((m) => ("row" in m ? { row: { ...m.row, value: "3" } } : m)),
        })),
        { Verdict: { eq: "Pass" }, any: [{ iter: { gte: 3 } }, { a: { eq: 1 }, b: { eq: 2 } }] },
      ],
      "the group removed": [edit({ Verdict: { eq: "Pass" }, any: [{ iter: { gte: 5 } }] }, one, () => ({ any: null })), { Verdict: { eq: "Pass" } }],
      "the last thing removed": [edit({ any: [{ iter: { gte: 5 } }] }, one, () => ({ any: null })), null],
      "a row that reads another field": [edit({ "out.verdict": { eq: "FAIL" } }, two, ({ rows }) => ({ rows: [{ ...rows[0], field: "ready" }] })), { "out.ready": { eq: "FAIL" } }],
      "beside an operator the panel does not know": [
        edit({ x: { eq: 1, between: [1, 2] } }, one, ({ rows }) => ({ rows: [{ ...rows[0], value: "4" }] })), { x: { eq: 4, between: [1, 2] } },
      ],
      "on a key that holds no map": [edit({ Verdict: "Pass" }, one, add(row("out/Verdict", "eq", "Fail"))), { Verdict: "Pass" }],
      "a bare key names its output once its row moves, not its neighbour's": [
        edit({ verdict: { eq: "FAIL" }, any: [{ ready: { eq: true } }] }, two, ({ rows }) => ({ rows: [{ ...rows[0], port: "design" }] })),
        { "design.verdict": { eq: "FAIL" }, any: [{ ready: { eq: true } }] },
      ],
    },
    (when) => when,
  );

  // The rows keep the order they were added in; the clause groups them by field.
  const added = [row("out/verdict", "eq", "1"), row("out/iter", "gte", "1"), row("out/verdict", "neq", "1")];
  const grouped = decodeWhen(encodeWhen({ rows: added, any: null, kept: {}, source: null }, one), one).rows;
  expect(grouped.map(shown)).toEqual(["out/verdict eq 1", "out/verdict neq 1", "out/iter gte 1"]);
  expect(inShownOrder(grouped, added.map(conditionKey)).map(shown)).toEqual(added.map(shown));
  expect(inShownOrder(added, [conditionKey(added[2]), "gone"]).map(shown)).toEqual([added[2], added[0], added[1]].map(shown));
});

it("a condition follows its output when the edge gains, loses or renames one", () => {
  const [one, two] = [["out"], ["out", "design"]];
  const same = { "design.ready": { eq: true } };
  table<unknown, unknown>(
    {
      "a second output: every key names its own": [
        requalifyWhen({ verdict: { eq: "FAIL" }, iter: { gte: 1 }, any: [{ ok: { eq: 1 } }, { iter: { gte: 3 } }, "raw", {}] }, one, two),
        { "out.verdict": { eq: "FAIL" }, iter: { gte: 1 }, any: [{ "out.ok": { eq: 1 } }, { iter: { gte: 3 } }, "raw", {}] },
      ],
      "back to one: none does": [requalifyWhen({ "out.verdict": { eq: "FAIL" }, $x: { eq: 1 } }, two, one), { verdict: { eq: "FAIL" }, $x: { eq: 1 } }],
      "its output is gone: the main one": [
        requalifyWhen({ ...same, any: [same] }, two, ["spec", "out"]), { "out.ready": { eq: true }, any: [{ "out.ready": { eq: true } }] },
      ],
      "a rename, in a group too": [
        renameWhenPorts({ ...same, "out.x": { eq: 1 }, any: [same, "raw", {}] }, two, new Map([["design", "plan"]])),
        { "plan.ready": { eq: true }, "out.x": { eq: 1 }, any: [{ "plan.ready": { eq: true } }, "raw", {}] },
      ],
      "a rename of the only output": [renameWhenPorts({ verdict: { eq: "FAIL" } }, one, new Map([["out", "result"]])), { verdict: { eq: "FAIL" } }],
      "a group that is no list": [requalifyWhen({ any: "text" }, one, two), { any: "text" }],
      "no clause": [[requalifyWhen(null, one, two), requalifyWhen({}, one, two), renameWhenPorts(null, one, new Map()), renameWhenPorts({}, one, new Map())], [null, null, null, null]],
      "not a map: as written": [[requalifyWhen("iter >= max", one, two), renameWhenPorts("iter >= max", one, new Map([["out", "b"]]))], ["iter >= max", "iter >= max"]],
    },
    (when) => when,
  );
  expect(renameWhenPorts(same, two, new Map())).toBe(same);
  expect(splitFieldKey("design.ready", two)).toEqual({ port: "design", field: "ready" });
  expect(fieldKey({ port: "design", field: "any", op: "eq", value: "" }, two)).toBe("any");
});

it("the panel says whether an edge fired once its source is done, with the clause, the time and the lap", () => {
  const edge = wire("reviewer.verdict", "builder.review", { when: { verdict: { eq: "FAIL" } } });
  const state = (reviewer: string | null, builder: string | null, extra: Partial<RunState> = {}) =>
    ({
      status: "running", edges: [],
      nodes: Object.fromEntries(Object.entries({ reviewer, builder }).filter(([, s]) => s).map(([id, status]) => [id, { status, iter: 2, completed_at: `${id} done` }])),
      ...extra,
    }) as unknown as RunState;
  const fired = (yes: boolean, condition: string | null = "verdict = FAIL") => ({ fired: yes, condition, evaluated_at: "reviewer done", iter: 2 });
  const ran = (over: object) => ({ edges: [{ source_node: "reviewer", source_port: "verdict", target_node: "builder", target_port: "review", when_clause: { verdict: { eq: "PASS" } }, ...over }] }) as never;
  const end = (ports: [string, string, string | null][], status = "running") =>
    state("completed", null, { status, end_node: { id: "end", ports: ports.map(([port_name, s, fired_at]) => ({ port_name, status: s, reason: null, fired_at })) } } as never);
  const toEnd = wire("reviewer.verdict", "end.result");
  table<[RunState | null, EdgeDef], object | null>(
    {
      "no run": [[null, edge], null],
      "its source did not run": [[state(null, "running"), edge], null],
      "its source is running": [[state("running", "pending"), edge], null],
      "its target runs": [[state("completed", "running"), edge], fired(true)],
      "its target waits": [[state("completed", "pending"), edge], fired(false)],
      "its target is not in the run": [[state("completed", null), edge], fired(false)],
      "the run's own clause wins": [[state("completed", "running", ran({})), edge], fired(true, "verdict = PASS")],
      "another edge's does not": [[state("completed", "running", ran({ target_port: "other" })), edge], fired(true)],
      "nor one from another output": [[state("completed", "running", ran({ source_port: "spec" })), edge], fired(true)],
      "nor one from another node": [[state("completed", "running", ran({ source_node: "other" })), edge], fired(true)],
      "nor one to another node": [[state("completed", "running", ran({ target_node: "other" })), edge], fired(true)],
      "a clause written by hand that is no map": [[state("completed", "running"), { ...edge, when: "iter >= max" as never }], fired(true, null)],
      "otherwise": [[state("completed", "running"), { ...edge, when: undefined, else: true }], fired(true, "else")],
      "no condition": [[state("completed", "running"), { ...edge, when: undefined }], fired(true, null)],
      "End received it": [[end([["result", "received", null]]), toEnd], fired(true, null)],
      "End has the time it came": [[end([["result", "fired", "t"]]), toEnd], fired(true, null)],
      "End waits for it, the run over": [[end([["result", "pending", null]], "completed"), toEnd], fired(false, null)],
      "End received another": [[end([["other", "received", "t"]]), toEnd], fired(false, null)],
      "End lists it nowhere, the run is over": [[end([["other", "pending", null]], "completed"), toEnd], fired(true, null)],
      "End received one of the two": [[end([["notes", "received", "t"], ["verdict", "pending", null]]), wire("reviewer.verdict+notes", "end.result")], fired(true, null)],
    },
    ([run, of]) => deriveEdgeTrigger(run, of),
  );
  // On a Run, the condition reads the variable an operand names (CORE-624).
  const bounded = [state("completed", "running"), { ...edge, when: { iter: { gte: "$max_iter" } } }] as const;
  expect([deriveEdgeTrigger(...bounded, (value) => (value === "$max_iter" ? 5 : value)), deriveEdgeTrigger(...bounded)]).toEqual([
    fired(true, "iter ≥ 5"),
    fired(true, "iter ≥ $max_iter"),
  ]);
});

it("an edge fired when it asked its target for a lap: not on a branch the Run pruned, nor on one that goes back to a node that ran before", () => {
  const edge = wire("reviewer.verdict", "builder.review");
  const at = (minute: number | null) => (minute === null ? null : `2026-12-25T10:0${minute}:00.000Z`);
  type Laps = [began: number | null, ended: number | null][];
  /** A node as the daemon says it: a row per lap that began or ended, the node's own start and lap being the last one's. */
  const ran = (status: string, laps: Laps, over: object = {}) => ({
    status, iter: laps.length, started_at: at(laps.filter(([began]) => began !== null).at(-1)?.[0] ?? null), completed_at: at(laps.at(-1)?.[1] ?? null),
    iterations: laps.map(([began, ended], i) => ({ iter: i + 1, status: i + 1 < laps.length ? "completed" : status, started_at: at(began), completed_at: at(ended) })), ...over,
  });
  const once = ran("completed", [[2, 3]]);
  const twice = ran("completed", [[2, 3], [6, 7]]);
  table<[reviewer: object, builder: object], boolean>(
    {
      "its branch was not taken": [[once, ran("skipped", [], { iter: 1, pruned: true })], false],
      "skipped by the operator, it was reached": [[once, ran("skipped", [], { iter: 1 })], true],
      "the reviewer passed: the target ran before it": [[once, ran("completed", [[0, 1]])], false],
      "it passed on the second lap, after a refusal": [[twice, ran("completed", [[0, 1], [4, 5]])], false],
      "it refused: the target began again": [[once, ran("running", [[0, 1], [4, null]])], true],
      "in the same millisecond": [[once, ran("running", [[0, 1], [3, null]])], true],
      "the target's next lap waits for a place": [[once, ran("waiting", [[0, 1]], { iter: 2 })], true],
      "the target waits for a place on the lap it had, played again": [[once, ran("waiting", [[0, 1]])], true],
      "its next lap was settled without beginning": [[once, ran("completed", [[0, 1], [null, 4]])], true],
      "the launch of its next lap failed": [[once, ran("interrupted", [[0, 1]], { iter: 2 })], true],
    },
    ([reviewer, builder]) => deriveEdgeTrigger({ status: "running", edges: [], nodes: { reviewer, builder } } as unknown as RunState, edge)!.fired,
  );
});

it("an edge's output names sit out of its card, on alternate sides, each edge after the others that leave from there", () => {
  const places = (axis: "horizontal" | "vertical", dir: 1 | -1) =>
    [0, 1, 2, 3].map((i) => Object.values(outputLabelPlacement(i, axis, dir)).join(" "));
  expect({ right: places("horizontal", 1), left: places("horizontal", -1), down: places("vertical", 1), up: places("vertical", -1) }).toEqual({
    right: ["9 -20 start", "9 20 start", "9 -35 start", "9 35 start"],
    left: ["-9 -20 end", "-9 20 end", "-9 -35 end", "-9 35 end"],
    down: ["-20 26 end", "20 26 start", "-20 41 end", "20 41 start"],
    up: ["-20 -26 end", "20 -26 start", "-20 -41 end", "20 -41 start"],
  });
  table(
    {
      "one output": [[undefined, 1], false], "none": [[null, 0], false], "two": [[undefined, 2], true], "two, unset": [[null, 2], true],
      "two, turned off": [[false, 3], false], "one, turned on": [[true, 1], true],
    } as const,
    ([chosen, count]) => resolveOutputLabels(chosen, count),
  );
  table(
    {
      "the bottom, whatever the first run": [["bottom", "0,0 26,0 26,120"], "vertical 1"],
      top: [["top", ""], "vertical -1"], right: [["right", ""], "horizontal 1"], left: [["left", ""], "horizontal -1"],
      "unknown, up": [[undefined, "0,0 0,-40"], "vertical -1"], "unknown, back": [[null, "40,0 0,0"], "horizontal -1"],
      "one point": [[undefined, "7,7"], "horizontal 1"], "no point": [[undefined, ""], "horizontal 1"], "no length": [[undefined, "7,7 7,7"], "horizontal 1"],
    } as const,
    ([side, route]) => Object.values(departureHeading(side, poly(route))).join(" "),
  );
  const leaving = (text: string) => outputLabelSlots(text.split(" ").map((t) => ({ departure: t.split(":")[0], labelCount: Number(t.split(":")[1]) })));
  expect(leaving("designer:2 designer:1 builder:1 designer:0 designer:1")).toEqual([0, 2, 0, 3, 3]);
  expect(["0,0 0.3,9", "5,5 5.2,5", "0,50 60,90"].map((run) => segmentAxis(poly(run)[0], poly(run)[1]))).toEqual(["vertical", null, "horizontal"]);
  // The run of the wire a point is on, whichever way the wire turns; none: horizontal.
  const axisAt = (route: string, ...points: string[]) => points.map((p) => midpointAxis(poly(route), poly(p)[0])[0]).join("");
  expect([axisAt("0,0 100,0 100,100", "50,0", "100,50", "-500,-500"), axisAt("0,100 100,100 100,0", "50,100", "100,50"), axisAt("0,0 0,100 100,100", "0,50", "50,100"), axisAt("100,0 100,100 0,100", "100,50", "50,100")]).toEqual(["hvh", "hv", "vh", "vh"]);
});

it("a condition sits beside its wire, in the free room between the cards, clear of the other conditions", () => {
  const cards = (...at: string[]) => at.map((p) => box(`${p} 208x60`));
  const long = "x".repeat(40);
  const pass = "Verdict = Pass";
  table(
    {
      "nothing beside it": [["0,0", cards("0,200"), pass], "0 ≤220"],
      "between two cards, a margin each side": [["254,15", cards("0,0", "300,0"), long], "254 ≤84"],
      "off-centre: slides into the gap": [["216,15", cards("0,0", "300,0"), long], "254 ≤84"],
      "a short one stays": [["254,15", cards("0,0", "300,0"), "ok"], "254 ≤84"],
      "a short one too close to the left": [["210,15", cards("0,0", "300,0"), "ok"], "223 ≤84"],
      "dropped against a card on its left": [["210,15", cards("0,0"), pass], "259 ≤220"],
      "dropped against a card on its right": [["298,15", cards("300,0"), pass], "249 ≤220"],
      "a card just touching its line": [["210,68", cards("0,0"), pass], "259 ≤220"],
      "a card just above its line": [["210,69", cards("0,0"), pass], "210 ≤220"],
      "no room: a few characters all the same": [["210,15", cards("0,0", "212,0"), pass], "210 ≤40"],
      "a card under it bounds neither side": [["100,15", cards("0,0"), pass], "100 ≤220"],
    } as Record<string, [[string, ReturnType<typeof cards>, string], string]>,
    ([center, around, label]) => {
      const { x, maxWidth } = conditionPillPlacement(poly(center)[0], around, label);
      return `${x} ≤${maxWidth}`;
    },
  );
  const pill = (center: string, label = "Verdict = Fail") => conditionPillRect(poly(center)[0], [], label);
  expect(pill("100,-15", "ok")).toEqual(box("89,-23 22x16"));
  table(
    {
      "above the middle": [["0,0 200,0", [], pass, []], "100,-15 beside 100,0"],
      "left of an upright wire": [["0,0 0,200", [], pass, []], "-15,100 beside 0,100"],
      "another holds that place: below": [["0,0 200,0", [], pass, [pill("100,-15")]], "100,15 beside 100,0"],
      "others close by on every side, not over it": [["0,0 200,0", [], "ok", ["66,-23 22x16", "112,-23 22x16", "89,-40 22x16", "89,-6 22x16"].map(box)], "100,-15 beside 100,0"],
      "both sides are held: further along": [["0,0 400,0", [], "ok", [pill("200,-15"), pill("200,15")]], "120,-15 beside 120,0"],
      "a card above: below": [["0,0 200,0", [box("40,-60 120x50")], pass, []], "100,15 beside 100,0"],
      "cards all around: clear of the conditions at least": [["0,0 200,0", [box("-100,-100 600x200")], pass, [pill("100,-15")]], "100,15 beside 100,0"],
      "nowhere clear: above the middle": [["0,0 200,0", [], pass, [box("-500,-500 1000x1000")]], "100,-15 beside 100,0"],
      "one point": [["7,8", [], pass, []], "7,8 beside 7,8"],
      "no wire": [["", [], pass, []], "0,0 beside 0,0"],
    } as Record<string, [[string, ReturnType<typeof cards>, string, ReturnType<typeof cards>], string]>,
    ([route, around, label, taken]) => {
      const { at, wire: on } = conditionPillSpot(poly(route), around, label, taken);
      return `${line([at])} beside ${line([on])}`;
    },
  );

  // A column in a loop, End below: the condition of the wire that skips « Ship It » stays off the one pinned above it.
  const [implementer, tester, shipIt, end] = ["320,173 208x65", "327,265 208x65", "327,385 208x65", "330,476 55x24"].map(box);
  const column = [implementer, tester, shipIt, end];
  const pinned = conditionPillRect({ x: 399, y: 346 }, column, pass);
  const overlap = (a: typeof end, b: typeof end) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
  expect(
    [20, 30, 40].map((step) => {
      const route = autoEdgeRoute({
        source: { x: 431, y: 330 }, target: { x: 330, y: 488 }, sourceSide: "bottom", targetSide: "left", sourceRect: tester, targetRect: end,
        obstacles: [implementer, shipIt, { ...box("296,140 264x215"), region: true }], step,
      });
      expect(faults(route, { source: tester, target: end, others: [implementer, shipIt] })).toEqual([]);
      const label = "Verdict = minor_changes_left";
      const spot = conditionPillSpot(route, column, label, [pinned]);
      const covers = [pinned, ...column].filter((r) => overlap(conditionPillRect(spot.at, column, label), r));
      return [covers.length, Math.abs(spot.at.x - spot.wire.x) + Math.abs(spot.at.y - spot.wire.y)];
    }),
  ).toEqual([[0, 15], [0, 15], [0, 15]]);
});
