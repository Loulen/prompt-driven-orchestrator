import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EditorNodeDef } from "../../pipeline/model/pipeline";
import { useEditStore } from "../../pipeline/store/editStore";
import { drawnPage, play, showTab, type DrawnPage, type Shot } from "../../test/storyboard";
import { carriedPorts, defaultConditionPort, withCarriedPorts } from "../edgePorts";
import { copyBlockOf, recapIntroOf } from "../tour";
import { encodeWhen, requalifyWhen } from "../whenClause";
import { FIRST_PIPELINE_TOUR as TOUR } from "./firstPipeline";

/** An edge is dragged from a card's border: there is no dot nor handle. Interactive is about completion, and Worktree says what its buttons say. */
const RULES = { never: /\b[Dd]ots?\b|\b[Hh]andles?\b|[Oo]pens? a terminal|Run worktree|Isolated worktree/, sentences: 3 };
const MINE = "tutorial-implement-test-k3x9";
const THEIRS = "tutorial-implement-test-zzzz";
const edit = () => useEditStore.getState();

let page: DrawnPage;
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("pdo.tour.identity", "k3x9");
  page = drawnPage("+left-tab-library");
  library(THEIRS);
});
afterEach(() => {
  useEditStore.setState({ openTabs: [], activeTabId: null, pipelines: [], selection: { kind: "none", id: null } });
  vi.restoreAllMocks();
});

const all = (...what: (string | (() => void))[]) => () => what.forEach((w) => (typeof w === "string" ? page.change(w) : w()));
const library = (...ids: string[]) => useEditStore.setState({ pipelines: ids.map((id) => ({ id })) as never });
const agent = (id: string, name: string, more: Partial<EditorNodeDef> = {}): EditorNodeDef => ({ id, name, type: "agent", interactive: false, isolated_worktree: false, inputs: [{ name: "in" }], outputs: [{ name: "out" }], ...more });
const START: EditorNodeDef = { id: "start", name: "Start", type: "start", interactive: false, inputs: [], outputs: [{ name: "user_prompt" }] };
const END: EditorNodeDef = { id: "end", name: "End", type: "end", interactive: false, inputs: [], outputs: [] };
/** The editor opens on a new pipeline: its two markers, and no edge. */
const created = all(() => showTab(undefined, MINE, { name: MINE, variables: {}, nodes: [START, END], edges: [] }), "+toolbar-add +save-button");
const set = (id: string, more: Partial<EditorNodeDef>) => () => edit().updateNode(id, more);
const VERDICT = { name: "out", instructions: "A verdict", frontmatter: { verdict: { type: "enum" as const, allowed: ["pass", "fail"] } } };
const select = (id: string) => () => edit().setSelection({ kind: "node", id });
const selectEdge = (edgeIndex: number) => () => edit().setSelection({ kind: "edge", id: null, edgeIndex });
const draw = (from: string, to: string, port = "out") => () => edit().addEdge({ source: { node: from, port }, target: { node: to, port: "in" } });
const edge = (i: number) => edit().openTabs[0].pipeline.edges[i];
/** The outputs ticked in the edge's inspector, and the condition written there. */
const carry = (i: number, ...ports: string[]) => () => edit().updateEdge(i, { source: withCarriedPorts(edge(i).source, ports), when: requalifyWhen(edge(i).when, carriedPorts(edge(i).source), ports) ?? undefined });
const condition = (i: number, value: string, port?: string) => () => {
  const ports = carriedPorts(edge(i).source);
  edit().updateEdge(i, { when: encodeWhen({ rows: [{ port: port ?? defaultConditionPort(ports), field: "verdict", op: "eq", value }], any: null, kept: {}, source: null }, ports) ?? undefined });
};
const INSPECTOR = "+node-name-input= +node-prompt-input= +node-interactive-toggle +workspace-shared +workspace-isolated +add-output-port +[data-output-index=0]>add-schema-field +[data-output-index=0]>output-schema-editor";
/** Both agents are there, and wired up to the tester. */
const agents = all(created, () => {
  edit().addNode(agent("n1", "implementer", { interactive: true }));
  edit().addNode(agent("n2", "tester", { interactive: true, isolated_worktree: true, outputs: [VERDICT, { name: "image_list", port_type: "image_list", instructions: "The feature" }] }));
}, draw("start", "n1", "user_prompt"), draw("n1", "n2"));
const END_CARD = expect.stringMatching(/^finished: /);
/** The whole pipeline, saved: edge 2 loops back on a failure, edge 3 ends on a pass. */
const built = all(agents, draw("n2", "n1"), condition(2, "fail"), draw("n2", "end"), condition(3, "pass"), () => {
  library(THEIRS, MINE);
  useEditStore.setState((s) => ({ openTabs: s.openTabs.map((tab) => ({ ...tab, dirty: false })) }));
}, `+library-row-${THEIRS} +library-row-${MINE} +validate-button`);

describe("First pipeline", () => {
  it("follows a reader from an empty Library to a validated pipeline, with the slips on the way", () => {
    const { more } = play(TOUR, page, [
      ["", "pipelines-tab: Runs are on the left; pipelines live in the next tab. | left-tab-library |"],
      ["+new-pipeline-button", "new-pipeline: Click the + at the top of the Pipelines list. | new-pipeline-button | Previous"],
      ["+new-pipeline-dialog>new-pipeline-name= +new-pipeline-dialog>new-pipeline-create", "name-pipeline: Paste the name below into the field. | new-pipeline-name | (Next) · Previous · Copy"],
      ["new-pipeline-name=__", "same"],
      [`new-pipeline-name=${MINE}`, "= | = | Next · Previous · Copy"],
      ["Next", "create-pipeline: Click Create. | new-pipeline-create | Previous"],
      [all("-new-pipeline-dialog", created), "open-add-menu: Click the + in the canvas toolbar. | toolbar-add | Previous, off screen"],
      ["+add-menu-node", "choose-node: Pick Node in the menu. | around add-menu-node | Previous"],
      [all("-add-menu-node", () => edit().addNode(agent("n1", "implementer"))), "select-implementer: Click the new card. | node implementer |"],
      [select("start"), "same"],
      [all(select("n1"), INSPECTOR, "node-name-input=implementer"), "name-implementer: It is already called implementer, which is the name this tour uses. | node-name-input | Next · Previous · Copy"],
      ["node-name-input=", "= | = | (Next) · Previous · Copy"],
      ["node-name-input=implementer", "= | = | Next · Previous · Copy"],
      ["Next", "implementer-interactive: Turn on Interactive. | node-interactive-toggle | Previous"],
      [set("n1", { interactive: true }), "implementer-worktree: It is already on Shared, under Worktree, the default for a new node. | workspace-shared | Next · Previous"],
      ["Next", "implementer-prompt: Paste the block below into Prompt. | node-prompt-input | (Next) · Previous · Copy"],
      ["node-prompt-input=Implement_it", "= | = | Next · Previous · Copy"],
      ["Next", "implementer-out: Open Expected content on the out port and paste the block below. | [data-output-index=0] | (Next) · Previous · Copy"],
      [set("n1", { outputs: [] }), "same"],
      [set("n1", { outputs: [{ name: "out", instructions: "  " }] }), "same"],
      [set("n1", { outputs: [{ name: "out", instructions: "Test results" }] }), "= | = | Next · Previous · Copy"],
      ["Next", "open-add-menu-2: Open the + menu again. | toolbar-add | Previous"],
      ["+add-menu-node", "choose-node-2: Pick Node. | around add-menu-node | ="],
      [all("-add-menu-node", () => edit().addNode(agent("n2", "implementer-2"))), "select-tester: Click the new card so the inspector follows it. | node implementer-2 |"],
      [all(select("n2"), "node-name-input=implementer-2 node-prompt-input="), "name-tester: Replace the name with the block below, then press Next. | node-name-input | (Next) · Previous · Copy"],
      [all(set("n2", { name: "tester" }), "node-name-input=tester_"), "= | = | Next · Previous · Copy"],
      ["Next", "tester-interactive: Turn on Interactive. | node-interactive-toggle | Previous"],
      [set("n2", { interactive: true }), "tester-worktree: Pick Isolated, under Worktree. | workspace-isolated | ="],
      [set("n2", { isolated_worktree: true }), "tester-prompt: Paste the block below into Prompt. | node-prompt-input | (Next) · Previous · Copy"],
      ["node-prompt-input=Review_it", "= | = | Next · Previous · Copy"],
      ["Next", "tester-out: Open Expected content on out and paste the block below. | [data-output-index=0] | (Next) · Previous · Copy"],
      [set("n2", { outputs: [] }), "same"],
      [set("n2", { outputs: [{ name: "out", instructions: "A verdict" }] }), "= | = | Next · Previous · Copy"],
      ["Next", "tester-verdict: Add a field named verdict, set its type to enum, and allow pass and fail. | [data-output-index=0]>add-schema-field | Previous"],
      [set("n2", { outputs: [{ ...VERDICT, frontmatter: { field: { type: "string" } } }] }), "= | [data-output-index=0]>output-schema-editor | ="],
      [set("n2", { outputs: [{ ...VERDICT, frontmatter: { verdict: { type: "enum", allowed: ["pass"] } } }] }), "same"],
      [set("n2", { outputs: [{ ...VERDICT, frontmatter: { verdict: { type: "enum", allowed: ["fail"] } } }] }), "same"],
      [set("n2", { outputs: [{ ...VERDICT, frontmatter: { verdict: { type: "string", allowed: ["pass", "fail"] } } }] }), "same"],
      [set("n2", { outputs: [VERDICT] }), "add-image-port: Click + Add on Outputs. | add-output-port | ="],
      [all(set("n2", { outputs: [VERDICT, { name: "out-2" }] }), "+[data-output-index=1]"), "name-image-port: Type image_list as the new port's name and press Enter, then pick Image List as its Type. The name applies on Enter. | [data-output-index=1] | Previous · Copy"],
      ["+[data-output-notices-index=1]", "= | [data-output-index=1], [data-output-notices-index=1] | ="],
      ["-[data-output-notices-index=1]", "= | [data-output-index=1] | ="],
      [set("n2", { outputs: [VERDICT, { name: "image_list" }] }), "same"],
      [set("n2", { outputs: [VERDICT, { name: "image_list", port_type: "image_list" }] }), "image-port-expected: Open Expected content on image_list and paste the block below. | = | (Next) · Previous · Copy"],
      [set("n2", { outputs: [VERDICT, { name: "image_list", port_type: "image_list", instructions: "The feature" }] }), "= | = | Next · Previous · Copy"],
      ["Next", "edge-start-implementer: Press anywhere on the border of the Start marker (it glows amber) and drag onto implementer. | node Start, node implementer | Previous"],
      [draw("start", "n2", "user_prompt"), "same"],
      [all(() => edit().deleteEdge(0), draw("start", "n1", "user_prompt")), "edge-implementer-tester: Now press on the border of the implementer's card and drag onto tester. | node implementer, node tester | ="],
      [draw("n1", "n2"), "edge-tester-implementer: Now press on the border of the tester's card and drag onto implementer. A new edge carries the tester's first output, out — not image_list, the screenshot, which has no verdict to route on. | node tester, node implementer | ="],
      [draw("n2", "n1", "image_list"), "edge-tester-implementer: This edge carries image_list, not out. | edge tester(image_list)→implementer | ="],
      [all(selectEdge(2), "+outputs-section +when-editor"), "edge-tester-implementer: Tick out in the Outputs section on the right. | outputs-section | ="],
      [carry(2, "out", "image_list"), "select-loop-edge: The edge is already selected. | edge tester(out,image_list)→implementer | Next · Previous"],
      ["Next", "loop-condition: Add the condition verdict = fail. | when-editor | Previous"],
      [condition(2, "pass"), "loop-condition: Not there yet: the condition must read verdict = fail, on the out output. | = | ="],
      [condition(2, "fail", "image_list"), "same"],
      [condition(2, "fail"), "edge-tester-end: Press on the border of the tester's card again and drag onto the End marker. Again the edge carries out, the first output: the condition below it reads the verdict in out's frontmatter. | node tester, node End | ="],
      [draw("n2", "end"), "select-end-edge: Click that last edge. | edge tester(out)→End | ="],
      [selectEdge(3), "end-condition: Add the condition verdict = pass. | when-editor | ="],
      [condition(3, "pass"), "save: Click Save. | save-button | ="],
      ["Previous", "end-condition: Already set: the condition reads verdict = pass. | when-editor | Next · Previous"],
      ["Previous", "select-end-edge: The edge is already selected. | edge tester(out)→End | ="],
      ["Previous", "edge-tester-end: Press on the border of the tester's card again and drag onto the End marker. Again the edge carries out, the first output: the condition below it reads the verdict in out's frontmatter. | node tester, node End | ="],
      ["Previous", "loop-condition: Already set: the condition reads verdict = fail. | edge tester(out,image_list)→implementer | ="],
      ["Next", "edge-tester-end: Press on the border of the tester's card again and drag onto the End marker. Again the edge carries out, the first output: the condition below it reads the verdict in out's frontmatter. | node tester, node End | ="],
      ["Next", "select-end-edge: The edge is already selected. | edge tester(out)→End | ="],
      ["Next", "end-condition: Already set: the condition reads verdict = pass. | when-editor | ="],
      ["Next", "save: Click Save. | save-button | Previous"],
      ["+save-version-modal", "save: Click Save in the window. | around save-version-modal | ="],
      [all("-save-version-modal", () => library(THEIRS, MINE), `+validate-button +library-row-${THEIRS} +library-row-${MINE}`), "save: Click Save. | save-button | ="],
      [() => useEditStore.setState((s) => ({ openTabs: s.openTabs.map((tab) => ({ ...tab, dirty: false })) })), "validate: Click Validate, next to Save. | validate-button | Previous · Skip"],
      ["Previous", "save: Saved: the pipeline is in your Library as a version. | save-button | Next · Previous"],
      ["Next", "validate: Click Validate, next to Save. | validate-button | Previous · Skip"],
      ["+toolbar-validation-indicator[data-validation=none] +validate-pipeline-modal", "validate: Tick All projects, or the projects that should see it, then Save validation. | around validate-pipeline-modal | ="],
      ["-toolbar-validation-indicator +toolbar-validation-indicator[data-validation=projects]", "same"],
      ["-validate-pipeline-modal", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-tutorial-implement-test-k3x9 | ="],
      ["Previous", "validate: Validated: New Run offers it to the projects you chose. | validate-button | Next · Previous · Skip"],
      ["Next", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-tutorial-implement-test-k3x9 | Previous · Skip"],
      ["+confirm-delete-modal", "keep-or-delete: Delete removes the YAML and its prompt files from disk, for good. | confirm-delete-modal | ="],
      ["-confirm-delete-modal", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-tutorial-implement-test-k3x9 | ="],
      [all(`-library-row-${MINE}`, () => library(THEIRS)), "finished: implementer, agent in the Run's own worktree (Shared), implements the request and runs the tests; interactive, so it completes only on your go.; tester, agent in its own worktree (Isolated), also interactive, returns a verdict (pass | fail) and an annotated screenshot.; Start, hands your prompt to implementer, the node every Run of it starts with.; Loop, tester → implementer when verdict = fail; tester → End when verdict = pass.; Validate, New Run offers it to the projects you validated it for; until then it is a test pipeline, behind Show test pipelines."],
    ], RULES);
    expect(more).toMatchObject({
      "name-pipeline": ["The name becomes the YAML file in your Library; the four characters at the end are this browser's, so it never collides with someone else's."],
      "name-image-port": ["A typed port is what lets the UI show the screenshots instead of a path.", "Escape in the field drops what you typed, and a second Escape closes the tour."],
      "keep-or-delete": ["Skip keeps it.", "Cancel leaves the row alone, and Skip ends the tour without deleting anything."],
    });
    expect(edit().openTabs[0].pipeline.edges.map((e) => e.when)).toEqual([undefined, undefined, { "out.verdict": { eq: "fail" } }, { verdict: { eq: "pass" } }]);
  });

  it.each<[string, string, () => void, Shot[]]>([
    ["Enter in the field creates the pipeline", "name-pipeline", all("+new-pipeline-button +new-pipeline-dialog>new-pipeline-name="), [["", "name-pipeline: Paste the name below into the field. | new-pipeline-name | (Next) · Previous · Copy"],
      [all("-new-pipeline-dialog", created), "create-pipeline: Already created: the file is written and open in the editor, with a Start and an End marker already in place. | nothing | Next"],
      ["20s", "same"]]],
    ["the dialog is closed before the name", "name-pipeline", all("+new-pipeline-button +new-pipeline-dialog>new-pipeline-name="), [["", "name-pipeline: Paste the name below into the field. | new-pipeline-name | (Next) · Previous · Copy"],
      ["-new-pipeline-dialog", "= | nothing | Previous · Copy"],
      ["6s", "stopped on name-pipeline: waited for the Name field of the New Pipeline dialog | The dialog was closed before the name was entered."]]],
    ["the name is taken", "create-pipeline", all("+new-pipeline-dialog>new-pipeline-name=taken +new-pipeline-dialog>new-pipeline-create"), [["", "create-pipeline: Click Create. | new-pipeline-create | Previous"],
      ["+new-pipeline-error:already_exists", "stopped on create-pipeline: The pipeline could not be created, already exists | You may already have a tutorial-implement-test-k3x9 from a previous run of this tour — open it from the Pipelines list, or delete it and start the tour again."]]],
    ["the pane is closed on the new output", "name-image-port", all(agents, set("n2", { outputs: [VERDICT, { name: "out-2" }] })), [["", "name-image-port: Type image_list as the new port's name and press Enter, then pick Image List as its Type. The name applies on Enter. | nothing | Previous, off screen · Copy"],
      ["4s", "same"],
      ["2s", "stopped on name-image-port: waited for the second output of the tester | This usually means the node was deselected or the pane was closed."]]],
    ["an edge that carries the screenshot stays beside the right one", "select-loop-edge", all(agents, draw("n2", "n1", "image_list"), draw("n2", "n1"), "+when-editor"), [["", "select-loop-edge: Click the edge you just drew. | edge tester(out)→implementer | Previous"],
      [selectEdge(2), "same"],
      [selectEdge(3), "loop-condition: Add the condition verdict = fail. | when-editor | ="]]],
    ["the edge to End is drawn without out", "edge-tester-end", all(agents, draw("n2", "n1"), "+outputs-section +when-editor"), [["", "edge-tester-end: Press on the border of the tester's card again and drag onto the End marker. Again the edge carries out, the first output: the condition below it reads the verdict in out's frontmatter. | node tester, node End | Previous"],
      [draw("n2", "end", "image_list"), "edge-tester-end: This edge carries image_list, not out. | edge tester(image_list)→End | ="],
      [selectEdge(2), "same"],
      [selectEdge(3), "edge-tester-end: Tick out in the Outputs section on the right. | outputs-section | ="],
      [carry(3, "out", "image_list"), "select-end-edge: The edge is already selected. | edge tester(out,image_list)→End | Next · Previous"],
      ["Next", "end-condition: Add the condition verdict = pass. | when-editor | Previous"],
      [condition(3, "pass"), "save: Click Save. | save-button | ="]]],
    ["out and the screenshot are ticked after the condition is written", "loop-condition", all(agents, draw("n2", "n1"), condition(2, "fail"), carry(2, "out", "image_list")), [["", "loop-condition: Already set: the condition reads verdict = fail. | edge tester(out,image_list)→implementer | Next · Previous"]]],
    ["the loop's condition is gone, and another edge is selected", "loop-condition", all(built, "+when-editor", () => edit().updateEdge(2, { when: undefined }), selectEdge(3)), [["", "loop-condition: Click the edge first, then add the condition verdict = fail in its inspector. | edge tester(out)→implementer | Previous"],
      [selectEdge(2), "loop-condition: Add the condition verdict = fail. | when-editor | ="]]],
    ["the node is deleted while it is set up", "implementer-interactive", all(created, () => edit().addNode(agent("n1", "implementer")), select("n1"), INSPECTOR), [["", "implementer-interactive: Turn on Interactive. | node-interactive-toggle | Previous"],
      [all(() => edit().deleteNode("n1"), "-node-interactive-toggle"), "= | nothing | ="],
      ["6s", "stopped on implementer-interactive: waited for the Interactive toggle |"]]],
    ["the node works in a worktree of its own", "implementer-worktree", all(created, () => edit().addNode(agent("n1", "implementer", { isolated_worktree: true })), select("n1"), INSPECTOR), [["", expect.stringMatching(/ \| workspace-shared \| Previous$/)],
      [set("n1", { isolated_worktree: false }), "implementer-prompt: Paste the block below into Prompt. | node-prompt-input | (Next) · Previous · Copy"]]],
    ["the pipeline is closed while it is wired", "edge-tester-end", all(agents, draw("n2", "n1")), [["", "edge-tester-end: Press on the border of the tester's card again and drag onto the End marker. Again the edge carries out, the first output: the condition below it reads the verdict in out's frontmatter. | node tester, node End | Previous"],
      [() => useEditStore.setState({ openTabs: [], activeTabId: null }), "= | nothing |"],
      ["6s", "stopped on edge-tester-end: waited for the tester card and the End marker |"]]],
    ["the loop's edge is gone", "loop-condition", agents, [["", "loop-condition: Click the edge first, then add the condition verdict = fail in its inspector. | nothing |"],
      ["6s", "stopped on loop-condition: waited for the edge and its When editor | The edge was deleted before the condition was saved."]]],
    ["validated for everyone", "validate", built, [["", "validate: Click Validate, next to Save. | validate-button | Previous · Skip"],
      ["+toolbar-validation-indicator[data-validation=all]", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-tutorial-implement-test-k3x9 | ="]]],
    ["kept, not validated", "validate", built, [["", "validate: Click Validate, next to Save. | validate-button | Previous · Skip"],
      ["Skip", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-tutorial-implement-test-k3x9 | ="],
      ["Skip", END_CARD]]],
    ["deleted with its tab, no other is open", "keep-or-delete", built, [["", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-tutorial-implement-test-k3x9 | Previous · Skip"],
      [() => (library(THEIRS), useEditStore.setState({ openTabs: [], activeTabId: null })), END_CARD]]],
    ["deleted with its tab, the neighbour's is open", "keep-or-delete", built, [["", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-tutorial-implement-test-k3x9 | Previous · Skip"],
      [() => (library(THEIRS), showTab(undefined, THEIRS, { nodes: [], edges: [] })), END_CARD]]],
    ["the reader gave it another name", "keep-or-delete", all(built, () => (library(THEIRS, "my-own"), useEditStore.setState((s) => ({ activeTabId: "my-own", openTabs: s.openTabs.map((tab) => ({ ...tab, id: "my-own" })) }))), "+library-row-my-own"), [["", "keep-or-delete: The row is yours now: open it again later, or use its trash to remove it. | library-row-my-own | Previous · Skip"],
      [() => library(THEIRS), END_CARD]]],
  ])("%s", (_, from, before, shots) => {
    before();
    play(TOUR, page, shots, { from, ...RULES });
  });

  it("gives what to paste, with the name of this browser's pipeline", () => {
    expect(TOUR.steps.flatMap((step) => (step.advanceHint ? [`${step.id} ${step.advanceHint}`] : []))).toEqual(["validate advances once validated"]);
    // A field that leaves with its node says so.
    expect(TOUR.steps.filter((step) => step.failureHint === "This usually means the node was deselected or the pane was closed.").map((step) => step.id)).toEqual(["name-implementer", "implementer-prompt", "name-tester", "tester-prompt", "name-image-port"]);
    const paste = Object.fromEntries(TOUR.steps.flatMap((step) => (copyBlockOf(step) ? [[step.id, copyBlockOf(step)]] : [])));
    expect({ ...paste, recap: recapIntroOf(TOUR, page.see(null).app) }).toEqual({
      "name-pipeline": MINE,
      "name-implementer": "implementer",
      "implementer-prompt": "Implement what the user asked for, then run the project's tests.\nWrite the test results and a mermaid diagram of your change into your output file.",
      "implementer-out": "Test results and a mermaid diagram of the change",
      "name-tester": "tester",
      "tester-prompt": "Review the implementer's change and exercise the feature yourself.\nPut verdict: pass in your output's frontmatter when it holds up, verdict: fail otherwise, and attach an annotated screenshot.",
      "tester-out": "A short verdict, and what failed if anything did",
      "name-image-port": "image_list",
      "image-port-expected": "Annotated screenshot of the feature",
      recap: `You built ${MINE} and saved it to your Library. Here is what it does:`,
    });
  });
});
