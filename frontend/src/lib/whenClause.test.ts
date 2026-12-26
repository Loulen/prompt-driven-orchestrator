import { describe, it, expect } from "vitest";
import {
  requalifyWhen,
  renameWhenPorts,
  splitFieldKey,
  fieldKey,
  isPortlessField,
  conditionKey,
  inShownOrder,
  decodeWhen,
  encodeWhen,
  OPERATORS,
  type ConditionRow,
  type WhenModel,
} from "./whenClause";
// The rows of a clause, and the clause of rows, through the panel's model.
const whenToRows = (when: unknown, ports: string[] = []) =>
  decodeWhen(when, ports).rows.map(
    (r) => Object.fromEntries(Object.entries(r).filter(([k]) => k !== "sourceKey")) as unknown as ConditionRow,
  );
const rowsToWhen = (rows: ConditionRow[], ports: string[] = []) =>
  encodeWhen({ rows, any: null, kept: {}, source: null }, ports);


// Every row carries the output it reads (#843). On a single-port edge that is
// implicit in the YAML, so the helpers below spell the port list out and expect
// the clause to come back unqualified.
const ONE = ["out"];
const TWO = ["out", "design"];

describe("decodeWhen rows", () => {
  it("returns no rows for an empty clause", () => {
    expect(whenToRows(null, ONE)).toEqual([]);
    expect(whenToRows(undefined, ONE)).toEqual([]);
    expect(whenToRows({}, ONE)).toEqual([]);
  });

  it("flattens a { field: { op: value } } clause into rows", () => {
    expect(whenToRows({ verdict: { eq: "FAIL" } }, ONE)).toEqual([
      { port: "out", field: "verdict", op: "eq", value: "FAIL" },
    ]);
  });

  it("renders a boolean value as the canonical string, typed bool", () => {
    expect(whenToRows({ is_blocking: { eq: true } }, ONE)).toEqual([
      { port: "out", field: "is_blocking", op: "eq", value: "true", valueType: "bool" },
    ]);
  });

  it("renders an in-list value as it is typed", () => {
    expect(whenToRows({ verdict: { in: ["PASS", "APPROVED"] } }, ONE)).toEqual([
      { port: "out", field: "verdict", op: "in", value: "PASS, APPROVED" },
    ]);
  });

  it("reads the output off a qualified key on a multi-port edge (#843)", () => {
    expect(whenToRows({ "design.has_design_work": { eq: true } }, TWO)).toEqual([
      { port: "design", field: "has_design_work", op: "eq", value: "true", valueType: "bool" },
    ]);
  });

  it("points an unqualified key on a multi-port edge at the default output", () => {
    // Hand-written YAML, or a clause authored before a second port was ticked:
    // `out` is carried, so it is the one the daemon reads.
    expect(whenToRows({ verdict: { eq: "FAIL" } }, TWO)).toEqual([
      { port: "out", field: "verdict", op: "eq", value: "FAIL" },
    ]);
  });

  it("leaves a dotted field name alone when its prefix is not a carried port", () => {
    // `meta.score` is ONE field name here: splitting it would invent a port the
    // edge does not carry and rewrite a clause the user never touched.
    expect(whenToRows({ "meta.score": { gte: 3 } }, TWO)).toEqual([
      { port: "out", field: "meta.score", op: "gte", value: "3" },
    ]);
  });
});

describe("encodeWhen rows", () => {
  it("returns null for no rows", () => {
    expect(rowsToWhen([], ONE)).toBeNull();
  });

  it("builds a { field: { op: value } } clause", () => {
    expect(rowsToWhen([{ port: "out", field: "verdict", op: "eq", value: "FAIL" }], ONE)).toEqual({
      verdict: { eq: "FAIL" },
    });
  });

  it("coerces a numeric value to a number", () => {
    expect(rowsToWhen([{ port: "out", field: "iter", op: "gte", value: "3" }], ONE)).toEqual({
      iter: { gte: 3 },
    });
  });

  it("coerces canonical booleans for a bool-typed value", () => {
    // The bool toggle writes "true"/"false"; the clause must carry a real
    // boolean, resolving the true / 1 / True ambiguity (#147).
    expect(
      rowsToWhen(
        [{ port: "out", field: "is_blocking", op: "eq", value: "true", valueType: "bool" }],
        ONE,
      ),
    ).toEqual({ is_blocking: { eq: true } });
    expect(
      rowsToWhen(
        [{ port: "out", field: "is_blocking", op: "eq", value: "false", valueType: "bool" }],
        ONE,
      ),
    ).toEqual({ is_blocking: { eq: false } });
  });

  it("does not coerce a non-bool field that happens to read 'true' to a boolean", () => {
    // Without a bool type hint, a literal string stays a string — only the
    // numeric coercion applies, and "true" is not numeric.
    expect(rowsToWhen([{ port: "out", field: "label", op: "eq", value: "true" }], ONE)).toEqual({
      label: { eq: "true" },
    });
  });

  it("parses an in-list value", () => {
    expect(
      rowsToWhen([{ port: "out", field: "verdict", op: "in", value: "PASS, FAIL" }], ONE),
    ).toEqual({ verdict: { in: ["PASS", "FAIL"] } });
  });

  it("qualifies the key with the output once the edge carries two (#843)", () => {
    expect(
      rowsToWhen([{ port: "design", field: "has_design_work", op: "eq", value: "true", valueType: "bool" }], TWO),
    ).toEqual({ "design.has_design_work": { eq: true } });
  });

  it("never qualifies iter or a pipeline variable", () => {
    expect(
      rowsToWhen(
        [
          { port: "design", field: "iter", op: "gte", value: "3" },
          { port: "design", field: "$budget", op: "lt", value: "5" },
        ],
        TWO,
      ),
    ).toEqual({ iter: { gte: 3 }, $budget: { lt: 5 } });
  });

  it("keeps two rows on the same field but different outputs apart", () => {
    expect(
      rowsToWhen(
        [
          { port: "out", field: "ready", op: "eq", value: "true", valueType: "bool" },
          { port: "design", field: "ready", op: "eq", value: "false", valueType: "bool" },
        ],
        TWO,
      ),
    ).toEqual({ "out.ready": { eq: true }, "design.ready": { eq: false } });
  });

  it("round-trips a single-port clause through rows unchanged", () => {
    // The backward-compatibility contract: a pre-#843 edge re-emits byte for
    // byte, so nothing about its clause may change shape on the way through.
    const when = { verdict: { eq: "FAIL" }, iter: { gte: 2 } };
    expect(rowsToWhen(whenToRows(when, ONE), ONE)).toEqual(when);
  });

  // The type of every value survives rows <-> clause: re-committing the rows
  // (another condition added or edited) must not turn `true` into `"true"`,
  // nor a numeric-looking string into a number.
  it.each([
    ["a bool", { has_design_work: { eq: true }, verdict: { eq: "FAIL" } }],
    ["a false bool", { is_blocking: { neq: false } }],
    ["an int", { attempts: { gte: 2 } }],
    ["a float", { score: { gt: 0.75 } }],
    ["a negative number", { delta: { lt: -3 } }],
    ["a string that reads as a bool", { flag: { eq: "true" } }],
    ["a string that reads as a number", { code: { eq: "42" } }],
    ["a string that reads as a float", { ratio: { neq: "0.5" } }],
    ["a list", { verdict: { in: ["PASS", "APPROVED"] } }],
  ])("round-trips %s with its type", (_label, when) => {
    expect(rowsToWhen(whenToRows(when, ONE), ONE)).toEqual(when);
    expect(rowsToWhen(whenToRows(when, TWO), TWO)).toEqual(
      Object.fromEntries(Object.entries(when).map(([k, v]) => [`out.${k}`, v])),
    );
  });
});

describe("splitFieldKey / fieldKey", () => {
  it("are inverse on a multi-port edge", () => {
    const { port, field } = splitFieldKey("design.has_design_work", TWO);
    expect(fieldKey({ port, field, op: "eq", value: "" }, TWO)).toBe("design.has_design_work");
  });

  it("leaves the key bare while one port is carried", () => {
    expect(fieldKey({ port: "out", field: "verdict", op: "eq", value: "" }, ONE)).toBe("verdict");
  });
});

describe("isPortlessField", () => {
  it("covers iter, variables and the grammar's any", () => {
    // `any:` holds a LIST of clauses, not a predicate on a field — qualifying it
    // would produce `out.any`, which the daemon's evaluator does not know.
    expect(isPortlessField("iter")).toBe(true);
    expect(isPortlessField("$budget")).toBe(true);
    expect(isPortlessField("any")).toBe(true);
    expect(isPortlessField("verdict")).toBe(false);
  });
});

describe("requalifyWhen", () => {
  it("qualifies every key when a second output is ticked", () => {
    expect(requalifyWhen({ verdict: { eq: "FAIL" } }, ONE, TWO)).toEqual({
      "out.verdict": { eq: "FAIL" },
    });
  });

  it("strips the qualifier when the edge is back to one output", () => {
    expect(requalifyWhen({ "out.verdict": { eq: "FAIL" } }, TWO, ONE)).toEqual({
      verdict: { eq: "FAIL" },
    });
  });

  it("re-points a row whose output was just unticked (ADR-0073 §3)", () => {
    // `design` leaves, so the clause that read it now reads a port still
    // carried rather than dangling on an output the edge no longer delivers.
    expect(
      requalifyWhen({ "design.has_design_work": { eq: true } }, TWO, ["out", "spec"]),
    ).toEqual({ "out.has_design_work": { eq: true } });
  });

  it("preserves an `any:` clause the row editor cannot render", () => {
    // The row model is lossy (it only understands `{field: {op: value}}`), so
    // requalification rewrites KEYS and never round-trips through rows: a port
    // tick must not be able to delete a clause the panel simply doesn't show.
    const when = { any: [{ verdict: { eq: "FAIL" } }, { iter: { gte: 3 } }, "raw"] };
    expect(requalifyWhen(when, ONE, TWO)).toEqual({
      any: [{ "out.verdict": { eq: "FAIL" } }, { iter: { gte: 3 } }, "raw"],
    });
  });

  it("re-points a member of `any:` whose output was unticked (CORE-541)", () => {
    expect(requalifyWhen({ any: [{ "design.ready": { eq: true } }] }, TWO, ["out", "spec"])).toEqual({
      any: [{ "out.ready": { eq: true } }],
    });
  });

  it("returns null for an edge with no condition", () => {
    expect(requalifyWhen(null, ONE, TWO)).toBeNull();
    expect(requalifyWhen({}, ONE, TWO)).toBeNull();
  });
});

describe("a `when` that is not the grammar's map", () => {
  it("passes through a port change as written, never walked key by key", () => {
    const when = "iter >= max" as unknown as Record<string, unknown>;
    expect(requalifyWhen(when, ["a"], ["b"])).toBe("iter >= max");
    expect(renameWhenPorts(when, ["a"], new Map([["a", "b"]]))).toBe("iter >= max");
  });
});

describe("renameWhenPorts", () => {
  it("follows a renamed output rather than letting the clause jump elsewhere", () => {
    expect(
      renameWhenPorts({ "design.ready": { eq: true } }, TWO, new Map([["design", "plan"]])),
    ).toEqual({ "plan.ready": { eq: true } });
  });

  it("is a no-op when nothing was renamed", () => {
    const when = { "design.has_design_work": { eq: true } };
    expect(renameWhenPorts(when, TWO, new Map())).toBe(when);
  });

  it("renames the output a member of `any:` reads (CORE-541)", () => {
    expect(
      renameWhenPorts({ any: [{ "design.ready": { eq: true } }] }, TWO, new Map([["design", "plan"]])),
    ).toEqual({ any: [{ "plan.ready": { eq: true } }] });
  });

  it("leaves an unqualified single-port clause unqualified", () => {
    expect(renameWhenPorts({ verdict: { eq: "FAIL" } }, ONE, new Map([["out", "result"]]))).toEqual({
      verdict: { eq: "FAIL" },
    });
  });
});

describe("OPERATORS", () => {
  it("is the ADR-0002 mechanical predicate set", () => {
    expect(OPERATORS).toEqual(["eq", "neq", "lt", "lte", "gt", "gte", "in", "not_in"]);
  });
});

describe("inShownOrder", () => {
  const row = (field: string, op: "eq" | "neq" | "gte") => ({ port: "out", field, op, value: "1" });

  it("puts a condition added on a used field last, not next to its field", () => {
    const shown = [row("verdict", "eq"), row("iter", "gte"), row("verdict", "neq")];
    const decoded = whenToRows(rowsToWhen(shown), []).map((r) => ({ ...r, port: "out" }));
    expect(decoded.map(conditionKey)).not.toEqual(shown.map(conditionKey));
    expect(inShownOrder(decoded, shown.map(conditionKey)).map(conditionKey)).toEqual(shown.map(conditionKey));
  });

  it("puts the rows it does not know after, in the clause's order", () => {
    const rows = [row("a", "eq"), row("b", "eq"), row("c", "eq")];
    expect(inShownOrder(rows, [conditionKey(rows[2])]).map((r) => r.field)).toEqual(["c", "a", "b"]);
    expect(inShownOrder(rows, []).map((r) => r.field)).toEqual(["a", "b", "c"]);
  });
});

// CORE-541 — the panel's model of the whole clause, `any:` included.
describe("decodeWhen / encodeWhen", () => {
  const roundTrip = (when: unknown, ports = ONE) => encodeWhen(decodeWhen(when, ports), ports);

  it("reads an `any:` group as one row per member", () => {
    const model = decodeWhen({ any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] }, ONE);
    expect(model.rows).toEqual([]);
    expect(model.any).toEqual([
      { row: { port: "out", field: "Verdict", op: "eq", value: "Pass", sourceKey: "Verdict" } },
      { row: { port: "out", field: "iter", op: "gte", value: "5", sourceKey: "iter" } },
    ]);
  });

  it("gives back every clause unchanged, key order included, when nothing was edited", () => {
    const clauses: unknown[] = [
      { any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] },
      { Verdict: { eq: "Pass" }, any: [{ iter: { gte: 5 } }], Decision: { neq: "No" } },
      { any: [] },
      { any: "not a list" },
      { any: [{ a: { eq: 1 }, b: { eq: 2 } }, { any: [{ c: { eq: 3 } }] }, { d: { eq: 1, neq: 2 } }, "raw", null] },
      { x: { eq: { nested: true } }, y: { between: [1, 2] }, z: 5, w: { eq: null } },
      { v: { eq: [1, 2] }, u: { in: "a,b" }, t: { in: ["a", 2] } },
      { flag: { eq: true }, code: { eq: "42" }, n: { lt: 1.5 } },
      { iter: { gte: 2, lt: 9 }, verdict: { neq: "FAIL" } },
    ];
    for (const when of clauses) {
      const back = roundTrip(when);
      expect(back).toEqual(when);
      expect(JSON.stringify(back)).toBe(JSON.stringify(when));
    }
  });

  it("gives back every list unchanged, whatever the text it is shown with", () => {
    const lists = [["PASS", "FAIL"], [3, 4], [], ["3", "4"], ["a, b"], [""], ["a", 2], ["$max", 3], ["[1]"], [" a"]];
    for (const list of lists) {
      for (const op of ["in", "not_in"]) {
        const when = { b: { [op]: list, eq: "x" }, any: [{ iter: { [op]: list } }], a: { [op]: list } };
        expect(JSON.stringify(roundTrip(when))).toBe(JSON.stringify(when));
      }
    }
  });

  it("keeps a bare key bare on a multi-output edge until its row moves", () => {
    const model = decodeWhen({ verdict: { eq: "FAIL" }, any: [{ ready: { eq: true } }] }, TWO);
    expect(encodeWhen(model, TWO)).toEqual({ verdict: { eq: "FAIL" }, any: [{ ready: { eq: true } }] });
    const moved = { ...model, rows: [{ ...model.rows[0], port: "design" }] };
    expect(encodeWhen(moved, TWO)).toEqual({ "design.verdict": { eq: "FAIL" }, any: [{ ready: { eq: true } }] });
  });

  it("adds an AND row without touching the group", () => {
    const model = decodeWhen({ any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] }, ONE);
    const next: WhenModel = { ...model, rows: [{ port: "out", field: "Decision", op: "eq", value: "Shipped" }] };
    expect(encodeWhen(next, ONE)).toEqual({
      any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }],
      Decision: { eq: "Shipped" },
    });
  });

  it("edits one member and leaves the others, kept ones included, as written", () => {
    const model = decodeWhen({ Verdict: { eq: "Pass" }, any: [{ iter: { gte: 5 } }, { a: { eq: 1 }, b: { eq: 2 } }] }, ONE);
    const any = model.any!.map((m, i) => (i === 0 && "row" in m ? { row: { ...m.row, value: "3" } } : m));
    expect(encodeWhen({ ...model, any }, ONE)).toEqual({
      Verdict: { eq: "Pass" },
      any: [{ iter: { gte: 3 } }, { a: { eq: 1 }, b: { eq: 2 } }],
    });
  });

  it("drops the group, and only the group, when it is removed", () => {
    const model = decodeWhen({ Verdict: { eq: "Pass" }, any: [{ iter: { gte: 5 } }] }, ONE);
    expect(encodeWhen({ ...model, any: null }, ONE)).toEqual({ Verdict: { eq: "Pass" } });
    expect(encodeWhen({ ...decodeWhen({ any: [{ iter: { gte: 5 } }] }, ONE), any: null }, ONE)).toBeNull();
  });

  it("keeps an operator it cannot edit beside an edited row of the same field", () => {
    const model = decodeWhen({ x: { eq: 1, between: [1, 2] } }, ONE);
    expect(model.rows).toHaveLength(1);
    const rows = [{ ...model.rows[0], value: "4" }];
    expect(encodeWhen({ ...model, rows }, ONE)).toEqual({ x: { eq: 4, between: [1, 2] } });
  });

  it("never overwrites a key kept as a scalar", () => {
    const model = decodeWhen({ Verdict: "Pass" }, ONE);
    const rows: ConditionRow[] = [{ port: "out", field: "Verdict", op: "eq", value: "Fail" }];
    expect(encodeWhen({ ...model, rows }, ONE)).toEqual({ Verdict: "Pass" });
  });

  it("never rewrites a `when` that is not the grammar's map", () => {
    const model = decodeWhen("iter >= max", ONE);
    expect(model.opaque).toBe("iter >= max");
    expect(encodeWhen(model, ONE)).toBe("iter >= max");
    expect(encodeWhen(decodeWhen(null, ONE), ONE)).toBeNull();
  });
});
