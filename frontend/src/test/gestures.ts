import { end, flow, node, outputs, start, wire } from "./pipelineDoc";
import type { EditorPipelineDef } from "../pipeline/model/pipeline";
import type { EditState } from "../pipeline/store/editState";

/** The gestures of the editor on the document: what each one leaves selected, then the lines it changes. */
export type Gesture = (store: EditState) => void;
export type Row = [what: string, on: EditorPipelineDef, gesture: Gesture, then: string[]];

/** Start, two nodes that review each other, one apart, End, and a note. */
export const review = (over: Partial<EditorPipelineDef> = {}) =>
  flow(
    [start(), node("a"), node("b"), node("c", { view: { x: 300, y: 300 } }), end()],
    ["start.prompt>a.prompt", "a.out>b.in", "b.out>a.in", "b.out>end.result"],
    { loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3 }], notes: [{ id: "n1", content: "hi", view: { x: 1, y: 2 } }], ...over },
  );
const two = (...edges: string[]) => flow([node("aaaa1111"), node("bbbb2222"), node("cccc3333")], edges);

export const NODES: Row[] = [
  ["add a node", review(), (s) => s.addNode(node("d")), ["node a", "+ d agent D @0,0 out out"]],
  ["rename a node: its edges hold by its id", review(), (s) => s.updateNode("a", { name: "Drafter" }), ["node a", "- a agent A @0,0 out out", "+ a agent Drafter @0,0 out out"]],
  ["set a model and an effort", review(), (s) => s.updateNode("a", { model: "opus", effort: "low" }), ["node a", "- a agent A @0,0 out out", `+ a agent A @0,0 out out {"effort":"low","model":"opus"}`]],
  ["move several nodes at once, on whole pixels, one of them gone", review(), (s) => s.updateNodeViews([{ id: "a", x: 12.7, y: 34.2 }, { id: "b", x: -5.4, y: 99.5 }, { id: "ghost", x: 9, y: 9 }]), ["node a", "- a agent A @0,0 out out", "- b agent B @0,0 out out", "+ a agent A @13,34 out out", "+ b agent B @-5,100 out out"]],
  ["move nothing", review(), (s) => s.updateNodeViews([]), []],
  ["delete a node apart", review(), (s) => s.deleteNode("c"), ["none", "- c agent C @300,300 out out"]],
  ["delete a node of a loop: its edges and the loop go", review(), (s) => s.deleteNode("b"), ["none", "- b agent B @0,0 out out", "- a.out>b.in", "- b.out>a.in", "- b.out>end.result", `- loop review bounded a,b {"max_iter":3}`]],
  [
    "delete one node of a loop that still turns without it",
    review({ edges: ["a.out>b.in", "b.out>a.in", "a.out>c.in", "c.out>a.in"].map((e) => wire(e)), loops: [{ id: "review", kind: "bounded", members: ["a", "b", "c"], max_iter: 3 }] }),
    (s) => s.deleteNode("c"),
    [
      "none",
      "- c agent C @300,300 out out",
      "- a.out>c.in",
      "- c.out>a.in",
      `- loop review bounded a,b,c {"max_iter":3}`,
      `+ loop review bounded a,b {"max_iter":3}`,
    ],
  ],
  ["delete Start", review(), (s) => s.deleteNode("start"), []],
  ["delete End", review(), (s) => s.deleteNode("end"), []],
  ["duplicate Start", review(), (s) => s.duplicateNode("start"), []],
  ["duplicate End", review(), (s) => s.duplicateNode("end"), []],
  ["duplicate a node with all it says", review({ nodes: [node("a", { view: { x: 10, y: 20 }, outputs: [{ name: "verdict", instructions: "Be brief." }] })], edges: [], loops: [] }), (s) => s.duplicateNode("a"), ["node a", `+ <new> agent A copy @50,60 out verdict {"instructions":"Be brief."}`]],
  ["duplicate a node without a name or a place", review({ nodes: [node("a", { name: null, view: null })], edges: [], loops: [] }), (s) => s.duplicateNode("a"), ["node a", "+ <new> agent a copy @200,200 out out"]],
];

export const EDGES: Row[] = [
  ["draw an edge", review(), (s) => s.addEdge(wire("c.out>end.result")), ["node a", "+ c.out>end.result"]],
  ["close a cycle: a loop of five laps, under the id the daemon gives it", two("aaaa1111.out>bbbb2222.in"), (s) => s.addEdge(wire("bbbb2222.out>aaaa1111.in")), ["node a", "+ bbbb2222.out>aaaa1111.in", `+ loop loop-aae2153b41ac0dfd bounded aaaa1111,bbbb2222 {"max_iter":5}`]],
  ["close a cycle of three, in the order of the nodes", two("aaaa1111.out>bbbb2222.in", "bbbb2222.out>cccc3333.in"), (s) => s.addEdge(wire("cccc3333.out>aaaa1111.in")), ["node a", "+ cccc3333.out>aaaa1111.in", `+ loop loop-173ba9f97e88bbca bounded aaaa1111,bbbb2222,cccc3333 {"max_iter":5}`]],
  ["draw an edge from a node to itself", two(), (s) => s.addEdge(wire("aaaa1111.out>aaaa1111.in")), ["node a", "+ aaaa1111.out>aaaa1111.in", `+ loop loop-4f5ab6d49af12362 bounded aaaa1111 {"max_iter":5}`]],
  ["draw one more edge inside a loop", review(), (s) => s.addEdge(wire("a.out>b.notes")), ["node a", "+ a.out>b.notes"]],
  [
    "close a cycle through an old loop node, which has its own bound (#396)",
    review({ nodes: [node("a"), node("b", { type: "loop" as never, max_iter: 3 })], edges: [wire("b.out>a.in")], loops: [] }),
    (s) => s.addEdge(wire("a.out>b.in")),
    ["node a", "+ a.out>b.in"],
  ],
  ["set the condition of one edge", review(), (s) => s.updateEdge(3, { when: { ok: { eq: true } } }), ["node a", "- b.out>end.result", `+ b.out>end.result {"when":{"ok":{"eq":true}}}`]],
  ["delete an edge", review(), (s) => s.deleteEdge(0), ["none", "- start.prompt>a.prompt"]],
  ["delete the last edge that closes a loop", review(), (s) => s.deleteEdge(2), ["none", "- b.out>a.in", `- loop review bounded a,b {"max_iter":3}`]],
  ["delete it from the inspector, which stays on its node (#339)", review(), (s) => s.deleteEdge(2, { keepSelection: true }), ["node a", "- b.out>a.in", `- loop review bounded a,b {"max_iter":3}`]],
  [
    "delete an edge of a loop another edge still closes",
    review({ edges: ["a.out>b.in", "b.out>c.in", "b.out>a.in", "c.out>a.in"].map((e) => wire(e)), loops: [{ id: "review", kind: "bounded", members: ["a", "b", "c"], max_iter: 3 }] }),
    (s) => s.deleteEdge(2),
    ["none", "- b.out>a.in"],
  ],
  [
    "delete an edge with its labels: the next one does not take them (#845)",
    review({ edges: [wire("a.out>b.in", { show_output_labels: true, output_label_pos: { out: { x: 10, y: 20 } }, condition_label_pos: { x: 30, y: 40 }, below_nodes: true }), wire("b.out>c.in")], loops: [] }),
    (s) => s.deleteEdge(0),
    [
      "none",
      `- a.out>b.in {"below_nodes":true,"condition_label_pos":{"x":30,"y":40},"output_label_pos":{"out":{"x":10,"y":20}},"show_output_labels":true}`,
    ],
  ],
];

export const LOOPS_AND_NOTES: Row[] = [
  ["bound a loop", review({ loops: [{ id: "x", kind: "bounded", members: ["c"], max_iter: 2 }, { id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3 }] }), (s) => s.updateRegion("review", { max_iter: 7 }), ["node a", `- loop review bounded a,b {"max_iter":3}`, `+ loop review bounded a,b {"max_iter":7}`]],
  ["fan a node out over a list", two(), (s) => s.createCollectionRegion(["aaaa1111"], "items"), ["node a", `+ loop loop-4f5ab6d49af12362 collection aaaa1111 {"over":"items"}`]],
  ["fan out a node a loop already holds", review(), (s) => s.createCollectionRegion(["c", "a"], "items"), []],
  ["fan out nothing", review(), (s) => s.createCollectionRegion([], "items"), []],
  ["add a note", review(), (s) => s.addNote({ id: "n2", content: "later", view: { x: 10, y: 20 } }), ["node a", `+ note n2 @10,20 "later"`]],
  ["add the first note", review({ notes: undefined }), (s) => s.addNote({ id: "n2", content: "later" }), ["node a", `+ note n2 "later"`]],
  ["write a note", review(), (s) => s.updateNote("n1", { content: "after" }), ["node a", `- note n1 @1,2 "hi"`, `+ note n1 @1,2 "after"`]],
  ["move a note, on whole pixels", review(), (s) => s.moveNote("n1", 12.7, 40.2), ["node a", `- note n1 @1,2 "hi"`, `+ note n1 @13,40 "hi"`]],
  ["delete a note", review({ notes: [{ id: "n1", content: "x" }, { id: "n2", content: "y" }] }), (s) => s.deleteNote("n1"), ["none", `- note n1 "x"`]],
];

export const PIPELINE: Row[] = [
  ["name and number the pipeline", review(), (s) => s.updatePipelineMeta({ name: "ship", version: "2.0" }), ["node a", `- name: "flow"`, `- version: "1.0"`, `+ name: "ship"`, `+ version: "2.0"`]],
  ["declare a variable", review(), (s) => s.updatePipelineMeta({ variables: { budget: { type: "int", default: 5 } } as never }), ["node a", "- variables: {}", `+ variables: {"budget":{"default":5,"type":"int"}}`]],
  ["ask for no prompt", review(), (s) => s.updatePipelineMeta({ prompt_required: false }), ["node a", "+ prompt_required: false"]],
  ["wait for the started nodes", review(), (s) => s.updatePipelineMeta({ wait_for_started_nodes: true }), ["node a", "+ wait_for_started_nodes: true"]],
  ["wait for them no longer: the key goes", review({ wait_for_started_nodes: true }), (s) => s.updatePipelineMeta({ wait_for_started_nodes: false }), ["node a", "- wait_for_started_nodes: true"]],
  ["take a grid of its own", review(), (s) => s.updatePipelineMeta({ grid_size: "S" }), ["node a", `+ grid_size: "S"`]],
  ["follow the reader's grid again: the key goes", review({ grid_size: "S" }), (s) => s.updatePipelineMeta({ grid_size: null }), ["node a", `- grid_size: "S"`]],
];

export const PORTS: Row[] = [
  ["rename an output: its edges follow, and the input named after it", flow([node("a", { outputs: outputs("spec", "verdict") }), node("b"), node("c")], ["a.spec>b.spec", "a.spec>c.spec", "a.verdict>c.verdict", "a.verdict>b.spec", "b.out>c.spec"]), (s) => s.updateNode("a", { outputs: outputs("spec-v2", "verdict") }), [
    "node a",
    "- a agent A @0,0 out spec+verdict",
    "- a.spec>b.spec",
    "- a.spec>c.spec",
    "+ a agent A @0,0 out spec-v2+verdict",
    "+ a.spec-v2>b.spec-v2",
    "+ a.spec-v2>c.spec-v2",
  ]],
  ["rename an output into an input with its own name", flow([node("a", { outputs: outputs("result") }), end()], ["a.result>end.result"]), (s) => s.updateNode("a", { outputs: outputs("report") }), ["node a", "- a agent A @0,0 out result", "- a.result>end.result", "+ a agent A @0,0 out report", "+ a.report>end.result"]],
  ["rename one of the outputs an edge carries: its condition follows (#843)", flow([node("a", { outputs: outputs("out", "shots") }), node("b")], [wire("a.out+shots>b.in", { when: { "shots.ready": { eq: true } } })]), (s) => s.updateNode("a", { outputs: outputs("out", "screens") }), [
    "node a",
    "- a agent A @0,0 out out+shots",
    `- a.out+shots>b.in {"when":{"shots.ready":{"eq":true}}}`,
    "+ a agent A @0,0 out out+screens",
    `+ a.out+screens>b.in {"when":{"screens.ready":{"eq":true}}}`,
  ]],
  ["delete one of them: the edge stays", flow([node("a", { outputs: outputs("out", "shots") }), node("b")], [wire("a.out+shots>b.in", { when: { "shots.ready": { eq: true } } })]), (s) => s.updateNode("a", { outputs: outputs("out") }), [
    "node a",
    "- a agent A @0,0 out out+shots",
    `- a.out+shots>b.in {"when":{"shots.ready":{"eq":true}}}`,
    "+ a agent A @0,0 out out",
    `+ a.out>b.in {"when":{"ready":{"eq":true}}}`,
  ]],
  ["delete an output: the edges that carried only it go", flow([node("a", { outputs: outputs("out", "shots") }), node("b")], ["a.out>b.in", "a.shots>b.in"]), (s) => s.updateNode("a", { outputs: outputs("out") }), ["node a", "- a agent A @0,0 out out+shots", "- a.shots>b.in", "+ a agent A @0,0 out out"]],
  ["put the outputs in another order: the edges stay", flow([node("a", { outputs: outputs("x", "y") }), node("b")], ["a.x>b.in", "a.y>b.in"]), (s) => s.updateNode("a", { outputs: outputs("y", "x") }), ["node a", "- a agent A @0,0 out x+y", "+ a agent A @0,0 out y+x"]],
  ["rename an input", flow([node("a"), node("b", { inputs: outputs("data", "more") })], ["a.out>b.data", "a.out>b.more"]), (s) => s.updateNode("b", { inputs: outputs("payload", "more") }), ["node a", "- b agent B @0,0 in data+more out out", "- a.out>b.data", "+ b agent B @0,0 in payload+more out out", "+ a.out>b.payload"]],
  ["delete an input", flow([node("a"), node("b", { inputs: outputs("in", "extra") })], ["a.out>b.in", "a.out>b.extra"]), (s) => s.updateNode("b", { inputs: outputs("in") }), ["node a", "- b agent B @0,0 in in+extra out out", "- a.out>b.extra", "+ b agent B @0,0 in in out out"]],
];
export const GESTURES = [...NODES, ...EDGES, ...LOOPS_AND_NOTES, ...PIPELINE, ...PORTS];

const name = (n: string): Gesture => (s) => s.updatePipelineMeta({ name: n });
/** What is typed, `[ms after the change before, gesture]`, and what each Undo then takes back. */
export const TYPED: [what: string, steps: [number, Gesture][], undone: string[]][] = [
  ["within half a second", [[0, name("ab")], [499, name("abc")], [499, name("abcd")]], [`+ name: "abcd"`]],
  ["after a pause", [[0, name("ab")], [500, name("abc")]], [`+ name: "abc"`, `+ name: "ab"`]],
  ["in two fields", [[0, name("ab")], [10, (s) => s.updatePipelineMeta({ version: "9" })]], [`+ version: "9"`, `+ name: "ab"`]],
  ["in two nodes", [[0, (s) => s.updateNode("a", { name: "x" })], [10, (s) => s.updateNode("b", { name: "y" })]], ["+ b agent y @0,0 out out", "+ a agent x @0,0 out out"]],
  [
    "in two fields of a node, then in both",
    [[0, (s) => s.updateNode("a", { name: "x" })], [10, (s) => s.updateNode("a", { interactive: true })], [10, (s) => s.updateNode("a", { interactive: false, name: "y" })], [10, (s) => s.updateNode("a", { name: "z", interactive: true })]],
    ["+ a agent z @0,0 out out interactive", "+ a agent x @0,0 out out interactive", "+ a agent x @0,0 out out"],
  ],
  ["in a note", [[0, (s) => s.updateNote("n1", { content: "h" })], [10, (s) => s.updateNote("n1", { content: "he" })]], [`+ note n1 @1,2 "he"`]],
  ["in a loop", [[0, (s) => s.updateRegion("review", { max_iter: 4 })], [10, (s) => s.updateRegion("review", { max_iter: 45 })]], [`+ loop review bounded a,b {"max_iter":45}`]],
  ["on an edge, then on another", [[0, (s) => s.updateEdge(0, { reason: "a" })], [10, (s) => s.updateEdge(0, { reason: "ab" })], [10, (s) => s.updateEdge(1, { reason: "ab" })]], [`+ a.out>b.in {"reason":"ab"}`, `+ start.prompt>a.prompt {"reason":"ab"}`]],
  ["two nodes added, two moves", [[0, (s) => s.addNode(node("d"))], [1, (s) => s.addNode(node("e"))], [1, (s) => s.moveNote("n1", 5, 5)], [1, (s) => s.moveNote("n1", 6, 6)]], [`+ note n1 @6,6 "hi"`, `+ note n1 @5,5 "hi"`, "+ e agent E @0,0 out out", "+ d agent D @0,0 out out"]],
  ["an edge drawn, with the side it lands on (#168)", [[0, (s) => s.addEdge(wire("c.out>end.result"))], [1, (s) => s.updateEdge(4, { target_side: "top" }, { track: false })]], [`+ c.out>end.result {"target_side":"top"}`]],
];
