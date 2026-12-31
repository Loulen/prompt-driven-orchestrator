import { describe, it, expect } from "vitest";
import { deriveEditEdges } from "./editEdgeDerivation";
import { conditionPillWidth } from "../../lib/edgeLabels";
import type { LapBranch } from "../../shared/generated/LapBranch";
import type { EditorNodeDef, EditorPipelineDef } from "../model/pipeline";

const node = (id: string, outputs: string[]): EditorNodeDef => ({
  id,
  name: id,
  type: "agent",
  inputs: [],
  outputs: outputs.map((name) => ({ name })),
  interactive: false,
  view: { x: 0, y: 0 },
});

describe("deriveEditEdges — pinned condition pills", () => {
  it("hands each edge the pills pinned on the OTHER edges", () => {
    const pipeline: EditorPipelineDef = {
      name: "p",
      version: "1.0",
      variables: {},
      nodes: [node("tester", ["out"]), node("ship", []), node("fix", [])],
      edges: [
        {
          source: { node: "tester", port: "out" },
          target: { node: "ship", port: "in" },
          when: { Verdict: { eq: "Pass" } },
          condition_label_pos: { x: 399, y: 346 },
        },
        { source: { node: "tester", port: "out" }, target: { node: "fix", port: "in" }, else: true },
      ],
    };
    const [pinned, auto] = deriveEditEdges(pipeline);
    expect(pinned.data?.otherPinnedPills).toEqual([]);
    expect(auto.data?.otherPinnedPills).toEqual([{ x: 399, y: 346, label: pinned.data?.label }]);
  });
});

describe("deriveEditEdges — a when that never fires", () => {
  const pipeline = (when: unknown): EditorPipelineDef => ({
    name: "p",
    version: "1.0",
    variables: {},
    nodes: [node("c", ["out"]), node("end", [])],
    edges: [
      {
        source: { node: "c", port: "out" },
        target: { node: "end", port: "result" },
        when: when as EditorPipelineDef["edges"][number]["when"],
      },
    ],
  });

  it("marks the pill of a `when:` written as text", () => {
    const [edge] = deriveEditEdges(pipeline("iter >= max"));
    expect(edge.data?.label).toBe("iter >= max");
    expect(edge.data?.whenNeverFires).toBe(true);
  });

  it("leaves the pill of a mapping of predicates alone", () => {
    const [edge] = deriveEditEdges(pipeline({ iter: { gte: 2 } }));
    expect(edge.data?.whenNeverFires).toBe(false);
  });
});

describe("deriveEditEdges — a disjunction `any` (CORE-537)", () => {
  it("reads « A or B » on the pill, and the pill is as wide as that text", () => {
    const pipeline: EditorPipelineDef = {
      name: "p",
      version: "1.0",
      variables: {},
      nodes: [node("tester", ["out"]), node("ship", [])],
      edges: [
        {
          source: { node: "tester", port: "out" },
          target: { node: "ship", port: "in" },
          when: { any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] },
        },
      ],
    };
    const [edge] = deriveEditEdges(pipeline);
    expect(edge.data?.label).toBe("Verdict = Pass or iter ≥ 5");
    expect(edge.data?.whenNeverFires).toBe(false);
    expect(conditionPillWidth(edge.data!.label!)).toBeGreaterThan(conditionPillWidth("Verdict = Pass"));
  });
});

describe("deriveEditEdges — a `$var` operand on a Run (CORE-624)", () => {
  const pipeline: EditorPipelineDef = {
    name: "p",
    version: "1.0",
    variables: { max_iter: { type: "int", default: 5 } } as EditorPipelineDef["variables"],
    nodes: [node("work", ["out"]), node("end", [])],
    edges: [
      {
        source: { node: "work", port: "out" },
        target: { node: "end", port: "result" },
        when: { iter: { gte: "$max_iter" } } as EditorPipelineDef["edges"][number]["when"],
      },
    ],
  };

  it("keeps the variable's name on the template", () => {
    expect(deriveEditEdges(pipeline)[0].data?.label).toBe("iter ≥ $max_iter");
  });

  it("shows the value the Run applies: the launch value, else the default", () => {
    expect(deriveEditEdges(pipeline, { variables: { max_iter: 3 } })[0].data?.label).toBe("iter ≥ 3");
    expect(deriveEditEdges(pipeline, { variables: {} })[0].data?.label).toBe("iter ≥ 5");
  });
});

describe("deriveEditEdges — a « limit reached » edge", () => {
  const pipeline = (members: string[]): EditorPipelineDef => ({
    name: "p",
    version: "1.0",
    variables: {},
    nodes: [node("impl", ["out"]), node("tester", ["out"]), node("ask", [])],
    edges: [
      { source: { node: "tester", port: "out" }, target: { node: "ask", port: "in" }, limit: true },
      { source: { node: "tester", port: "out" }, target: { node: "impl", port: "in" } },
    ],
    loops: [{ id: "laps", kind: "bounded", members, max_iter: 2 }],
  });

  it("is labelled, and leaves the frame of its loop", () => {
    const [limit, back] = deriveEditEdges(pipeline(["impl", "tester"]));
    expect(limit.data).toMatchObject({ label: "limit reached", isLimit: true, isConditional: true, isElse: false, frameId: "region-laps" });
    expect(back.data).toMatchObject({ isLimit: false, frameId: null });
  });

  it("leaves its source card when the loop has no frame", () => {
    const [limit] = deriveEditEdges(pipeline(["tester"]));
    expect(limit.data).toMatchObject({ label: "limit reached", isLimit: true, frameId: null });
  });
});

describe("deriveEditEdges — twins between the same two nodes", () => {
  type Edge = EditorPipelineDef["edges"][number];
  const to = (target: string, extra: Partial<Edge>): Edge => ({
    source: { node: "tester", port: "out" },
    target: { node: target, port: "in" },
    ...extra,
  });
  const lanes = (edges: Edge[]) =>
    deriveEditEdges({ name: "p", version: "1.0", variables: {}, nodes: [node("tester", ["out"]), node("ship", []), node("fix", [])], edges }).map(
      (e) => e.data?.twins,
    );
  const pass = { when: { verdict: { eq: "PASS" } } };

  it("puts each in its own lane, and tells it the pills of the others", () => {
    const pills = ["verdict = PASS", "else"];
    expect(lanes([to("ship", pass), to("fix", pass), to("ship", { else: true })])).toEqual([{ lane: 0, pills }, null, { lane: 1, pills }]);
  });

  it("leaves alone the edges whose routes differ already", () => {
    const byHand = { mode: "manual" as const, waypoints: [{ x: 1, y: 2 }] };
    expect(lanes([to("ship", pass), to("ship", byHand), to("ship", { target_side: "top" })])).toEqual([null, null, null]);
  });
});

describe("deriveEditEdges — the branches of a Run", () => {
  const pipeline: EditorPipelineDef = {
    name: "p",
    version: "1.0",
    variables: {},
    nodes: [node("tester", ["out"]), node("ship", [])],
    edges: [{ source: { node: "tester", port: "out" }, target: { node: "ship", port: "in" }, when: { verdict: { eq: "PASS" } } }],
  };
  const lap = (outcome: LapBranch["outcome"], forced = false): LapBranch => ({ lap: null, outcome, forced, read: [], reason: null });
  const shown = (laps: LapBranch[]) =>
    deriveEditEdges(pipeline, null, [
      { source_node: "tester", source_ports: ["out"], target_node: "ship", target_port: "in", laps, waits_for: [] },
    ])[0].data;

  it("draws the latest lap", () => {
    expect(shown([lap("taken", true), lap("not_taken")])).toMatchObject({ branch: "taken", forced: true });
    expect(shown([lap("not_taken"), lap("taken")])).toMatchObject({ branch: "not_taken", forced: false });
  });

  it("leaves an edge not judged as it is drawn", () => {
    expect(shown([lap("pending")])?.branch).toBeUndefined();
    expect(shown([lap("unknown")])?.branch).toBeUndefined();
    expect(deriveEditEdges(pipeline)[0].data?.branch).toBeUndefined();
  });
});
