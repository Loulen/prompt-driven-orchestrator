import { expect, it } from "vitest";
import type { EditorNodeDef, EditorPipelineDef } from "../pipeline/model/pipeline";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { NoteDef } from "../shared/generated/NoteDef";
import type { PortDef } from "../shared/generated/PortDef";
import { exportNodeAsYaml } from "./exportNodeYaml";
import { LAYOUT_FIELDS, SEMANTIC_FIELDS, stripLayout, type SerializerScope } from "./layoutFields";
import { pipelineToYamlObject, serializePipeline } from "./serializePipeline";

/** Every field of T, optional ones included: a new one in the API stops this file from compiling until it is set here. */
type Complete<T> = { [K in keyof Required<T>]: NonNullable<T[K]> };

const port = (name: string): Complete<PortDef> => ({
  name, port_type: "html", required: true, description: "not saved", instructions: "Name the owner.\nSay when.",
  frontmatter: { verdict: { type: "enum", allowed: ["PASS", "FAIL"] }, done: { type: "bool", allowed: null }, note: { type: "string", allowed: undefined } }, when: { verdict: { eq: "PASS" } },
});
const NODE: Complete<EditorNodeDef> = {
  id: "n1", name: "Node: one", type: "agent", interactive: true, orchestrator: true, on_demand: true, free_live_artifacts: true, auto_fail: false, isolated_worktree: true,
  live_artifacts: [
    { name: "progress", port_type: "image", instructions: "What is done", frontmatter: { step: { type: "string", allowed: null } } },
    { name: "log", port_type: "markdown", instructions: "  " },
  ],
  interface_template: { file: "g.html", sha256: "a1", size: 3, prompt: "Fill it." },
  pin_harness: "opencode", model: "open/foo", effort: "turbo", harnesses: { claude: { model: "opus", effort: "low" }, opencode: { model: "old" }, copilot: {} },
  agent_choice: { mode: "profile", profile_id: "deep-work" },
  skills: [{ id: "1111", name: "tdd" }],
  provisioning: { copy: ["!data/huge.bin", "*", "a,b", "[x]", ".env"], hardlink: [], symlink: ["node_modules"] },
  env: { TARGET: "{run_dir}/target", GREETING: "hello you" },
  max_iter: 5, over: "not saved", inputs: [port("in"), { name: "bare" }], outputs: [port("out"), { name: "plain", port_type: "markdown" }], view: { x: 10, y: 20 },
};
const EDGE: Complete<EdgeDef> = {
  source: { node: "n1", ports: ["out", "plain"] }, target: { node: "n1", port: "in" }, reason: "not saved",
  when: { "out.done": { eq: true }, any: [{ iter: { gte: 3 } }, { "out.verdict": { in: ["PASS", "2", "true", "false", "null"], not_in: [true, 2] } }] }, else: true, repeated: true,
  mode: "manual", waypoints: [{ x: 1, y: 2 }, { x: 1, y: 40 }], target_side: "top", source_anchor: { side: "bottom", offset: 36.4 }, target_anchor: { side: "top", offset: 80 },
  show_output_labels: false, output_label_pos: { out: { x: 12, y: 34 } }, condition_label_pos: { x: 56, y: 78 }, below_nodes: true,
};
const REGION: Complete<LoopRegion> = { id: "r1", kind: "bounded", members: ["n1"], max_iter: 4, max_cost_usd: "$budget", over: "items" };
const NOTE: Complete<NoteDef> = { id: "note1", content: "Read me\nfirst", view: { x: 3, y: 4 } };
const FULL: Complete<EditorPipelineDef> = {
  name: "Maximal", version: "1.2.3", prompt_required: false, grid_size: "S", wait_for_started_nodes: true,
  variables: {
    flag: { type: "bool", default: true }, count: { type: "int", default: 3 }, ratio: { type: "float", default: 0.5 }, label: { type: "string", default: "x" },
    items: { type: "list", default: ["a"] }, whole: { type: "float", default: 3 }, blank: { type: "list", default: "" }, unset: { type: "string", default: null },
  },
  nodes: [NODE], edges: [EDGE], loops: [REGION], notes: [NOTE],
};

/** The text moved `by` columns to the right. */
const at = (by: number, text: string) => text.replace(/^(?=.)/gm, " ".repeat(by));
const NODE_START = `interactive: true
isolated_worktree: true
orchestrator: true
on_demand: true
free_live_artifacts: true
live_artifacts:
  - name: progress
    port_type: image
    instructions: What is done
    frontmatter:
      step: { type: string }
  - { name: log }`;
const NODE_REST = `auto_fail: false
pin_harness: opencode
agent_choice: { mode: profile, profile_id: deep-work }
skills:
  - { id: "1111", name: tdd }
harnesses:
  claude: { model: opus, effort: low }
  opencode: { model: open/foo, effort: turbo }
provisioning:
  copy: ["!data/huge.bin", "*", "a,b", "[x]", .env]
  hardlink: []
  symlink: [node_modules]
env: { TARGET: "{run_dir}/target", GREETING: hello you }
max_iter: 5`;
const PORT = `
    required: true
    port_type: html
    frontmatter:
      verdict:
        type: enum
        allowed: [PASS, FAIL]
      done: { type: bool }
      note: { type: string }`;
const PORT_REST = `
    when:
      verdict: { eq: PASS }
    instructions: "Name the owner.\\nSay when."`;

it("a pipeline is saved whole, field by field, and only what the author sets", () => {
  expect(serializePipeline(FULL)).toBe(`name: Maximal
version: "1.2.3"
prompt_required: false
grid_size: S
wait_for_started_nodes: true
variables:
  flag: true
  count: 3
  ratio: 0.5
  label: x
  items: [a]
  whole: { type: float, default: 3 }
  blank: { type: list, default: "" }
  unset: null
nodes:
  - id: n1
    name: "Node: one"
    type: agent
${at(4, NODE_START)}
    interface_template:
      file: g.html
      sha256: a1
      size: 3
      prompt: Fill it.
${at(4, `${NODE_REST}\ninputs:\n  - name: in${PORT}\n  - { name: bare }\noutputs:\n  - name: out${PORT}${PORT_REST}\n  - { name: plain }`)}
    view: { x: 10, y: 20 }
edges:
  - source:
      node: n1
      ports: [out, plain]
    target: { node: n1, port: in }
    when:
      out.done: { eq: true }
      any:
        - iter: { gte: 3 }
        - out.verdict:
            in: [PASS, "2", "true", "false", "null"]
            not_in: [true, 2]
    else: true
    repeated: true
    mode: manual
    waypoints:
      - { x: 1, y: 2 }
      - { x: 1, y: 40 }
    target_side: top
    source_anchor: { side: bottom, offset: 36 }
    target_anchor: { side: top, offset: 80 }
    show_output_labels: false
    output_label_pos:
      out: { x: 12, y: 34 }
    condition_label_pos: { x: 56, y: 78 }
    below_nodes: true
loops:
  - id: r1
    kind: bounded
    members: [n1]
    max_iter: 4
    max_cost_usd: $budget
    over: items
notes:
  - id: note1
    content: "Read me\\nfirst"
    view: { x: 3, y: 4 }`);

  // Same pipeline, nothing chosen: what the daemon and the forms leave as « nothing » is not written.
  const plain = (id: string, type: EditorNodeDef["type"], extra: Partial<EditorNodeDef> = {}): EditorNodeDef => ({ id, name: id, type, inputs: [], outputs: [], interactive: false, ...extra });
  const nothing: Partial<EditorNodeDef> = {
    orchestrator: false, on_demand: false, free_live_artifacts: false, live_artifacts: [], auto_fail: null, isolated_worktree: null as never, interface_template: { file: "g.html", sha256: "a1", size: 3, prompt: "  " },
    pin_harness: null, model: null, effort: "", harnesses: { claude: { model: "", effort: null } }, agent_choice: { mode: "inherit" }, skills: [], provisioning: { copy: [], hardlink: [], symlink: [] },
    env: {}, max_iter: null as never, outputs: [{ name: "out", required: false, port_type: "markdown", instructions: " \n", frontmatter: { list: { type: "enum", allowed: [] } } }],
  };
  const wire = { source: { node: "a", port: "out" }, target: { node: "end", port: "result" } };
  expect(
    serializePipeline({
      name: "Bare", variables: {}, prompt_required: true, grid_size: null, wait_for_started_nodes: false, loops: [], notes: [],
      nodes: [plain("start", "start", { isolated_worktree: true }), plain("a", "agent", nothing), plain("s", "script", { name: undefined as never, model: "opus" }), plain("end", "end")],
      edges: [
        { ...wire, when: {}, else: false, repeated: false, mode: "auto", waypoints: [{ x: 1, y: 2 }], target_side: "left", output_label_pos: {}, condition_label_pos: null as never, show_output_labels: null, below_nodes: false },
        { ...wire, mode: "manual", waypoints: [], show_output_labels: true, source_anchor: { side: "bottom" } },
      ],
    }),
  ).toBe(`name: Bare
nodes:
  - { id: start, name: start, type: start }
  - id: a
    name: a
    type: agent
    isolated_worktree: false
    interface_template: { file: g.html, sha256: a1, size: 3 }
    outputs:
      - name: out
        frontmatter:
          list:
            type: enum
            allowed: []
  - id: s
    name: s
    type: script
    isolated_worktree: false
    harnesses:
      claude: { model: opus }
  - { id: end, name: end, type: end }
edges:
  - source: { node: a, port: out }
    target: { node: end, port: result }
  - source: { node: a, port: out }
    target: { node: end, port: result }
    source_anchor: { side: bottom }
    show_output_labels: true`);
  // One of a thing is already something to keep.
  const one = plain("a", "agent", { inputs: [{ name: "in" }], env: { TARGET: "x" } });
  expect(pipelineToYamlObject({ name: "p", variables: {}, nodes: [one], edges: [{ ...wire, when: { "out.done": { eq: true } } }] })).toMatchObject({
    nodes: [{ inputs: [{ name: "in" }], env: { TARGET: "x" } }], edges: [{ when: { "out.done": { eq: true } } }],
  });
  expect(exportNodeAsYaml(one, "")).toMatch(/^env: \{ TARGET: x \}$/m);
  const loops = [null, undefined, "", 2.5, 0].map((max_cost_usd) => ({ id: "l", kind: "bounded" as const, members: ["a"], max_iter: null, max_cost_usd }));
  expect(pipelineToYamlObject({ name: "p", variables: {}, nodes: [], edges: [], loops: [...loops, { id: "c", kind: "collection", members: ["a"], over: "items" }], notes: [{ id: "n", content: "" }] })).toStrictEqual({
    name: "p", nodes: [], edges: [],
    loops: [
      ...Array.from({ length: 3 }, () => ({ id: "l", kind: "bounded", members: ["a"] })),
      { id: "l", kind: "bounded", members: ["a"], max_cost_usd: 2.5 }, { id: "l", kind: "bounded", members: ["a"], max_cost_usd: 0 },
      { id: "c", kind: "collection", members: ["a"], over: "items" },
    ],
    notes: [{ id: "n", content: "" }],
  });
});

it("every saved field is either the pipeline's meaning or its layout, and a comparison drops the layout alone", () => {
  const saved = pipelineToYamlObject(FULL) as Record<string, Record<string, unknown>[]>;
  const [node, edge] = [saved.nodes[0], saved.edges[0]] as Record<string, Record<string, unknown>[]>[];
  const scopes: Record<SerializerScope, object> = {
    pipeline: saved, node, inputPort: node.inputs[0], outputPort: node.outputs[0], edge, loopRegion: saved.loops[0], note: saved.notes[0],
  };
  for (const [scope, written] of Object.entries(scopes)) {
    const known = [...SEMANTIC_FIELDS[scope as SerializerScope], ...LAYOUT_FIELDS[scope as SerializerScope]];
    expect([scope, Object.keys(written).sort()]).toEqual([scope, known.sort()]);
  }
  const layout = ["mode", "waypoints", "target_side", "source_anchor", "target_anchor", "show_output_labels", "output_label_pos", "condition_label_pos", "below_nodes"];
  const without = (from: object, keys: string[]) => Object.fromEntries(Object.entries(from).filter(([key]) => !keys.includes(key)));
  const fresh = pipelineToYamlObject(FULL);
  expect(stripLayout(fresh)).toBe(fresh);
  expect(fresh).toEqual({ ...without(saved, ["notes", "grid_size"]), nodes: [without(node, ["view"])], edges: [without(edge, layout)] });
  expect(stripLayout({})).toEqual({});
});

it("a node copied out carries all of itself but its place, its id and its interface file, and its prompt to the letter", () => {
  expect(exportNodeAsYaml(NODE, "Line one.\n\n  Line two.")).toBe(`name: "Node: one"
type: agent
${NODE_START}
${NODE_REST}
inputs:
  - name: in${PORT}${PORT_REST}
  - { name: bare }
outputs:
  - name: out${PORT}${PORT_REST}
  - { name: plain }
prompt: |2-
  Line one.

    Line two.`);
  const plain: EditorNodeDef = { id: "x", name: "Plain", type: "script", inputs: [], outputs: [], interactive: false, on_demand: true, live_artifacts: [], env: {}, skills: [], agent_choice: { mode: "inherit" } };
  const head = "name: Plain\ntype: script\nisolated_worktree: false\non_demand: true\n";
  const left = { ...plain, max_iter: null as never, auto_fail: null };
  expect(exportNodeAsYaml(left, "")).toBe(exportNodeAsYaml(plain, ""));
  expect(exportNodeAsYaml({ ...left, on_demand: false, outputs: [{ name: "out" }] }, "")).toBe('name: Plain\ntype: script\nisolated_worktree: false\noutputs:\n  - { name: out }\nprompt: ""');
  expect(["", "One.", "One.\n"].map((prompt) => exportNodeAsYaml(plain, prompt))).toEqual([
    `${head}prompt: ""`, `${head}prompt: |2-\n  One.`, `${head}prompt: |2\n  One.\n`,
  ]);
  expect(exportNodeAsYaml({ ...plain, type: "start", isolated_worktree: true, outputs: [{ name: "user_prompt" }] }, "")).toBe(
    'name: Plain\ntype: start\non_demand: true\noutputs:\n  - { name: user_prompt }\nprompt: ""',
  );
});
