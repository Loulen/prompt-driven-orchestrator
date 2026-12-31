import { describe, expect, it } from "vitest";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { PortDef } from "../../shared/generated/PortDef";
import type { EditorNodeDef } from "./pipeline";
import { inputsThatMayMiss, withRequired } from "./missingInput";

/** `pick.spec > build : GO`: the output `spec` of `pick` goes to `build` when its verdict is GO. */
function edge(text: string): EdgeDef {
  const [wire, guard] = text.split(" : ");
  const [from, target] = wire.split(" > ");
  const [node, carried = "out"] = from.split(".");
  const ports = carried.split("+");
  const source = ports.length > 1 ? { node, ports } : { node, port: ports[0] };
  const guards: Partial<EdgeDef> =
    guard === "else" ? { else: true } : guard === "limit" ? { limit: true } : guard ? { when: { verdict: { eq: guard } } } : {};
  return { source, target: { node: target, port: ports[0] }, ...guards } as EdgeDef;
}

interface Extra {
  loops?: LoopRegion[];
  onDemand?: string[];
  required?: Record<string, string>;
}

function mayMiss(edges: string[], node: string, { loops = [], onDemand = [], required = {} }: Extra = {}) {
  const defs = edges.map(edge);
  const ids = new Set(defs.flatMap((e) => [e.source.node, e.target.node]));
  const nodes = [...ids].map((id) => ({
    id,
    type: id === "start" ? "start" : id === "end" ? "end" : "agent",
    on_demand: onDemand.includes(id),
    inputs: required[id] ? [{ name: required[id], required: true }] : [],
    outputs: [],
  })) as unknown as EditorNodeDef[];
  return [...inputsThatMayMiss({ nodes, edges: defs, loops }, node)].sort();
}

const loop = (...members: string[]): LoopRegion[] => [{ id: "l", kind: "bounded", members, max_iter: 3 }];
const START = ["start.out > pick", "start.out > side"];

describe("inputsThatMayMiss", () => {
  it("is the input behind a condition, not the one that always comes", () => {
    expect(mayMiss([...START, "pick.spec > build : GO", "side.notes > build"], "build")).toEqual(["spec"]);
  });

  it.each(["else", "limit"])("counts an edge « %s » as a condition", (guard) => {
    expect(mayMiss([...START, `pick.spec > build : ${guard}`, "pick.spec > other : GO", "side.notes > build"], "build")).toEqual(["spec"]);
  });

  it("is empty for a node with a single input: without it, the node is skipped anyway", () => {
    expect(mayMiss([...START, "pick.spec > build : GO"], "build")).toEqual([]);
  });

  it("follows a node that may be skipped, however far the condition is", () => {
    const edges = [...START, "pick.out > draft : GO", "draft.text > write", "write.spec > build", "side.notes > build"];
    expect(mayMiss(edges, "build")).toEqual(["spec"]);
  });

  it("follows a node that a required input of its own may skip", () => {
    const edges = [...START, "pick.plan > write : GO", "side.more > write", "write.spec > build", "side.notes > build"];
    expect(mayMiss(edges, "build")).toEqual([]);
    expect(mayMiss(edges, "build", { required: { write: "plan" } })).toEqual(["spec"]);
  });

  it("leaves out an input that one of its sources always brings", () => {
    const edges = [...START, "pick.spec > build : GO", "side.spec > build", "side.notes > build"];
    expect(mayMiss(edges, "build")).toEqual([]);
  });

  it("leaves out an input fed by a condition and by its else", () => {
    const edges = [...START, "pick.spec > build : GO", "pick.spec > build : else", "side.notes > build"];
    expect(mayMiss(edges, "build")).toEqual([]);
    expect(mayMiss([...edges, "pick.spec > side2 : WAIT"], "build")).toEqual(["spec"]);
  });

  it("does not count the edge that goes back to the entry of a loop", () => {
    const edges = ["start.task > build", "build.code > check", "check.report > build : FAIL", "check.out > end : PASS"];
    expect(mayMiss(edges, "build", { loops: loop("build", "check") })).toEqual([]);
    // Nor as the other input: at the first lap, nothing else would start the node.
    const guarded = ["start.out > pick", "pick.task > build : GO", ...edges.slice(1)];
    expect(mayMiss(guarded, "build", { loops: loop("build", "check") })).toEqual([]);
  });

  it("does not count an edge from a node that only runs after this one", () => {
    const edges = ["start.task > plan", "plan.spec > build", "plan.notes > build", "build.code > check", "check.report > build : FIX", "check.out > plan : FAIL"];
    expect(mayMiss(edges, "build", { loops: loop("plan", "build", "check") })).toEqual([]);
  });

  it("is judged inside a loop as outside", () => {
    const edges = ["start.task > pick", "pick.spec > build : GO", "pick.notes > build", "build.code > check", "check.report > pick : FAIL"];
    expect(mayMiss(edges, "build", { loops: loop("pick", "build", "check") })).toEqual(["spec"]);
  });

  it("takes the exit of a collection for one that always comes: it fires whatever its condition says", () => {
    const edges = ["start.out > item", "start.out > side", "item.spec > build : GO", "side.notes > build"];
    const collection = [{ id: "c", kind: "collection", members: ["item"], over: "list" }] as LoopRegion[];
    expect(mayMiss(edges, "build", { loops: collection })).toEqual([]);
  });

  it("leaves out what a node on demand brings, and a node on demand itself: neither is waited for", () => {
    const edges = [...START, "pick.spec > build : GO", "side.notes > build"];
    expect(mayMiss(edges, "build", { onDemand: ["side"] })).toEqual([]);
    expect(mayMiss(edges, "build", { onDemand: ["build"] })).toEqual([]);
  });

  it("names each output that one conditional edge carries", () => {
    expect(mayMiss([...START, "pick.spec+plan > build : GO", "side.notes > build"], "build")).toEqual(["plan", "spec"]);
  });

  it("ends on a cycle that no loop covers", () => {
    expect(mayMiss(["start.out > a", "a.x > b", "b.y > a : GO", "b.z > c", "a.w > c : GO"], "c")).toEqual(["w"]);
  });
});

describe("withRequired", () => {
  const spec: PortDef = { name: "spec" };

  /** `- { name, required: true }` of a file, as the daemon serves it. */
  const served = (name: string): PortDef => ({ name, port_type: "markdown", frontmatter: null, required: true });

  it("writes the field on the input, declared for it or already there", () => {
    expect(withRequired([], "spec", true)).toEqual([served("spec")]);
    expect(withRequired([{ name: "in" }, spec], "spec", true)).toEqual([{ name: "in" }, { name: "spec", required: true }]);
  });

  it("gives back what the daemon served once the choice is back to the saved one", () => {
    const saved = [served("spec")];
    expect(withRequired(withRequired(saved, "spec", false), "spec", true)).toEqual(saved);
  });

  it("puts the input back in its place among the inputs of the node", () => {
    const saved = ["spec", "plan", "notes"].map(served);
    const order = ["spec", "plan", "notes"];
    for (const name of order) {
      expect(withRequired(withRequired(saved, name, false, order), name, true, order)).toEqual(saved);
    }
  });

  it("removes the field, never writes false, and leaves no empty declaration behind", () => {
    const typed: PortDef = { name: "spec", port_type: "files", required: true };
    expect(withRequired([typed], "spec", false)).toEqual([{ name: "spec", port_type: "files" }]);
    expect(withRequired([{ name: "in" }, { name: "spec", port_type: "markdown", when: null, required: true }], "spec", false)).toEqual([{ name: "in" }]);
  });

  it("changes nothing when the choice is already the one made", () => {
    const inputs = [spec];
    expect(withRequired(inputs, "spec", false)).toBe(inputs);
    const required = [{ name: "spec", required: true }];
    expect(withRequired(required, "spec", true)).toBe(required);
  });
});
