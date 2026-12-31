import { describe, it, expect } from "vitest";
import type { PortDef } from "../shared/generated/PortDef";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { NoteDef } from "../shared/generated/NoteDef";
import type { FrontmatterFieldDecl } from "../shared/generated/FrontmatterFieldDecl";
import type { VariableDef } from "../shared/generated/VariableDef";
import type { EdgeWaypoint } from "../shared/generated/EdgeWaypoint";
import { pipelineToYamlObject } from "./serializePipeline";
import type { EditorNodeDef, EditorPipelineDef } from "../pipeline/model/pipeline";
import {
  SEMANTIC_FIELDS,
  LAYOUT_FIELDS,
  stripLayout,
  type SerializerScope,
} from "./layoutFields";

// Forces the fixture to populate EVERY declared field of T (optionals included),
// non-nullable. Adding an optional field to any *Def interface makes the literal
// below fail `tsc -b` until the fixture sets it — keeping the runtime guard from
// going blind to a newly-added field.
type Complete<T> = { [K in keyof Required<T>]: NonNullable<T[K]> };

const FRONTMATTER: Record<string, Complete<FrontmatterFieldDecl>> = {
  verdict: { type: "enum", allowed: ["PASS", "FAIL"] },
};
const VARIABLE: Complete<VariableDef> = { type: "bool", default: true };
const WAYPOINT: Complete<EdgeWaypoint> = { x: 1, y: 2 };

const INPUT: Complete<PortDef> = {
  name: "in",
  port_type: "image",
  frontmatter: FRONTMATTER,
  when: { verdict: "PASS" },
  description: "d",
  instructions: "i",
  required: true,
};
const OUTPUT: Complete<PortDef> = {
  name: "out",
  port_type: "html",
  frontmatter: FRONTMATTER,
  when: { verdict: "PASS" },
  description: "d",
  instructions: "i",
  required: true,
};
const NODE: Complete<EditorNodeDef> = {
  id: "n1",
  name: "Node One",
  type: "agent",
  inputs: [INPUT],
  outputs: [OUTPUT],
  interactive: true,
  view: { x: 10, y: 20 },
  max_iter: 5,
  over: "items",
  model: "opus",
  // #424. Filling this in is what `Complete<EditorNodeDef>` forces (and `tsc` gates it
  // in CI) — but naming the field here proves NOTHING about emission: the
  // set-equality below only compares "emitted" against "classified", so a field
  // that is neither would leave the two sets equal and the suite green. That is
  // exactly how `EdgeDef.repeated` slipped through. The real proof lives in
  // `serializePipeline.test.ts` (the key lands in the YAML object) and in
  // `editStore.test.ts` (edit → spread → serializer → save payload).
  effort: "low",
  // #550/ADR-0046: `Complete<EditorNodeDef>` forces these two; same caveat as above —
  // naming them proves nothing about emission (the serializer tests do that).
  pin_harness: "claude",
  harnesses: { claude: { model: "opus", effort: "low" } },
  // #669/ADR-0062: the node's skills selection (semantic; emitted when non-empty).
  skills: [{ id: "11111111-1111-1111-1111-111111111111", name: "tdd" }],
  agent_choice: { mode: "profile", profile_id: "deep-work" },
  provisioning: { copy: [".env"], hardlink: [], symlink: [] },
  // CORE-382: the node layer of the declared variables (semantic; emitted when non-empty).
  env: { CARGO_TARGET_DIR: "{run_dir}/target" },
  // #653/ADR-0060: same caveat again — the emission proof is in
  // `serializePipeline.test.ts` ("an agent always writes its isolation line").
  isolated_worktree: false,
  // #723/ADR-0064: same caveat once more — `Complete<EditorNodeDef>` forces the
  // field; the emission proof lives in `serializePipeline.test.ts` ("the
  // orchestrator toggle lands in the YAML object").
  orchestrator: true,
  // ADR-0086: same caveat — the emission proof is in `serializePipeline.test.ts`.
  on_demand: true,
  // ADR-0089: same caveat — the emission proof is in `serializePipeline.test.ts`.
  free_live_artifacts: true,
  live_artifacts: [{ name: "progress", port_type: "markdown", instructions: "i", frontmatter: FRONTMATTER }],
  // #915: the generated type revealed it; the serializer now emits it.
  auto_fail: true,
  // The Modèle d'interface: same caveat — the emission proof is in `serializePipeline.test.ts`.
  interface_template: { file: "g.html", sha256: "a".repeat(64), size: 3, prompt: "Fill it." },
};
const EDGE: Complete<EdgeDef> = {
  source: { node: "n1", port: "out" },
  target: { node: "n1", port: "in" },
  reason: "r",
  when: { verdict: "PASS" },
  else: true,
  limit: true,
  repeated: true,
  mode: "manual",
  waypoints: [WAYPOINT],
  target_side: "top",
  // #844: the two per-edge anchors. Layout, like the three above.
  source_anchor: { side: "bottom", offset: 40 },
  target_anchor: { side: "top", offset: 37 },
  // #845 — same caveat as the node fields above: `Complete<EdgeDef>` forces
  // them here, but naming them proves nothing about emission. The emission
  // proof is in `serializePipeline.test.ts` (non-default values land in the
  // YAML object, defaults round-trip by absence).
  show_output_labels: false,
  output_label_pos: { out: WAYPOINT },
  condition_label_pos: WAYPOINT,
  below_nodes: true,
};
const REGION: Complete<LoopRegion> = {
  id: "r1",
  kind: "bounded",
  members: ["n1"],
  max_iter: 4,
  max_cost_usd: 5,
  over: "items",
};
const NOTE: Complete<NoteDef> = {
  id: "note1",
  content: "hi",
  view: { x: 3, y: 4 },
};

const PIPELINE: Complete<EditorPipelineDef> = {
  name: "Maximal",
  version: "1.2.3",
  variables: { flag: VARIABLE },
  nodes: [NODE],
  edges: [EDGE],
  loops: [REGION],
  notes: [NOTE],
  prompt_required: false, // must be exactly `false` to emit
  grid_size: "S", // emitted only when the pipeline chose a size (#877)
  wait_for_started_nodes: true, // emitted only when on (ADR-0086)
};

const sortedKeys = (o: unknown) =>
  Object.keys(o as Record<string, unknown>).sort();
const expectedUnion = (s: SerializerScope) =>
  [...SEMANTIC_FIELDS[s], ...LAYOUT_FIELDS[s]].sort();

describe("serializer field-partition exhaustiveness guard (#355)", () => {
  const obj = pipelineToYamlObject(PIPELINE);
  const node = (obj.nodes as Record<string, unknown>[])[0];
  const edge = (obj.edges as Record<string, unknown>[])[0];
  const region = (obj.loops as Record<string, unknown>[])[0];
  const note = (obj.notes as Record<string, unknown>[])[0];
  const input = (node.inputs as Record<string, unknown>[])[0];
  const output = (node.outputs as Record<string, unknown>[])[0];

  const cases: [SerializerScope, () => Record<string, unknown>][] = [
    ["pipeline", () => obj],
    ["node", () => node],
    ["inputPort", () => input],
    ["outputPort", () => output],
    ["edge", () => edge],
    ["loopRegion", () => region],
    ["note", () => note],
  ];

  it.each(cases)("scope %s emits exactly SEMANTIC ∪ LAYOUT", (scope, get) => {
    expect(sortedKeys(get())).toEqual(expectedUnion(scope));
  });

  // Sanity: assert the leaf scopes most prone to under-population are actually
  // maximal, so the set-equality above can't pass on an accidentally-thin fixture.
  it("fixture is maximal at edge/output-port scope", () => {
    expect(sortedKeys(edge)).toHaveLength(16);
    expect(sortedKeys(output)).toHaveLength(6);
  });
});

describe("stripLayout", () => {
  it("removes node.view, every edge layout field, and the whole notes block", () => {
    const stripped = stripLayout(pipelineToYamlObject(PIPELINE));
    const node = (stripped.nodes as Record<string, unknown>[])[0];
    const edge = (stripped.edges as Record<string, unknown>[])[0];
    expect("view" in node).toBe(false);
    expect("mode" in edge).toBe(false);
    expect("waypoints" in edge).toBe(false);
    expect("target_side" in edge).toBe(false);
    // #844 — the two per-edge anchors go the same way.
    expect("source_anchor" in edge).toBe(false);
    expect("target_anchor" in edge).toBe(false);
    // #845 — labels and draw order are presentation too: two pipelines that
    // differ only in these compare EQUAL behind the library star.
    expect("show_output_labels" in edge).toBe(false);
    expect("output_label_pos" in edge).toBe(false);
    expect("condition_label_pos" in edge).toBe(false);
    expect("below_nodes" in edge).toBe(false);
    // R1 (#307 / ADR-0018): the notes KEY is absent, not `notes: []` (an empty
    // array would deep-compare != absent and move the star).
    expect("notes" in stripped).toBe(false);
  });

  it("keeps semantics and returns the same reference (mutate contract)", () => {
    const obj = pipelineToYamlObject(PIPELINE);
    const out = stripLayout(obj);
    expect(out).toBe(obj);
    expect((out.nodes as Record<string, unknown>[])[0]).toHaveProperty("id", "n1");
    expect(out).toHaveProperty("name", "Maximal");
  });

  it("is a no-op on an empty object", () => {
    expect(() => stripLayout({})).not.toThrow();
  });
});
