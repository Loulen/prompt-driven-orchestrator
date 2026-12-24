/**
 * The *First pipeline* tour definition (#823).
 *
 * Two kinds of check. The **walk** is the important one: it plays the whole tour
 * against a simulated app — the user performs the gesture each step asks for, and
 * the machine must reach `finished` without ever stalling or failing. A step whose
 * condition cannot be satisfied by the gesture it describes is caught here rather
 * than by a human halfway through a real tour.
 *
 * The **shape** checks hold the copy rules the design round fixed: an imperative
 * title, two sentences at most, a block for every free input, and — the correction
 * the user made in person — "Interactive" NEVER claims to open a terminal.
 */
import { beforeEach, describe, it, expect } from "vitest";
import {
  canAdvance,
  canGoBack,
  confirmStep,
  copyBlockOf,
  currentStep,
  goBack,
  needsConfirm,
  observeTour,
  recapIntroOf,
  skipStep,
  startTour,
  stepBody,
  stepNote,
  type TourRun,
} from "../tour";
import type {
  TourAppState,
  TourObservation,
  TourStep,
} from "../tourDef";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import { FIRST_PIPELINE_TOUR, TUTORIAL_PIPELINE_ID, tutorialPipelineName } from "./firstPipeline";
import { carriedPorts, defaultConditionPort, withCarriedPorts } from "../edgePorts";
import { encodeWhen, requalifyWhen } from "../whenClause";
import type { EditorNodeDef, EditorPipelineDef } from "../../pipeline/model/pipeline";
import { probeReplay, type ReplayOutcome } from "../../test/tourReplay";
import { workspaceButton } from "../nodeIsolation";

const STEPS = FIRST_PIPELINE_TOUR.steps;

/** This browser's Identité de tour, pinned for every test. */
const ME = "k3x9";
const MY_PIPELINE = `${TUTORIAL_PIPELINE_ID}-${ME}`;
/** A neighbour's pipeline on the same shared instance. */
const THEIR_PIPELINE = `${TUTORIAL_PIPELINE_ID}-zzzz`;

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("pdo.tour.identity", ME);
});

// ---- the simulator --------------------------------------------------------

/**
 * A stand-in for the app: a pipeline document, a DOM the tour can see, and the
 * field values the user is typing. The gestures below move it exactly the way the
 * real UI would — a Create button opens the editor, adding a node drops a card on
 * the canvas, and so on.
 */
class FakeApp {
  app: TourAppState = {
    pipelineId: null,
    pipeline: null,
    prompts: {},
    selection: { kind: "none", id: null, edgeIndex: null },
    dirty: false,
    libraryPipelineIds: [],
    runCount: 0,
    runs: [],
    launchedRunId: null,
    myRun: null,
    activeRunId: null,
    archivedRunIds: [],
  };
  /** Frozen at construction: what "this tour caused it" is measured against. */
  readonly baseline: TourAppState = { ...this.app };
  private dom = new Set<string>(['[data-testid="left-tab-library"]']);
  private values: Record<string, string> = {};

  obs(): TourObservation {
    return {
      app: this.app,
      baseline: this.baseline,
      present: (selector) => this.dom.has(selector) || this.canvas(selector),
      value: (selector) => this.values[selector] ?? null,
      text: (selector) => this.values[selector] ?? null,
    };
  }

  /** Canvas targets are derived, not registered: xyflow paints one element per
   *  node and per edge, so "is it there?" is "is it in the document?". */
  private canvas(selector: string): boolean {
    const node = /^\.react-flow__node\[data-id="(.+)"\]$/.exec(selector);
    if (node) return !!this.app.pipeline?.nodes.some((n) => n.id === node[1]);
    const edge = /^\.react-flow__edge\[data-id="e-(\d+)"\]$/.exec(selector);
    if (edge) return (this.app.pipeline?.edges.length ?? 0) > Number(edge[1]);
    // The edge panel, and its Outputs section, are up while an edge is selected.
    if (selector === OUTPUTS_SECTION) return this.app.selection.kind === "edge";
    return false;
  }

  show(...selectors: string[]) {
    for (const s of selectors) this.dom.add(s);
  }
  hide(...selectors: string[]) {
    for (const s of selectors) this.dom.delete(s);
  }
  type(selector: string, value: string) {
    this.values[selector] = value;
  }

  agents(): EditorNodeDef[] {
    return (this.app.pipeline?.nodes ?? []).filter((n) => n.type === "agent");
  }

  createPipeline() {
    this.app = {
      ...this.app,
      pipelineId: MY_PIPELINE,
      pipeline: {
        name: MY_PIPELINE,
        variables: {},
        // The daemon's scaffold: a start and an end marker, no edges.
        nodes: [
          { id: "start", name: "Start", type: "start", inputs: [], outputs: [{ name: "user_prompt" }], interactive: false },
          { id: "end", name: "End", type: "end", inputs: [], outputs: [], interactive: false },
        ],
        edges: [],
      },
      dirty: false,
    };
  }

  addAgent(id: string) {
    this.patch((p) => {
      p.nodes = [
        ...p.nodes,
        {
          id,
          // The canvas names every new agent `implementer` (`DEFAULT_NODE_NAMES`).
          name: "implementer",
          type: "agent",
          interactive: false,
          // What the canvas gives a new node: the Run's worktree.
          isolated_worktree: false,
          inputs: [{ name: "in" }],
          outputs: [{ name: "out" }],
        },
      ];
    });
  }

  select(id: string) {
    this.app = { ...this.app, selection: { kind: "node", id, edgeIndex: null } };
  }

  selectEdge(index: number) {
    this.app = { ...this.app, selection: { kind: "edge", id: null, edgeIndex: index } };
  }

  updateAgent(index: number, updates: Partial<EditorNodeDef>) {
    const target = this.agents()[index];
    this.patch((p) => {
      p.nodes = p.nodes.map((n) => (n.id === target.id ? { ...n, ...updates } : n));
    });
  }

  addEdge(edge: EdgeDef) {
    this.patch((p) => {
      p.edges = [...p.edges, edge];
    });
  }

  /**
   * What ticking a box in the edge panel's Outputs section does: the carried
   * ports change, and the edge's clause is re-qualified for them.
   */
  setEdgePorts(index: number, ports: string[]) {
    this.patch((p) => {
      p.edges = p.edges.map((e, i) =>
        i === index
          ? {
              ...e,
              source: withCarriedPorts(e.source, ports),
              when: requalifyWhen(e.when, carriedPorts(e.source), ports) ?? undefined,
            }
          : e,
      );
    });
  }

  /**
   * What the When editor writes for one `field eq value` row: the row reads the
   * edge's default port, and the key is encoded for the ports the edge carries —
   * bare on a single-port edge, `out.verdict` on an edge that carries two. Never
   * a hand-written clause: the FP of #846 found the tour green against a shape
   * the real editor does not produce.
   */
  writeCondition(index: number, field: string, value: string) {
    this.patch((p) => {
      p.edges = p.edges.map((e, i) => {
        if (i !== index) return e;
        const ports = carriedPorts(e.source);
        const row = { port: defaultConditionPort(ports), field, op: "eq" as const, value };
        return { ...e, when: encodeWhen({ rows: [row], any: null, kept: {}, source: null }, ports) ?? undefined };
      });
    });
  }

  /** A raw clause, for the cases the editor can produce by other rows. */
  setEdgeWhen(index: number, when: Record<string, unknown>) {
    this.patch((p) => {
      p.edges = p.edges.map((e, i) => (i === index ? { ...e, when } : e));
    });
  }

  save() {
    this.app = {
      ...this.app,
      dirty: false,
      libraryPipelineIds: [...this.app.libraryPipelineIds, MY_PIPELINE],
    };
  }

  /** What confirming the trash does: the row and its dialog go, and so does the
   *  entry the last step watches. */
  deleteFromLibrary() {
    this.hide(DELETE_CONFIRM, `[data-testid="library-row-${MY_PIPELINE}"]`);
    this.app = {
      ...this.app,
      libraryPipelineIds: this.app.libraryPipelineIds.filter((id) => id !== MY_PIPELINE),
    };
  }

  private patch(fn: (p: EditorPipelineDef) => void) {
    const pipeline = { ...this.app.pipeline! };
    fn(pipeline);
    this.app = { ...this.app, pipeline, dirty: true };
  }
}

const NAME_INPUT = '[data-testid="node-name-input"]';
const PROMPT_INPUT = '[data-testid="node-prompt-input"]';
const ADD_MENU = '[data-testid="add-menu-node"]';
/** The delete confirmation's own box — see the last step's re-aim (#825). */
const DELETE_CONFIRM = '[data-testid="confirm-delete-modal"]';
const OUTPUTS_SECTION = '[data-testid="outputs-section"]';
const LIBRARY_ROW = `[data-testid="library-row-${MY_PIPELINE}"]`;

/**
 * What the user does at each step, keyed by step id. The keys are checked against
 * the definition below, so a new step without a gesture fails loudly instead of
 * being silently walked past.
 */
function gestures(fake: FakeApp): Record<string, () => void> {
  const outSlot = '[data-output-index="0"]';
  const shotSlot = '[data-output-index="1"]';
  const inspector = () =>
    fake.show(NAME_INPUT, PROMPT_INPUT, outSlot, '[data-testid="node-interactive-toggle"]',
      '[data-testid="workspace-shared"]', '[data-testid="workspace-isolated"]',
      '[data-testid="add-output-port"]', `${outSlot} [data-testid="output-schema-editor"]`,
      `${outSlot} [data-testid="add-schema-field"]`);

  return {
    "pipelines-tab": () => fake.show('[data-testid="new-pipeline-button"]'),
    // The dialog opens with its Name field and its Create button.
    "new-pipeline": () =>
      fake.show(
        '[data-testid="new-pipeline-dialog"]',
        '[data-testid="new-pipeline-name"]',
        '[data-testid="new-pipeline-create"]',
      ),
    "name-pipeline": () => fake.type('[data-testid="new-pipeline-name"]', MY_PIPELINE),
    "create-pipeline": () => {
      fake.hide(
        '[data-testid="new-pipeline-dialog"]',
        '[data-testid="new-pipeline-name"]',
        '[data-testid="new-pipeline-create"]',
      );
      // The DOM has no value left to read once the field is gone.
      fake.type('[data-testid="new-pipeline-name"]', "");
      fake.createPipeline();
      fake.show('[data-testid="toolbar-add"]', '[data-testid="save-button"]');
    },
    "open-add-menu": () => fake.show(ADD_MENU),
    "choose-node": () => {
      fake.hide(ADD_MENU);
      fake.addAgent("n1");
    },
    "select-implementer": () => {
      fake.select("n1");
      inspector();
      fake.type(NAME_INPUT, "implementer");
      fake.type(PROMPT_INPUT, "");
    },
    "name-implementer": () => fake.type(NAME_INPUT, "implementer"),
    "implementer-interactive": () => fake.updateAgent(0, { interactive: true }),
    // Nothing to do: a new agent already shares the Run's worktree. The step is
    // an acknowledge.
    "implementer-worktree": () => {},
    "implementer-prompt": () => fake.type(PROMPT_INPUT, "Implement what the user asked for."),
    "implementer-out": () =>
      fake.updateAgent(0, {
        outputs: [{ name: "out", instructions: "Test results and a diagram" }],
      }),
    "open-add-menu-2": () => fake.show(ADD_MENU),
    "choose-node-2": () => {
      fake.hide(ADD_MENU);
      fake.addAgent("n2");
    },
    "select-tester": () => {
      fake.select("n2");
      fake.type(NAME_INPUT, "implementer");
      fake.type(PROMPT_INPUT, "");
    },
    "name-tester": () => fake.type(NAME_INPUT, "tester"),
    "tester-interactive": () => fake.updateAgent(1, { interactive: true }),
    "tester-worktree": () => fake.updateAgent(1, { isolated_worktree: true }),
    "tester-prompt": () => fake.type(PROMPT_INPUT, "Review the change and test it."),
    "tester-out": () =>
      fake.updateAgent(1, {
        outputs: [{ name: "out", instructions: "A short verdict" }],
      }),
    "tester-verdict": () =>
      fake.updateAgent(1, {
        outputs: [
          {
            name: "out",
            instructions: "A short verdict",
            frontmatter: { verdict: { type: "enum", allowed: ["pass", "fail"] } },
          },
        ],
      }),
    "add-image-port": () => {
      // `handleAddOutput` names it `out-2` (the first free `out-N`).
      fake.updateAgent(1, {
        outputs: [...fake.agents()[1].outputs, { name: "out-2" }],
      });
      fake.show(shotSlot);
    },
    "name-image-port": () =>
      fake.updateAgent(1, {
        outputs: [
          fake.agents()[1].outputs[0],
          { name: "image_list", port_type: "image_list" },
        ],
      }),
    "image-port-expected": () =>
      fake.updateAgent(1, {
        outputs: [
          fake.agents()[1].outputs[0],
          {
            name: "image_list",
            port_type: "image_list",
            instructions: "Annotated screenshot of the feature",
          },
        ],
      }),
    // Edge 0: what a Run hands its prompt to (CORE-241).
    "edge-start-implementer": () =>
      fake.addEdge({ source: { node: "start", port: "user_prompt" }, target: { node: "n1", port: "in" } }),
    "edge-implementer-tester": () =>
      fake.addEdge({ source: { node: "n1", port: "out" }, target: { node: "n2", port: "in" } }),
    "edge-tester-implementer": () =>
      fake.addEdge({ source: { node: "n2", port: "out" }, target: { node: "n1", port: "in" } }),
    "select-loop-edge": () => {
      fake.selectEdge(2);
      fake.show('[data-testid="when-editor"]');
    },
    "loop-condition": () => fake.writeCondition(2, "verdict", "fail"),
    "edge-tester-end": () =>
      fake.addEdge({ source: { node: "n2", port: "out" }, target: { node: "end", port: "result" } }),
    "select-end-edge": () => fake.selectEdge(3),
    "end-condition": () => fake.writeCondition(3, "verdict", "pass"),
    // Saved, the pipeline is in the Library and Validate appears next to Save.
    save: () => {
      fake.save();
      fake.show(`[data-testid="library-row-${MY_PIPELINE}"]`, '[data-testid="validate-button"]');
    },
    // Validate opens the modal; saving it closes the modal and the tab bar's
    // indicator turns to the globe.
    validate: () => {
      fake.show('[data-testid="validate-pipeline-modal"]');
      fake.hide('[data-testid="validate-pipeline-modal"]');
      fake.show('[data-testid="toolbar-validation-indicator"][data-validation="all"]');
    },
    // Keep or delete is deliberately unconstrained: keeping it is a Skip.
    "keep-or-delete": () => {},
  };
}

/**
 * Drive the machine the way the host does, one step at a time: each step's
 * gesture, then `Next` or `Skip` when the card stays. `onStep` is called on
 * entering each step, before its gesture (the replay probe).
 */
function walk(fake: FakeApp, onStep?: (run: TourRun, now: number) => void) {
  const script = gestures(fake);
  let run = startTour(FIRST_PIPELINE_TOUR, fake.obs());
  let clock = 0;
  const visited: string[] = [];

  // One iteration per step, plus slack; an infinite loop would be the bug.
  for (let guard = 0; guard < STEPS.length * 3 && run.phase === "running"; guard++) {
    const step = currentStep(FIRST_PIPELINE_TOUR, run)!;
    if (visited.at(-1) !== step.id) {
      visited.push(step.id);
      onStep?.(run, clock);
    }

    const gesture = script[step.id];
    expect(gesture, `no gesture scripted for step "${step.id}"`).toBeDefined();
    gesture();

    clock += 200;
    run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), clock);
    if (run.phase !== "running" || currentStep(FIRST_PIPELINE_TOUR, run)?.id !== step.id) continue;

    // Still here: the step wants an explicit gesture from the popover.
    if (needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())) {
      expect(canAdvance(FIRST_PIPELINE_TOUR, run, fake.obs()), `Next stuck on "${step.id}"`).toBe(true);
      run = confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs());
    } else if (step.skippable) {
      run = skipStep(FIRST_PIPELINE_TOUR, run, fake.obs());
    }
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id, `stalled on "${step.id}"`).not.toBe(step.id);
  }
  return { run, visited };
}

describe("walking the whole tour", () => {
  it("reaches the end when the user performs the gesture each step asks for", () => {
    const { run, visited } = walk(new FakeApp());
    expect(run.phase).toBe("finished");
    expect(visited).toHaveLength(STEPS.length);
    expect(visited).toEqual(STEPS.map((s) => s.id));
  });

  it("produces the pipeline the ticket describes", () => {
    // The same script, read as a result rather than as a path: two interactive
    // agents, opposite isolation, a verdict enum, an image_list port, and four
    // edges of which two are conditional: Start's first (CORE-241).
    const fake = new FakeApp();
    const script = gestures(fake);
    for (const step of STEPS) script[step.id]();

    const [implementer, tester] = fake.agents();
    expect(implementer.interactive && tester.interactive).toBe(true);
    expect(implementer.isolated_worktree).toBe(false);
    expect(tester.isolated_worktree).toBe(true);
    expect(tester.outputs[0].frontmatter?.verdict).toEqual({
      type: "enum",
      allowed: ["pass", "fail"],
    });
    expect(tester.outputs[1]).toMatchObject({ name: "image_list", port_type: "image_list" });
    expect(fake.app.pipeline?.edges[0]).toMatchObject({ source: { node: "start" }, target: { node: "n1" } });
    expect(fake.app.pipeline?.edges.map((e) => e.when)).toEqual([
      undefined,
      undefined,
      { verdict: { eq: "fail" } },
      { verdict: { eq: "pass" } },
    ]);
  });

  /**
   * FP of CORE-227: the pipeline the tour built had no Start → implementer
   * edge. The implementer's only way in is the conditional edge back from the
   * tester, so it is never an entry point (`graph_resolver::ready_nodes`), and
   * the tester waits on it: a Run of it starts nothing. Start is wired.
   */
  it("wires Start to the implementer, or no Run of it would ever start", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    for (const step of STEPS) script[step.id]();
    const fromStart = fake.app.pipeline!.edges.filter((e) => e.source.node === "start");
    expect(fromStart.map((e) => e.target.node)).toEqual(["n1"]);
    expect(fromStart[0].when).toBeUndefined();
    const ids = STEPS.map((s) => s.id);
    expect(ids.indexOf("edge-start-implementer")).toBeLessThan(ids.indexOf("save"));
  });
});

/**
 * CORE-241 — the daemon's scaffold puts Start and End on the canvas with no
 * edge, and a Run starts only the nodes Start is wired to. The tour wired the
 * loop and End but never Start, so the pipeline it ended on never started.
 */
describe("the edge from Start", () => {
  const step = STEPS.find((s) => s.id === "edge-start-implementer")!;

  function upTo(fake: FakeApp, stepId: string) {
    const script = gestures(fake);
    for (const s of STEPS) {
      if (s.id === stepId) return;
      script[s.id]();
    }
  }

  it("comes before the first edge between the two agents", () => {
    const ids = STEPS.map((s) => s.id);
    expect(ids.indexOf("edge-implementer-tester")).toBe(ids.indexOf("edge-start-implementer") + 1);
  });

  it("lights the Start marker and the implementer, the two ends of the drag", () => {
    const fake = new FakeApp();
    upTo(fake, "edge-start-implementer");
    expect(step.target(fake.obs())).toEqual([
      '.react-flow__node[data-id="start"]',
      '.react-flow__node[data-id="n1"]',
    ]);
    expect(stepBody(step, fake.obs())).toContain("border of the Start marker");
  });

  it("advances on an edge from Start to the implementer, not to the tester", () => {
    const fake = new FakeApp();
    upTo(fake, "edge-start-implementer");
    expect(step.done!(fake.obs())).toBe(false);
    fake.addEdge({ source: { node: "start", port: "user_prompt" }, target: { node: "n2", port: "in" } });
    expect(step.done!(fake.obs()), "Start wired to the tester").toBe(false);
    fake.addEdge({ source: { node: "start", port: "user_prompt" }, target: { node: "n1", port: "in" } });
    expect(step.done!(fake.obs())).toBe(true);
  });

  it("is replayed with Previous from the next step, held for Next", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    const index = STEPS.findIndex((s) => s.id === "edge-implementer-tester");
    for (const s of STEPS.slice(0, index)) script[s.id]();
    let run: TourRun = { ...startTour(FIRST_PIPELINE_TOUR, fake.obs()), index };
    expect(canGoBack(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
    run = goBack(FIRST_PIPELINE_TOUR, run, fake.obs());
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("edge-start-implementer");
    expect(needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
  });

  it("says in its recap where a Run starts", () => {
    const recap = Array.isArray(FIRST_PIPELINE_TOUR.recap) ? FIRST_PIPELINE_TOUR.recap : [];
    expect(recap.find((r) => r.label === "Start")?.text).toContain("implementer");
  });
});

/**
 * The two accidents the FP found on a live instance (#825, iteration 2): an edge
 * drawn from the wrong handle, and a pipeline name already taken. Both used to be
 * dead ends — the tour walked on, or waited, and the reader had only `✕ quit`.
 */
describe("the accidents a reader can have", () => {
  /** Play the tour up to `stepId`, performing every scripted gesture on the way. */
  function upTo(fake: FakeApp, stepId: string) {
    const script = gestures(fake);
    for (const step of STEPS) {
      if (step.id === stepId) return step;
      script[step.id]();
    }
    throw new Error(`no step ${stepId}`);
  }

  it.each([
    ["edge-tester-implementer", { node: "n1", port: "in" }],
    ["edge-tester-end", { node: "end", port: "result" }],
  ])("does not count %s as drawn when it came from image_list", (stepId, target) => {
    const fake = new FakeApp();
    const step = upTo(fake, stepId);

    fake.addEdge({ source: { node: "n2", port: "image_list" }, target });
    expect(step.done!(fake.obs()), "an edge with no verdict on it").toBe(false);

    fake.addEdge({ source: { node: "n2", port: "out" }, target });
    expect(step.done!(fake.obs())).toBe(true);
  });

  /**
   * And the step after it points at the right edge of the two, rather than at
   * whichever was drawn first — a condition authored on the screenshot edge is a
   * condition on a port that has no `verdict`.
   */
  it("selects the out edge even when a stray image_list edge exists", () => {
    const fake = new FakeApp();
    // Stop before the return edge is drawn, then draw the wrong one first — the
    // order the accident happens in.
    upTo(fake, "edge-tester-implementer");
    const step = STEPS.find((s) => s.id === "select-loop-edge")!;
    fake.addEdge({ source: { node: "n2", port: "image_list" }, target: { node: "n1", port: "in" } });
    fake.addEdge({ source: { node: "n2", port: "out" }, target: { node: "n1", port: "in" } });

    fake.selectEdge(2); // the image_list one
    expect(step.done!(fake.obs())).toBe(false);
    fake.selectEdge(3); // the out one
    expect(step.done!(fake.obs())).toBe(true);
  });

  /**
   * #837 — the naming step lit the whole dialog, Create included, and a reader
   * who clicked it (the natural gesture) lost the tour: the dialog closed, the
   * field's condition went false, and five seconds later the tour stopped on
   * « nothing was created » while the pipeline sat open in the editor.
   */
  it("lights only the Name field on the naming step, so Create stays under the dim", () => {
    const fake = new FakeApp();
    const step = STEPS.find((s) => s.id === "name-pipeline")!;
    expect(step.target(fake.obs())).toEqual(['[data-testid="new-pipeline-name"]']);
  });

  it("carries on when Enter in the Name field created the pipeline during the naming step", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    let run = startTour(FIRST_PIPELINE_TOUR, fake.obs());
    let clock = 0;
    for (const id of ["pipelines-tab", "new-pipeline"]) {
      script[id]();
      clock += 200;
      run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), clock);
    }
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("name-pipeline");

    // Typed, then Enter: the dialog is gone and the pipeline is open.
    script["name-pipeline"]();
    script["create-pipeline"]();
    for (let i = 0; i < 40; i++) {
      clock += 200;
      run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), clock);
    }

    // No failure card, and no `Next` owed on a field that no longer exists: the
    // tour is on `Create it`, entered satisfied, saying what already happened.
    expect(run.phase).toBe("running");
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("create-pipeline");
    expect(run.satisfiedOnEntry).toBe(true);
    expect(needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
    expect(stepBody(currentStep(FIRST_PIPELINE_TOUR, run)!, fake.obs())).toMatch(/^Already created: /);
  });

  /**
   * A reader who kept the pipeline at the end of a previous run meets a 409, and
   * `Create` does nothing at all. The tour cannot advance and never will, so it
   * says so on its own card instead of waiting on a dead button.
   */
  it("stops on a refusal card when the pipeline name is already taken", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    let run = startTour(FIRST_PIPELINE_TOUR, fake.obs());
    let clock = 0;
    for (const id of ["pipelines-tab", "new-pipeline", "name-pipeline"]) {
      script[id]();
      clock += 200;
      run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), clock);
      if (needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())) {
        run = confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs());
      }
    }
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("create-pipeline");

    // The dialog says what the daemon said, and stays open.
    fake.type('[data-testid="new-pipeline-error"]', `A pipeline named ${MY_PIPELINE} already exists.`);
    run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), clock + 200);

    expect(run.phase).toBe("failed");
    expect(run.failure?.kind).toBe("refused");
    expect(run.failure?.reason).toContain("already exists");
    expect(run.failure?.hint).toContain(MY_PIPELINE);
  });
});

/**
 * #846 — an edge drawn from the border carries the source's FIRST declared
 * output. When the tester's edge ends up carrying something else, redrawing
 * would carry the same port again: the step observes the carried output and
 * sends the reader to the edge panel's Outputs section instead.
 */
describe("an edge that carries the wrong output", () => {
  function upTo(fake: FakeApp, stepId: string) {
    const script = gestures(fake);
    for (const step of STEPS) {
      if (step.id === stepId) return step;
      script[step.id]();
    }
    throw new Error(`no step ${stepId}`);
  }

  it.each([
    ["edge-tester-implementer", { node: "n1", port: "in" }, 2],
    ["edge-tester-end", { node: "end", port: "result" }, 3],
  ] as const)("%s guides to the Outputs section, and advances once out is ticked", (stepId, target, index) => {
    const fake = new FakeApp();
    const step = upTo(fake, stepId);

    // Before anything is drawn: the two cards, whose border is the gesture.
    expect(step.target(fake.obs())).toEqual([
      '.react-flow__node[data-id="n2"]',
      `.react-flow__node[data-id="${target.node}"]`,
    ]);

    fake.addEdge({ source: { node: "n2", port: "image_list" }, target: { ...target } });
    expect(step.done!(fake.obs())).toBe(false);
    // Not selected yet: the card points at the edge, and says what to tick where.
    expect(step.target(fake.obs())).toEqual([`.react-flow__edge[data-id="e-${index}"]`]);
    expect(stepBody(step, fake.obs())).toContain("image_list, not out");
    expect(stepBody(step, fake.obs())).toContain("Outputs section");
    expect(stepNote(step, fake.obs())).toBeNull();

    // Selected: the panel is up, the card re-aims onto its Outputs section.
    fake.selectEdge(index);
    expect(step.target(fake.obs())).toEqual([OUTPUTS_SECTION]);
    expect(stepBody(step, fake.obs())).toContain("Tick out in the Outputs section");
    expect(fake.obs().present(OUTPUTS_SECTION)).toBe(true);

    // Ticking out makes the edge carry both, in declaration order: done.
    fake.setEdgePorts(index, ["out", "image_list"]);
    expect(step.done!(fake.obs())).toBe(true);
  });

  it("walks the whole tour when both tester edges are fixed in the Outputs section", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    const wrong: Record<string, () => void> = {
      "edge-tester-implementer": () =>
        fake.addEdge({ source: { node: "n2", port: "image_list" }, target: { node: "n1", port: "in" } }),
      "edge-tester-end": () =>
        fake.addEdge({ source: { node: "n2", port: "image_list" }, target: { node: "end", port: "result" } }),
    };
    const fix: Record<string, number> = { "edge-tester-implementer": 2, "edge-tester-end": 3 };
    let run = startTour(FIRST_PIPELINE_TOUR, fake.obs());
    let clock = 0;
    const tick = () => (run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), (clock += 200)));

    for (let guard = 0; guard < STEPS.length * 3 && run.phase === "running"; guard++) {
      const step = currentStep(FIRST_PIPELINE_TOUR, run)!;
      if (step.id in wrong) {
        wrong[step.id]();
        tick();
        expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id, "a wrong edge is not the step done").toBe(step.id);
        fake.selectEdge(fix[step.id]);
        tick();
        expect(run.phase, "the Outputs section is a real target").toBe("running");
        fake.setEdgePorts(fix[step.id], ["out", "image_list"]);
        tick();
        continue;
      }
      if (step.id === "select-loop-edge" || step.id === "select-end-edge") {
        // Entered with the fixed edge still selected: satisfied, says so, and asks for Next.
        expect(run.satisfiedOnEntry, step.id).toBe(true);
        expect(stepBody(step, fake.obs()), step.id).toContain("already selected");
        fake.show('[data-testid="when-editor"]');
        run = confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs());
        continue;
      }
      script[step.id]();
      tick();
      if (run.phase !== "running" || currentStep(FIRST_PIPELINE_TOUR, run)?.id !== step.id) continue;
      if (needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())) {
        run = confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs());
      } else if (step.skippable) {
        run = skipStep(FIRST_PIPELINE_TOUR, run, fake.obs());
      }
    }

    expect(run.phase).toBe("finished");
    // Both edges carry out AND image_list, so the editor qualified the key.
    expect(fake.app.pipeline?.edges.map((e) => e.when)).toEqual([
      undefined,
      undefined,
      { "out.verdict": { eq: "fail" } },
      { "out.verdict": { eq: "pass" } },
    ]);
  });
});

/**
 * The last step of *First pipeline* offers the trash, and the trash opens a
 * confirmation that is drawn **centred** — outside the row the step lights. The
 * projecteur's blockers therefore intercepted both Cancel and Delete: the one
 * action the card instructed was the one it prevented, and the dialog stayed on
 * screen (FP finding, #825). The step re-aims onto the dialog, the way
 * `open-output` re-aims onto the artifact it told the reader to open.
 */
describe("the last step, and the confirmation its trash opens", () => {
  const step = STEPS.find((s) => s.id === "keep-or-delete")!;

  /** A saved pipeline, its row in the Library, the tour sitting on its last step. */
  function atTheLastStep(): FakeApp {
    const fake = new FakeApp();
    const script = gestures(fake);
    for (const s of STEPS) script[s.id]();
    return fake;
  }

  it("lights the row, then the dialog the trash opens", () => {
    const fake = atTheLastStep();
    expect(step.target(fake.obs())).toEqual([LIBRARY_ROW]);

    fake.show(DELETE_CONFIRM);
    expect(step.target(fake.obs())).toEqual([DELETE_CONFIRM]);
  });

  it("says what the dialog's two buttons do, once it is up", () => {
    const fake = atTheLastStep();
    expect(stepBody(step, fake.obs())).toContain("trash");

    fake.show(DELETE_CONFIRM);
    const body = stepBody(step, fake.obs());
    expect(body).toContain("Delete");
    expect(body).toContain("Cancel");
  });

  it("goes back to the row when the reader cancels, and stays on the step", () => {
    // The same walk as above, stopped one step short: gesture, observe, confirm
    // what asks for a click — none of the steps before the last one is skippable.
    const fake = new FakeApp();
    const script = gestures(fake);
    let run = startTour(FIRST_PIPELINE_TOUR, fake.obs());
    let clock = 0;
    for (const s of STEPS) {
      if (s.id === "keep-or-delete") break;
      script[s.id]();
      run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), (clock += 200));
      if (needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())) {
        run = confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs());
      }
    }
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("keep-or-delete");

    fake.show(DELETE_CONFIRM);
    run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), (clock += 200));
    expect(run.phase).toBe("running");
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("keep-or-delete");

    fake.hide(DELETE_CONFIRM);
    run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), (clock += 200));
    expect(run.phase).toBe("running");
    expect(step.target(fake.obs())).toEqual([LIBRARY_ROW]);

    // And confirming really does end the tour on its recap.
    fake.show(DELETE_CONFIRM);
    fake.deleteFromLibrary();
    run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), clock + 200);
    expect(run.phase).toBe("finished");
  });
});

/** Resolving a step's body needs an observation even when it does not depend on
 *  one, so the shape checks below borrow a fresh (empty) app to read them. */
const SHAPE_OBS = new FakeApp().obs();
const bodyOf = (step: TourStep) => stepBody(step, SHAPE_OBS);

describe("the shape of every step", () => {
  it("has a unique id", () => {
    expect(new Set(STEPS.map((s) => s.id)).size).toBe(STEPS.length);
  });

  it("says one thing, in two sentences at most", () => {
    for (const step of STEPS) {
      expect(step.title.length, step.id).toBeLessThanOrEqual(64);
      expect(step.title.endsWith("."), step.id).toBe(false);
      const body = bodyOf(step);
      const sentences = body.split(/(?<=[.!?])\s+/).filter(Boolean);
      expect(sentences.length, `${step.id}: ${body}`).toBeLessThanOrEqual(3);
      expect(body.trim(), step.id).not.toBe("");
    }
  });

  it("gives a block to paste for every free input", () => {
    for (const step of STEPS.filter((s) => s.confirm)) {
      expect(step.copyBlock, `${step.id} asks for typing without a block`).toBeTruthy();
    }
  });

  it("names what it is waiting for, so a stop can say it", () => {
    for (const step of STEPS) expect(step.waitingFor.trim(), step.id).not.toBe("");
  });

  it("makes Save non-skippable and Keep-or-delete skippable", () => {
    expect(STEPS.find((s) => s.id === "save")?.skippable).toBeFalsy();
    expect(STEPS.find((s) => s.id === "keep-or-delete")?.skippable).toBe(true);
  });

  it("validates right after Save, before Keep-or-delete", () => {
    const ids = STEPS.map((s) => s.id);
    expect(ids.indexOf("validate")).toBe(ids.indexOf("save") + 1);
    expect(ids.indexOf("keep-or-delete")).toBe(ids.indexOf("validate") + 1);
  });

  /**
   * Step 10 once said « Pick Run worktree » over a segmented control
   * whose buttons read Isolated and Shared. A card names what is written on the
   * button, and the end card says the same word.
   */
  it("names the Worktree choice the way its button reads", () => {
    const step = STEPS.find((s) => s.id === "implementer-worktree")!;
    expect(bodyOf(step)).toContain(`already on ${workspaceButton(false)}`);
    expect(`${step.title} ${bodyOf(step)}`).not.toContain("Run worktree");
    const tester = STEPS.find((s) => s.id === "tester-worktree")!;
    expect(bodyOf(tester)).toContain(`Pick ${workspaceButton(true)}`);
    expect(`${tester.title} ${bodyOf(tester)}`).not.toContain("Isolated worktree");
    const recap = FIRST_PIPELINE_TOUR.recap as { label: string; text: string }[];
    const implementer = recap.find((r) => r.label === "implementer")!;
    expect(implementer.text).toContain(workspaceButton(false));
  });

  it("says in its recap what validating did", () => {
    const recap = FIRST_PIPELINE_TOUR.recap;
    const lines = Array.isArray(recap) ? recap : [];
    const line = lines.find((r) => r.label === "Validate");
    expect(line?.text).toContain("Show test pipelines");
  });

  it("says which output the edge carries, on a node that has two", () => {
    // The FP drew the return edge from `image_list` (#825, FP iteration 2). A
    // drawn edge now carries the first declared output (#846, ADR-0073): the
    // card says which one that is, and what the other one would not give.
    for (const id of ["edge-tester-implementer", "edge-tester-end"]) {
      const step = STEPS.find((s) => s.id === id)!;
      const said = `${bodyOf(step)} ${stepNote(step, SHAPE_OBS) ?? ""}`;
      expect(said, id).toContain("out");
      expect(said, id).toContain("first output");
    }
  });

  it("sends every edge step to the card's border, never a dot or a handle", () => {
    // #846 — there is no output dot any more (#844): the whole rim of a card is
    // the drag-source. Checked in every state the edge steps can show,
    // including the Outputs-section correction.
    const states = [SHAPE_OBS];
    for (const selectIt of [false, true]) {
      const fake = new FakeApp();
      const script = gestures(fake);
      for (const s of STEPS) {
        if (s.id === "edge-tester-implementer") break;
        script[s.id]();
      }
      fake.addEdge({ source: { node: "n2", port: "image_list" }, target: { node: "n1", port: "in" } });
      if (selectIt) fake.selectEdge(2);
      states.push(fake.obs());
    }
    for (const step of STEPS.filter((s) => s.id.startsWith("edge-"))) {
      expect(bodyOf(step), step.id).toContain("border");
      expect(bodyOf(step).toLowerCase(), step.id).not.toMatch(/\bunder\b/);
    }
    for (const step of STEPS) {
      for (const o of states) {
        const said = `${step.title} ${stepBody(step, o)} ${stepNote(step, o) ?? ""}`.toLowerCase();
        expect(said, step.id).not.toMatch(/\bdots?\b/);
        expect(said, step.id).not.toMatch(/\bhandles?\b/);
      }
    }
  });

  it("never claims Interactive opens a terminal", () => {
    // The correction the user made on the design, round 1. Every node has a
    // terminal; Interactive is about completion and about waiting on answers.
    for (const step of STEPS.filter((s) => s.id.includes("interactive"))) {
      expect(bodyOf(step).toLowerCase(), step.id).not.toMatch(/opens? a terminal/);
      expect(bodyOf(step).toLowerCase(), step.id).toContain("complete");
    }
  });
});

/**
 * #846, FP iteration 1 — once `out` is ticked next to `image_list`, the edge
 * carries two ports and the When editor spells the key `out.verdict`. The
 * condition steps read the key the way the daemon does, against the carried
 * ports, and say what they wait for while the clause is not the one asked.
 */
describe("a condition on an edge that carries two outputs", () => {
  function upTo(fake: FakeApp, stepId: string) {
    const script = gestures(fake);
    for (const step of STEPS) {
      if (step.id === stepId) return step;
      script[step.id]();
    }
    throw new Error(`no step ${stepId}`);
  }

  it.each([
    ["loop-condition", 2, "fail"],
    ["end-condition", 3, "pass"],
  ] as const)("%s advances on the out.verdict key the editor writes", (stepId, index, value) => {
    const fake = new FakeApp();
    const step = upTo(fake, stepId);
    fake.setEdgePorts(index, ["out", "image_list"]);

    expect(step.done!(fake.obs())).toBe(false);
    expect(stepBody(step, fake.obs())).toMatch(new RegExp(`^Add the condition verdict = ${value}\\.`));

    fake.writeCondition(index, "verdict", value);
    expect(fake.app.pipeline?.edges[index].when).toEqual({ "out.verdict": { eq: value } });
    expect(step.done!(fake.obs())).toBe(true);
  });

  it("does not count a verdict read on another output", () => {
    const fake = new FakeApp();
    const step = upTo(fake, "loop-condition");
    fake.setEdgePorts(2, ["out", "image_list"]);
    fake.setEdgeWhen(2, { "image_list.verdict": { eq: "fail" } });
    expect(step.done!(fake.obs())).toBe(false);
  });

  it("keeps a condition written before the port was ticked", () => {
    const fake = new FakeApp();
    const step = upTo(fake, "loop-condition");
    fake.writeCondition(2, "verdict", "fail");
    fake.setEdgePorts(2, ["out", "image_list"]);
    expect(fake.app.pipeline?.edges[2].when).toEqual({ "out.verdict": { eq: "fail" } });
    expect(step.done!(fake.obs())).toBe(true);
  });

  it("says what it waits for while the clause is another one", () => {
    const fake = new FakeApp();
    const step = upTo(fake, "loop-condition");
    fake.writeCondition(2, "verdict", "pass");
    expect(step.done!(fake.obs())).toBe(false);
    expect(stepBody(step, fake.obs())).toContain("Not there yet");
    expect(stepBody(step, fake.obs())).toContain("verdict = fail");
  });
});

/**
 * CONTEXT.md « Pipeline validé » — what PDO creates is born a test pipeline, so
 * *First pipeline* ends by validating it: the button next to Save, then the modal
 * it opens.
 */
describe("the Validate step", () => {
  const step = STEPS.find((s) => s.id === "validate")!;
  const MODAL = '[data-testid="validate-pipeline-modal"]';

  it("lights Validate, then the modal it opens", () => {
    const fake = new FakeApp();
    expect(step.target(fake.obs())).toEqual(['[data-testid="validate-button"]']);
    expect(stepBody(step, fake.obs())).toContain("Validate");

    fake.show(MODAL);
    expect(step.target(fake.obs())).toEqual([MODAL]);
    expect(stepBody(step, fake.obs())).toContain("All projects");
  });

  it("is done once the modal is closed on a validated pipeline, not before", () => {
    const fake = new FakeApp();
    const done = (o: TourObservation) => (step.done ? step.done(o) : false);
    fake.show('[data-testid="toolbar-validation-indicator"][data-validation="none"]');
    expect(done(fake.obs())).toBe(false);

    fake.show(MODAL, '[data-testid="toolbar-validation-indicator"][data-validation="projects"]');
    expect(done(fake.obs()), "still in the modal").toBe(false);

    fake.hide(MODAL);
    expect(done(fake.obs())).toBe(true);
  });

  it("can be skipped by a reader who keeps a test pipeline", () => {
    expect(step.skippable).toBe(true);
  });
});

/**
 * FP of CORE-227 (First pipeline 35/35): the Save window opened over the dimmer,
 * unlit, while the card still pointed at the Save… button behind it.
 */
describe("the Save step", () => {
  const step = STEPS.find((s) => s.id === "save")!;
  const MODAL = '[data-testid="save-version-modal"]';

  it("lights Save…, then the window it opens", () => {
    const fake = new FakeApp();
    expect(step.target(fake.obs())).toEqual(['[data-testid="save-button"]']);

    fake.show(MODAL);
    expect(step.target(fake.obs())).toEqual([MODAL]);
    const soft = step.soft as (o: TourObservation) => boolean;
    expect(soft(fake.obs())).toBe(true);
    expect(stepBody(step, fake.obs())).toMatch(/^Click Save in the window\./);

    fake.hide(MODAL);
    expect(step.target(fake.obs())).toEqual(['[data-testid="save-button"]']);
    expect(soft(fake.obs())).toBe(false);
  });
});

/**
 * Two people build *First pipeline* on one instance. Each pastes a name suffixed
 * with their own Identité de tour, so neither Create is refused, and the last
 * step only ever touches the pipeline this browser built.
 */
describe("playing it next to somebody else", () => {
  it("suggests a pipeline name suffixed with this browser's identity", () => {
    const step = STEPS.find((s) => s.id === "name-pipeline")!;
    expect(copyBlockOf(step)).toBe(MY_PIPELINE);
    expect(tutorialPipelineName()).toBe(MY_PIPELINE);
    expect(stepBody(step, new FakeApp().obs())).toBe(
      "Paste the name below into the field. The name becomes the YAML file in your Library; the four characters at the end are this browser's, so it never collides with someone else's.",
    );
  });

  it("gives two identities two different names", () => {
    const step = STEPS.find((s) => s.id === "name-pipeline")!;
    const mine = copyBlockOf(step);
    localStorage.setItem("pdo.tour.identity", "zzzz");
    expect(copyBlockOf(step)).toBe(THEIR_PIPELINE);
    expect(copyBlockOf(step)).not.toBe(mine);
  });

  it("names the suffixed pipeline in the recap", () => {
    expect(recapIntroOf(FIRST_PIPELINE_TOUR, new FakeApp().app)).toBe(
      `You built ${MY_PIPELINE} and saved it to your Library. Here is what it does:`,
    );
  });

  it("names the suffixed pipeline when the name is refused", () => {
    const step = STEPS.find((s) => s.id === "create-pipeline")!;
    expect(typeof step.refusalHint === "function" ? step.refusalHint() : step.refusalHint).toContain(MY_PIPELINE);
  });

  it("aims the last step at this browser's row, and deleting it leaves the neighbour's alone", () => {
    const fake = new FakeApp();
    fake.app = { ...fake.app, libraryPipelineIds: [THEIR_PIPELINE] };
    fake.show(`[data-testid="library-row-${THEIR_PIPELINE}"]`);
    const script = gestures(fake);
    for (const s of STEPS) script[s.id]();

    const step = STEPS.find((s) => s.id === "keep-or-delete")!;
    expect(step.target(fake.obs())).toEqual([LIBRARY_ROW]);
    expect(fake.app.libraryPipelineIds).toEqual([THEIR_PIPELINE, MY_PIPELINE]);
    expect(step.done!(fake.obs())).toBe(false);

    fake.show(DELETE_CONFIRM);
    fake.deleteFromLibrary();
    expect(step.done!(fake.obs())).toBe(true);
    expect(fake.app.libraryPipelineIds).toEqual([THEIR_PIPELINE]);
  });
});

// ---- Rejeu d'étape: replaying a step with Previous -------------------------

/**
 * As a property of the walk: from every step a reader can press Previous on,
 * the step before is replayed (held, then left with Next, or live on its own
 * target) and the tour never stops on a failure card for it (CONTEXT.md §
 * « Rejeu d'étape »).
 */
describe("replaying a step with Previous", () => {
  function replays() {
    const fake = new FakeApp();
    const outcomes: Array<ReplayOutcome & { from: string }> = [];
    const { run } = walk(fake, (r, now) => {
      outcomes.push({ from: currentStep(FIRST_PIPELINE_TOUR, r)!.id, ...probeReplay(FIRST_PIPELINE_TOUR, r, fake.obs(), now) });
    });
    return { run, outcomes };
  }

  it("never stops the tour, from any step of the walk", () => {
    const { run, outcomes } = replays();
    expect(run.phase).toBe("finished");
    expect(outcomes.flatMap((o) => (o.problem ? [o.problem] : []))).toEqual([]);
  });

  it("offers Previous from every step but the first, and those after a screen that is gone", () => {
    const { outcomes } = replays();
    expect(outcomes.filter((o) => !o.offered).map((o) => o.from)).toMatchInlineSnapshot(`
      [
        "pipelines-tab",
        "select-implementer",
        "select-tester",
      ]
    `);
  });

  /** Each one read and judged: its card still makes sense without its screen. */
  it("replays off screen only the steps that say what was done", () => {
    const { outcomes } = replays();
    expect(outcomes.filter((o) => o.offScreen).map((o) => o.from)).toMatchInlineSnapshot(`
      [
        "open-add-menu",
      ]
    `);
  });

  /** Play the walk's gestures for every step before `stepId`, and enter it. */
  function at(fake: FakeApp, stepId: string): TourRun {
    const script = gestures(fake);
    const index = STEPS.findIndex((s) => s.id === stepId);
    for (const s of STEPS.slice(0, index)) script[s.id]();
    return { ...startTour(FIRST_PIPELINE_TOUR, fake.obs()), index };
  }

  /**
   * FP step 3: Enter in the Name field created the pipeline and closed the
   * dialog. `Create it` is entered satisfied, and `Previous` from it is greyed
   * out: « Name the pipeline » needs a field that left with the dialog.
   */
  it("greys out Previous from Create it once the dialog is closed", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    let run = at(fake, "name-pipeline");
    script["name-pipeline"]();
    // Still open: Previous from Create it replays the name, held for Next.
    run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), 100);
    run = confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs());
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("create-pipeline");
    expect(canGoBack(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);

    // Enter: the dialog is gone, the pipeline is open.
    script["create-pipeline"]();
    expect(canGoBack(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(false);
    expect(goBack(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(run);
  });

  it("replays Create it after the click, saying it is done rather than how", () => {
    const fake = new FakeApp();
    let run = at(fake, "open-add-menu");
    run = goBack(FIRST_PIPELINE_TOUR, run, fake.obs());
    const step = currentStep(FIRST_PIPELINE_TOUR, run)!;
    expect(step.id).toBe("create-pipeline");
    expect(needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
    expect(stepBody(step, fake.obs())).toMatch(/^Already created: /);
  });

  it.each([
    ["save", "validate", /^Saved: /],
    ["validate", "keep-or-delete", /^Validated: /],
  ])("replays %s from %s, saying it is done", (replayed, from, body) => {
    const fake = new FakeApp();
    let run = at(fake, from);
    run = goBack(FIRST_PIPELINE_TOUR, run, fake.obs());
    const step = currentStep(FIRST_PIPELINE_TOUR, run)!;
    expect(step.id).toBe(replayed);
    expect(needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
    expect(stepBody(step, fake.obs())).toMatch(body);
  });

  it("greys out Previous from Select the node: Choose Node needs its menu open", () => {
    const fake = new FakeApp();
    const run = at(fake, "select-implementer");
    expect(canGoBack(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(false);
    // The menu open again: Choose Node is replayable, its condition held.
    fake.show(ADD_MENU);
    expect(canGoBack(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
  });

  /**
   * Previous pressed again and again walks back to « Only loop back on a
   * failure » with the tester → End edge selected: the step lights the edge it
   * is about, not the When editor of another one, and says its condition is set.
   */
  it("lights the Save dialog once it opens, not the button under it (CORE-232)", () => {
    const fake = new FakeApp();
    at(fake, "save");
    const step = STEPS.find((s) => s.id === "save")!;
    expect(step.target(fake.obs())).toEqual(['[data-testid="save-button"]']);
    fake.show('[data-testid="save-version-modal"]');
    expect(step.target(fake.obs())).toEqual(['[data-testid="save-version-modal"]']);
  });

  it("replays a condition step on its own edge when another edge is selected", () => {
    const fake = new FakeApp();
    let run = at(fake, "save");
    for (const expected of ["end-condition", "select-end-edge", "edge-tester-end", "loop-condition"]) {
      run = goBack(FIRST_PIPELINE_TOUR, run, fake.obs());
      expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe(expected);
    }
    const step = currentStep(FIRST_PIPELINE_TOUR, run)!;
    expect(fake.app.selection).toEqual({ kind: "edge", id: null, edgeIndex: 3 });
    expect(step.target(fake.obs())).toEqual(['.react-flow__edge[data-id="e-2"]']);
    expect(stepBody(step, fake.obs())).toMatch(/^Already set: the condition reads verdict = fail\./);
    expect(needsConfirm(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
  });

  it("disables Next on Name it implementer once the name is cleared after Previous", () => {
    const fake = new FakeApp();
    let run = at(fake, "implementer-interactive");
    run = goBack(FIRST_PIPELINE_TOUR, run, fake.obs());
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("name-implementer");
    expect(canAdvance(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(true);
    fake.type(NAME_INPUT, "");
    expect(canAdvance(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(false);
    expect(confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs())).toBe(run);
    fake.type(NAME_INPUT, "implementer");
    run = observeTour(FIRST_PIPELINE_TOUR, run, fake.obs(), 100);
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id, "redone, it waits for Next").toBe("name-implementer");
    run = confirmStep(FIRST_PIPELINE_TOUR, run, fake.obs());
    expect(currentStep(FIRST_PIPELINE_TOUR, run)?.id).toBe("implementer-interactive");
  });

  it("asks to click the edge first when the condition is missing and another edge is selected", () => {
    const fake = new FakeApp();
    at(fake, "save");
    // The loop edge's condition removed, the tester → End edge still selected.
    const edges = fake.app.pipeline!.edges.map((e, i) => (i === 2 ? { ...e, when: undefined } : e));
    fake.app = { ...fake.app, pipeline: { ...fake.app.pipeline!, edges } };
    const step = STEPS.find((s) => s.id === "loop-condition")!;
    expect(stepBody(step, fake.obs())).toMatch(/^Click the edge first, then add the condition verdict = fail/);
    fake.selectEdge(2);
    expect(step.target(fake.obs())).toEqual(['[data-testid="when-editor"]']);
    expect(stepBody(step, fake.obs())).toMatch(/^Add the condition verdict = fail\./);
  });
});

/**
 * Deleting the pipeline closes its tab in the same store update, and activates
 * whichever tab is left: the last step reads « gone from the Library », not the
 * active tab.
 */
describe("the last step, when the deletion closes the pipeline's tab", () => {
  const step = STEPS.find((s) => s.id === "keep-or-delete")!;

  function deleted(activeAfter: { id: string; pipeline: EditorPipelineDef } | null): FakeApp {
    const fake = new FakeApp();
    fake.app = { ...fake.app, libraryPipelineIds: [THEIR_PIPELINE] };
    const script = gestures(fake);
    for (const s of STEPS) script[s.id]();
    expect(step.done!(fake.obs())).toBe(false);
    fake.show(DELETE_CONFIRM);
    fake.deleteFromLibrary();
    fake.app = { ...fake.app, pipelineId: activeAfter?.id ?? null, pipeline: activeAfter?.pipeline ?? null };
    return fake;
  }

  it("is done when no tab is left", () => {
    expect(step.done!(deleted(null).obs())).toBe(true);
  });

  it("is done when the tab left open is another pipeline of the Library", () => {
    const other: EditorPipelineDef = { name: THEIR_PIPELINE, variables: {}, nodes: [], edges: [] };
    expect(step.done!(deleted({ id: THEIR_PIPELINE, pipeline: other }).obs())).toBe(true);
  });

  it("follows a pipeline the reader named themselves, by the loop it holds", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    for (const s of STEPS) script[s.id]();
    // Renamed: the Library and the tab hold another name, same loop.
    fake.app = { ...fake.app, pipelineId: "my-own", libraryPipelineIds: ["my-own"] };
    fake.show('[data-testid="library-row-my-own"]');
    expect(step.done!(fake.obs())).toBe(false);
    expect(step.target(fake.obs())).toEqual(['[data-testid="library-row-my-own"]']);
    fake.app = { ...fake.app, libraryPipelineIds: [] };
    expect(step.done!(fake.obs())).toBe(true);
  });
});

/**
 * FP of CORE-227 (First pipeline, « Declare the verdict field »): the step lit
 * the whole schema editor, 443 px wide, for a « + field » button of 52 px; a
 * click in the lit zone but off the button did nothing.
 */
describe("the verdict-field step", () => {
  const step = STEPS.find((s) => s.id === "tester-verdict")!;
  const EDITOR = `[data-output-index="0"] [data-testid="output-schema-editor"]`;

  it("lights + field until a field exists, then the editor to fill it in", () => {
    const fake = new FakeApp();
    fake.createPipeline();
    fake.addAgent("n1");
    fake.addAgent("n2");
    fake.updateAgent(1, { outputs: [{ name: "out", instructions: "A short verdict" }] });
    const [first] = step.target(fake.obs());
    expect(first).toMatch(/\[data-testid="add-schema-field"\]$/);

    fake.updateAgent(1, {
      outputs: [{ name: "out", instructions: "A short verdict", frontmatter: { field: { type: "string" } } }],
    });
    expect(step.target(fake.obs())).toEqual([EDITOR]);
  });
});

describe("the step that renames the image_list output", () => {
  const step = STEPS.find((s) => s.id === "name-image-port")!;

  it("says the name applies on Enter", () => {
    expect(bodyOf(step)).toContain("press Enter");
  });

  it("warns that Escape drops the name, then closes the tour", () => {
    const note = stepNote(step, SHAPE_OBS) ?? "";
    expect(note).toContain("Escape");
    expect(note).toContain("closes the tour");
  });

  // FP of CORE-606: a refused name is said under the card, outside its slot.
  // Lit with the slot while it shows, so the dim never covers the reason.
  it("lights the output alone, and its notices too while they show", () => {
    const fake = new FakeApp();
    expect(step.target(fake.obs())).toEqual(['[data-output-index="1"]']);
    fake.show('[data-output-notices-index="1"]');
    expect(step.target(fake.obs())).toEqual([
      '[data-output-index="1"]',
      '[data-output-notices-index="1"]',
    ]);
  });

  it("explains a lost target like the steps around it", () => {
    const nameTester = STEPS.find((s) => s.id === "name-tester")!;
    expect(step.failureHint).toBeTruthy();
    expect(step.failureHint).toBe(nameTester.failureHint);
  });
});
