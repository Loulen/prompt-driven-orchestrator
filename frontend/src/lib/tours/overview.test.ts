/// <reference types="node" />
/**
 * The *Overview* tour (#911, spec #910).
 *
 * The **walk** plays the eighteen steps against a simulated app: the reader
 * does exactly the gesture each step asks for, and the machine must reach
 * `finished` in the spec's order. Then the cases the walk cannot express — the
 * gestures that must NOT advance before the state says so, the targets that
 * re-aim — and the preparations: idempotent (the Run reused or relaunched, the
 * Trigger picked up by its name), refused on a Run that did not complete.
 *
 * Two Identités de tour share the instance: this browser is `aaaa`, a neighbour
 * is `bbbb`. The tour must only reuse and tidy up the `aaaa` objects.
 */
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  canGoBack,
  confirmStep,
  currentStep,
  goBack,
  needsConfirm,
  observeTour,
  recapOf,
  skipStep,
  startTour,
  beginSteps,
  stepAsides,
  stepBody,
  stepReadOnly,
  stepSoft,
  type TourRun,
} from "../tour";
import type { TourAppState, TourObservation, TourRunSummary } from "../tourDef";
import type { EditorPipelineDef } from "../../pipeline/model/pipeline";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import type { RunState } from "../../shared/generated/RunState";
import type { TriggerListEntry as Trigger } from "../../shared/generated/TriggerListEntry";
import { OVERVIEW_TOUR } from "./overview";
import { probeReplay, type ReplayOutcome } from "../../test/tourReplay";
import {
  EXAMPLE_TRIGGER_NAME,
  IMPLEMENTER_SCRIPT,
  OVERVIEW_PIPELINE_YAML,
  OVERVIEW_PROMPT,
  OVERVIEW_RUN_NAME,
  REVIEWER_SCRIPT,
  TUTORIAL_OVERVIEW_PIPELINE_ID,
} from "./overviewPipeline";
import {
  RUN_POLL_MS,
  exampleTriggerId,
  overviewRunId,
  prepareCompletedRun,
  prepareExampleTrigger,
  removeExampleTrigger,
} from "./overviewPreparation";
import { TUTORIAL_REPO_PATH } from "./firstRunPreparation";
import { useEditStore } from "../../pipeline/store/editStore";
import { createRepo } from "../../workspace/api/repos";
import { createPipeline, fetchPipelines, savePipeline } from "../../pipeline/api/pipelines";
import { createRun } from "../../run/api/createRun";
import { fetchRun, fetchRuns } from "../../run/api/runs";
import { createTrigger, deleteTrigger, fetchTriggers, updateTrigger } from "../../trigger/api/triggers";

vi.mock("../../workspace/api/repos", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/repos")>()),
  createRepo: vi.fn(async () => ({ path: "/tmp/pdo-tutorial", created: true })),
}));
vi.mock("../../pipeline/api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../pipeline/api/pipelines")>()),
  fetchPipelines: vi.fn(async () => [] as unknown[]),
  createPipeline: vi.fn(async () => ({ id: "tutorial-overview", scope: "instance", path: "p" })),
  savePipeline: vi.fn(async () => ({ ok: true })),
}));
vi.mock("../../run/api/createRun", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../run/api/createRun")>()),
  createRun: vi.fn(async () => ({ run_id: "run-new" })),
}));
vi.mock("../../run/api/runs", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../run/api/runs")>()),
  fetchRuns: vi.fn(async () => [] as unknown[]),
  fetchRun: vi.fn(),
}));
vi.mock("../../trigger/api/triggers", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../trigger/api/triggers")>()),
  fetchTriggers: vi.fn(async () => [] as unknown[]),
  createTrigger: vi.fn(async () => ({ id: "trg-new" })),
  updateTrigger: vi.fn(async () => ({})),
  deleteTrigger: vi.fn(async () => undefined),
}));

const api = {
  createRepo,
  fetchPipelines,
  createPipeline,
  savePipeline,
  createRun,
  fetchRun,
  fetchRuns,
  createTrigger,
  deleteTrigger,
  fetchTriggers,
  updateTrigger,
};

/** This browser's Identité de tour, and a neighbour's on the same instance. */
const ME = "aaaa";
const OTHER = "bbbb";
const MY_RUN = `${OVERVIEW_RUN_NAME}-${ME}`;
const OTHER_RUN = `${OVERVIEW_RUN_NAME}-${OTHER}`;
const MY_TRIGGER = `${EXAMPLE_TRIGGER_NAME}-${ME}`;
const OTHER_TRIGGER = `${EXAMPLE_TRIGGER_NAME}-${OTHER}`;

const TOUR = OVERVIEW_TOUR;
const STEPS = TOUR.steps;
const RUN_ID = "run-tour";
const TRIGGER_ID = "trg-tour";

const t = (id: string) => `[data-testid="${id}"]`;
const RUN_ROW = `[data-run-row="${RUN_ID}"]`;
/** The status-icon step's target: the row's leading slot, which keeps its box on hover. */
const RUN_SELECT = `${RUN_ROW} ${t("run-select-control")}`;
/** The same slot under the reader's pointer: what ends the status-icon step. */
const RUN_SELECT_HOVERED = `${RUN_SELECT}:hover`;
const TRIGGER_ROW = `[data-trigger-row="${TRIGGER_ID}"]`;
const CANVAS = "[data-panel]#center";
const LEFT = "[data-panel]#left";
const RIGHT = "[data-panel]#right";
const RUNS_TAB = t("left-tab-runs");
const TRIGGERS_TAB = t("left-tab-triggers");
const PIPELINES_TAB = t("left-tab-library");
const NEW_RUN = t("new-run-button");
const TRIGGERS_LIST = t("triggers-list-panel");
const NEW_PIPELINE = t("new-pipeline-button");
const PIPELINE_ROW = t("library-row-tutorial-overview");
const INSPECTOR_RUN = t("inspector-pane-run");
const INSPECTOR_CONFIG = t("inspector-pane-edit");
const TAB_CONFIG = t("inspector-tab-config");
const TAB_RUN = t("inspector-tab-run");
const TERMINAL = t("tmux-terminal");
const TERMINAL_RESTORE = t("term-restore");
const RUNS_TAB_OPEN = `${RUNS_TAB}[aria-selected="true"]`;
const CODE_ROW = `${t("port-row")}[data-kind="output"][data-port="code"]`;
const CODE_VIEWER = `${t("artifact-modal")}[data-port="code"]`;
const TASK_ROW = `${t("port-row")}[data-kind="input"][data-port="task"]`;
const START_INSPECTOR = t("start-inspector");
const START_INPUT = `${START_INSPECTOR} ${t("start-input-text")}`;
const EDGE_PANEL = t("edge-detail-panel");
const EDGE_CONDITION = `${EDGE_PANEL} ${t("condition-row")}`;
const REFUSED_ARCHIVE = t("bulk-action-modal");
const ARCHIVED_SECTION = t("run-archived-section");
const ARCHIVE_ITEM = `${t("run-menu-cleanup")}[data-run-id="${RUN_ID}"]`;
const node = (id: string) => `.react-flow__node[data-id="${id}"]`;

/** The canvas document of the Run: the pipeline the preparation wrote. */
const RUN_PIPELINE: EditorPipelineDef = {
  name: TUTORIAL_OVERVIEW_PIPELINE_ID,
  nodes: [
    { id: "start", type: "start", outputs: [] },
    { id: "end", type: "end", outputs: [] },
    { id: "implementer", type: "script", outputs: [] },
    { id: "reviewer", type: "script", outputs: [] },
  ],
  edges: [
    { source: { node: "start", port: "user_prompt" }, target: { node: "implementer", port: "task" } },
    { source: { node: "implementer", port: "code" }, target: { node: "reviewer", port: "code" } },
    { source: { node: "reviewer", port: "review" }, target: { node: "implementer", port: "task" } },
    { source: { node: "reviewer", port: "review" }, target: { node: "end", port: "result" } },
  ],
} as unknown as EditorPipelineDef;
/** reviewer → End is the 4th edge of the document: the canvas keys it `e-3`. */
const END_EDGE = `.react-flow__edge[data-id="e-3"]`;
const END_PILL = t("edge-condition-label-e-3");

const EMPTY_APP: TourAppState = {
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

function summary(over: Partial<TourRunSummary> = {}): TourRunSummary {
  return { id: RUN_ID, name: MY_RUN, pipeline: TUTORIAL_OVERVIEW_PIPELINE_ID, status: "completed", ...over };
}

function listEntry(over: Partial<RunListEntry> = {}): RunListEntry {
  return {
    run_id: RUN_ID,
    pipeline_name: TUTORIAL_OVERVIEW_PIPELINE_ID,
    status: "completed",
    started_at: null,
    name: MY_RUN,
    ...over,
  } as RunListEntry;
}

function runState(over: Partial<RunState> = {}): RunState {
  return { run_id: RUN_ID, status: "completed", name: MY_RUN, ...over } as RunState;
}

/** Make the preparations answer with the tour's Run and Trigger, as a real pass would. */
async function prepare(): Promise<void> {
  vi.mocked(api.fetchRuns).mockResolvedValueOnce([listEntry()]);
  vi.mocked(api.fetchRun).mockResolvedValueOnce(runState());
  await prepareCompletedRun();
  vi.mocked(api.fetchTriggers).mockResolvedValueOnce([
    { id: TRIGGER_ID, name: MY_TRIGGER, enabled: true, guard_command: "false" } as Trigger,
  ]);
  await prepareExampleTrigger();
}

// ---- the simulator --------------------------------------------------------

/**
 * The app around the tour: which elements are on screen and what is selected.
 * It starts on the Runs tab, with the tour's Run in the list — and a newer Run of
 * somebody else's on top, so a step that followed « the newest Run » instead of
 * the tour's would be caught.
 */
class FakeApp {
  app: TourAppState = {
    ...EMPTY_APP,
    runCount: 2,
    runs: [summary({ id: "run-other", name: "other", pipeline: "mine", status: "running" }), summary()],
  };
  readonly baseline: TourAppState = { ...this.app };
  private dom = new Set<string>([CANVAS, LEFT, RIGHT, RUNS_TAB, RUNS_TAB_OPEN, TRIGGERS_TAB, PIPELINES_TAB, NEW_RUN, RUN_ROW, RUN_SELECT, t("open-settings"), t("open-stats")]);

  obs(): TourObservation {
    return {
      app: this.app,
      baseline: this.baseline,
      present: (selector) => this.dom.has(selector),
      value: () => null,
      text: () => null,
    };
  }

  show(...selectors: string[]) {
    for (const s of selectors) this.dom.add(s);
  }
  hide(...selectors: string[]) {
    for (const s of selectors) this.dom.delete(s);
  }
  set(patch: Partial<TourAppState>) {
    this.app = { ...this.app, ...patch };
  }
  select(kind: string, id: string | null, edgeIndex: number | null = null) {
    this.set({ selection: { kind, id, edgeIndex } });
  }

  // The gestures the steps ask for, the way the real UI answers them.
  openRun() {
    this.set({ activeRunId: RUN_ID, pipelineId: `run:${RUN_ID}`, pipeline: RUN_PIPELINE });
    this.show(node("start"), node("implementer"), node("reviewer"), node("end"), END_EDGE, END_PILL);
  }
  /** A finished node opens with its terminal folded to a bar (#346). */
  clickImplementer() {
    this.select("node", "implementer");
    this.show(INSPECTOR_RUN, CODE_ROW, TERMINAL_RESTORE, TAB_RUN, TAB_CONFIG);
  }
  /** The inspector's Config tab hides the Run pane — its outputs and its terminal. */
  openConfigTab() {
    this.hide(INSPECTOR_RUN, CODE_ROW, TERMINAL_RESTORE);
    this.show(INSPECTOR_CONFIG);
  }
  openRunTab() {
    this.hide(INSPECTOR_CONFIG);
    this.show(INSPECTOR_RUN, CODE_ROW, TERMINAL_RESTORE);
  }
  /** A click on the `code` row opens the artifact viewer, over everything. */
  openCode() {
    this.show(CODE_VIEWER);
  }
  closeCode() {
    this.hide(CODE_VIEWER);
  }
  unfoldTerminal() {
    this.hide(TERMINAL_RESTORE);
    this.show(TERMINAL);
  }
  /** The edge panel replaces the node's inspector, its Run / Config tabs included. */
  clickEndEdge() {
    this.select("edge", null, 3);
    this.hide(INSPECTOR_RUN, CODE_ROW, TERMINAL, TERMINAL_RESTORE, TAB_RUN, TAB_CONFIG);
    this.show(EDGE_PANEL);
  }
  clickStart() {
    this.select("node", "start");
    this.hide(EDGE_PANEL);
    this.show(START_INSPECTOR);
  }
  hoverStatusIcon() {
    this.show(RUN_SELECT_HOVERED);
  }
  leaveStatusIcon() {
    this.hide(RUN_SELECT_HOVERED);
  }
  openRunMenu() {
    this.show(ARCHIVE_ITEM);
  }
  /** The daemon refuses: the Run holds work no other branch keeps. */
  refuseArchive() {
    this.hide(ARCHIVE_ITEM);
    this.show(REFUSED_ARCHIVE);
  }
  /**
   * The real list (CORE-377): an archived Run leaves `runs` for the section
   * Archived, paged apart; only the event stream's `run_archived` tells the
   * page it was archived (CORE-434).
   */
  archive() {
    this.hide(ARCHIVE_ITEM, REFUSED_ARCHIVE, RUN_ROW, RUN_SELECT);
    this.show(ARCHIVED_SECTION);
    this.set({
      runs: this.app.runs.filter((r) => r.id !== RUN_ID),
      runCount: this.app.runCount - 1,
      archivedRunIds: [RUN_ID],
    });
  }
  openRunsTab() {
    this.hide(TRIGGERS_LIST, TRIGGER_ROW, NEW_PIPELINE, PIPELINE_ROW);
    this.show(RUNS_TAB_OPEN, NEW_RUN);
    // The tour's Run, archived, is in the section Archived (folded), no longer in the list.
    if (this.app.archivedRunIds.includes(RUN_ID)) this.show(ARCHIVED_SECTION);
    else this.show(RUN_ROW, RUN_SELECT);
  }
  openTriggers() {
    this.hide(RUNS_TAB_OPEN, NEW_RUN, RUN_ROW, RUN_SELECT, ARCHIVED_SECTION);
    this.show(TRIGGERS_LIST, TRIGGER_ROW);
  }
  openPipelines() {
    this.hide(RUNS_TAB_OPEN, NEW_RUN, RUN_ROW, RUN_SELECT, ARCHIVED_SECTION, TRIGGERS_LIST, TRIGGER_ROW);
    this.show(NEW_PIPELINE, PIPELINE_ROW);
  }
}

/** What the reader does on each step. Acknowledge steps need nothing: Next. */
function gestures(fake: FakeApp): Record<string, () => void> {
  const read = () => {};
  return {
    "open-run": () => fake.openRun(),
    canvas: read,
    "left-panel": read,
    "right-panel": read,
    "open-implementer": () => fake.clickImplementer(),
    outputs: () => fake.openCode(),
    "output-viewer": () => fake.closeCode(),
    terminal: () => fake.unfoldTerminal(),
    "open-end-edge": () => fake.clickEndEdge(),
    "open-start": () => fake.clickStart(),
    "runs-tab": read,
    "status-icon": () => fake.hoverStatusIcon(),
    worktree: read,
    "archive-run": () => {
      fake.archive();
    },
    "triggers-tab": () => fake.openTriggers(),
    "pipelines-tab": () => fake.openPipelines(),
    "settings-button": read,
    "stats-button": read,
  };
}

/** Play the tour: on each step, check its target is there, do the gesture, then
 *  let the machine observe and press Next when the card asks for it. */
function walk(
  fake: FakeApp,
  /** Called on entering each step, before its gesture (the replay probe). */
  onStep?: (run: TourRun, now: number) => void,
): { run: TourRun; visited: string[] } {
  const script = gestures(fake);
  let run = beginSteps(TOUR, startTour(TOUR, fake.obs()), fake.obs());
  const visited: string[] = [];
  let now = 0;
  while (run.phase === "running") {
    const step = currentStep(TOUR, run)!;
    visited.push(step.id);
    onStep?.(run, now);
    const targets = step.target(fake.obs());
    expect(targets.length, `${step.id} has a target`).toBeGreaterThan(0);
    for (const s of targets) expect(fake.obs().present(s), `${step.id} target ${s}`).toBe(true);
    script[step.id]();
    now += 100;
    run = observeTour(TOUR, run, fake.obs(), now);
    if (run.phase !== "running") break;
    if (currentStep(TOUR, run)?.id === step.id) {
      expect(needsConfirm(TOUR, run, fake.obs()), `${step.id} is waiting for Next`).toBe(true);
      const next = confirmStep(TOUR, run, fake.obs());
      expect(next, `${step.id} Next is enabled`).not.toBe(run);
      run = next;
    }
  }
  return { run, visited };
}

beforeEach(async () => {
  vi.clearAllMocks();
  localStorage.clear();
  localStorage.setItem("pdo.tour.identity", ME);
  await prepare();
});

const stepById = (id: string) => STEPS.find((s) => s.id === id)!;

describe("walking the whole tour", () => {
  it("reaches the end in the spec's order, on the tour's Run rather than the newest", () => {
    const fake = new FakeApp();
    const { run, visited } = walk(fake);

    expect(run.phase).toBe("finished");
    expect(visited).toEqual([
      "open-run",
      "canvas",
      "left-panel",
      "right-panel",
      "open-implementer",
      "outputs",
      "output-viewer",
      "terminal",
      "open-end-edge",
      "open-start",
      "runs-tab",
      "status-icon",
      "worktree",
      "archive-run",
      "triggers-tab",
      "pipelines-tab",
      "settings-button",
      "stats-button",
    ]);
  });

  it("is eighteen steps: twelve gestures, two of them asking for a click only when their subject is hidden", () => {
    expect(STEPS).toHaveLength(18);
    const gestures = STEPS.filter((s) => s.done).map((s) => s.id);
    expect(gestures).toEqual([
      "open-run",
      "open-implementer",
      "outputs",
      "output-viewer",
      "terminal",
      "open-end-edge",
      "open-start",
      "runs-tab",
      "status-icon",
      "archive-run",
      "triggers-tab",
      "pipelines-tab",
    ]);
    // Start comes after the edge: ordinary nodes first, special ones next (Q12).
    expect(STEPS.findIndex((s) => s.id === "open-start")).toBeGreaterThan(
      STEPS.findIndex((s) => s.id === "open-end-edge"),
    );
  });
});

describe("gestures advance only on the observed state", () => {
  /** The gesture is done: the card stays, now asking for Next, and Next moves on. */
  function expectStopsForNext(run: TourRun, fake: FakeApp, now: number) {
    const after = observeTour(TOUR, run, fake.obs(), now);
    expect(after.index, "stops on the satisfied body").toBe(run.index);
    expect(needsConfirm(TOUR, after, fake.obs())).toBe(true);
    expect(confirmStep(TOUR, after, fake.obs()).index).toBe(run.index + 1);
  }

  function at(id: string, fake: FakeApp): TourRun {
    let run = beginSteps(TOUR, startTour(TOUR, fake.obs()), fake.obs());
    // Entered on the state as it is now — not on step 1's, which the Run
    // already being open satisfies.
    run = { ...run, index: STEPS.findIndex((s) => s.id === id), satisfiedOnEntry: false };
    return run;
  }

  it("waits for the tour's Run to be open, not just any Run", () => {
    const fake = new FakeApp();
    const run = at("open-run", fake);
    fake.set({ activeRunId: "run-other" });
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.openRun();
    expect(observeTour(TOUR, run, fake.obs(), 200).index).toBe(run.index + 1);
  });

  it("holds the open-run step on the Pipelines tab until the Run opens", () => {
    const fake = new FakeApp();
    fake.openPipelines();
    const run = at("open-run", fake);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.openRunsTab();
    expect(observeTour(TOUR, run, fake.obs(), 200).index).toBe(run.index);
    fake.openRun();
    expect(observeTour(TOUR, run, fake.obs(), 300).index).toBe(run.index + 1);
  });

  it("sends a reader on another tab to the Runs tab for their Run", () => {
    const fake = new FakeApp();
    fake.hide(RUN_ROW);
    expect(stepById("open-run").target(fake.obs())).toEqual([RUNS_TAB]);
    fake.show(RUN_ROW);
    expect(stepById("open-run").target(fake.obs())).toEqual([RUN_ROW]);
  });

  it("does not take reviewer for implementer", () => {
    const fake = new FakeApp();
    fake.openRun();
    const run = at("open-implementer", fake);
    fake.select("node", "reviewer");
    fake.show(INSPECTOR_RUN);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.clickImplementer();
    expectStopsForNext(run, fake, 200);
  });

  it("points at reviewer → End, and the loop edge does not count", () => {
    const fake = new FakeApp();
    fake.openRun();
    const run = at("open-end-edge", fake);
    expect(stepById("open-end-edge").target(fake.obs())).toEqual([END_EDGE, END_PILL]);
    fake.select("edge", null, 2); // reviewer → implementer, verdict = fail
    fake.show(EDGE_PANEL);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.clickEndEdge();
    expectStopsForNext(run, fake, 200);
    expect(stepBody(stepById("open-end-edge"), fake.obs())).toContain("verdict = pass");
  });

  it("lights the edge alone while its condition pill is not rendered", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.hide(END_PILL);
    expect(stepById("open-end-edge").target(fake.obs())).toEqual([END_EDGE]);
  });

  it("advances on Start only once its inspector shows the Run's prompt", () => {
    const fake = new FakeApp();
    fake.openRun();
    const run = at("open-start", fake);
    fake.select("node", "start");
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.show(START_INSPECTOR);
    expectStopsForNext(run, fake, 200);
    expect(stepBody(stepById("open-start"), fake.obs())).toContain("shown on the right");
  });

  it("says why Start is worth a click before asking for it", () => {
    const fake = new FakeApp();
    fake.openRun();
    expect(stepBody(stepById("open-start"), fake.obs())).toMatch(/^Click Start at the top to see the prompt this Run was started with/);
  });

  it("asks for the code output to be opened, then stops on the viewer for Next", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.clickImplementer();
    const step = stepById("outputs");
    const run = at("outputs", fake);
    expect(step.target(fake.obs())).toEqual([CODE_ROW]);
    expect(stepBody(step, fake.obs())).toMatch(/Click code/);
    expect(needsConfirm(TOUR, run, fake.obs()), "no Next before the click").toBe(false);
    expect(observeTour(TOUR, run, fake.obs(), 100).index, "no advance before the click").toBe(run.index);
    fake.openCode();
    // Re-aimed onto the viewer, lit as a page to read.
    expect(step.target(fake.obs())).toEqual([CODE_VIEWER]);
    expect(stepSoft(step, fake.obs())).toBe(true);
    expectStopsForNext(run, fake, 200);
  });

  it("asks for the viewer to be closed, and advances by itself once it is", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.clickImplementer();
    fake.openCode();
    const step = stepById("output-viewer");
    const run = at("output-viewer", fake);
    expect(step.target(fake.obs())).toEqual([CODE_VIEWER]);
    expect(step.done!(fake.obs()), "not done while the viewer is up").toBe(false);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.closeCode();
    const after = observeTour(TOUR, run, fake.obs(), 200);
    // Closing destroys the target: that is the step done, not a missing target.
    expect(after.phase).toBe("running");
    expect(currentStep(TOUR, after)?.id).toBe("terminal");
  });

  it("keeps the implementer step satisfied and lit while the reader explores the Config tab", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.clickImplementer();
    fake.openConfigTab();
    const step = stepById("open-implementer");
    expect(step.done!(fake.obs())).toBe(true);
    expect(stepReadOnly(step, fake.obs())).toEqual([RIGHT]);
  });

  it("sends a reader left on the Config tab back to the Run tab for the outputs and the terminal", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.clickImplementer();
    fake.openConfigTab();
    for (const id of ["outputs", "terminal"]) {
      const step = stepById(id);
      expect(step.target(fake.obs()), id).toEqual([TAB_RUN]);
      expect(stepBody(step, fake.obs()), id).toMatch(/^Click the Run tab/);
    }
    fake.openRunTab();
    expect(stepById("outputs").target(fake.obs())).toEqual([CODE_ROW]);
    expect(stepById("terminal").target(fake.obs())).toEqual([TERMINAL_RESTORE]);
  });

  it("does not let the tour walk on to the terminal behind an open viewer", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.clickImplementer();
    const run = at("outputs", fake);
    // Next on the outputs step is refused until the viewer is observed open…
    expect(confirmStep(TOUR, run, fake.obs())).toBe(run);
    fake.openCode();
    const next = confirmStep(TOUR, run, fake.obs());
    // …and it lands on the close-the-viewer step, not the terminal.
    expect(currentStep(TOUR, next)?.id).toBe("output-viewer");
    expect(next.satisfiedOnEntry).toBe(false);
  });

  it("asks for the folded terminal to be unfolded, then stops on it for Next", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.clickImplementer();
    const step = stepById("terminal");
    const run = at("terminal", fake);
    expect(step.target(fake.obs())).toEqual([TERMINAL_RESTORE]);
    expect(stepBody(step, fake.obs())).toMatch(/^Click the ended session bar/);
    expect(needsConfirm(TOUR, run, fake.obs()), "no Next before the click").toBe(false);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.unfoldTerminal();
    expect(step.target(fake.obs())).toEqual([TERMINAL]);
    expectStopsForNext(run, fake, 200);
    expect(stepBody(step, fake.obs())).toContain("frozen");
  });

  it("does not stop the tour while the terminal is folded, however long the reader takes", () => {
    const fake = new FakeApp();
    fake.openRun();
    fake.clickImplementer();
    const run = at("terminal", fake);
    expect(observeTour(TOUR, run, fake.obs(), 60_000).phase).toBe("running");
  });

  it("sends a reader who left the Runs tab back to it before the steps that read the list", () => {
    const fake = new FakeApp();
    fake.openTriggers();
    const step = stepById("runs-tab");
    const run = at("runs-tab", fake);
    expect(step.target(fake.obs())).toEqual([RUNS_TAB]);
    expect(stepBody(step, fake.obs())).toMatch(/^Click Runs/);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.openRunsTab();
    expect(step.target(fake.obs())).toEqual([RUNS_TAB, NEW_RUN]);
    expectStopsForNext(run, fake, 200);
  });

  it("only asks for Next on the Runs tab when it is already open", () => {
    const fake = new FakeApp();
    fake.openRun();
    const run = at("open-start", fake);
    // The step before is really done: Next moves on from it onto the Runs tab.
    fake.clickStart();
    const entered = confirmStep(TOUR, run, fake.obs());
    expect(currentStep(TOUR, entered)?.id).toBe("runs-tab");
    expect(entered.satisfiedOnEntry).toBe(true);
    expect(needsConfirm(TOUR, entered, fake.obs())).toBe(true);
  });

  it("keeps the archive step on the row, re-aims it onto the dialog of a refused work, then waits for Next on the Archived section", () => {
    const fake = new FakeApp();
    const step = stepById("archive-run");
    const run = at("archive-run", fake);
    expect(step.target(fake.obs())).toEqual([RUN_ROW]);
    expect(stepBody(step, fake.obs())).toMatch(/^Hover your Run's row and click Archive/);
    fake.show(`${t("run-menu-cleanup")}[data-run-id="another-run"]`);
    expect(step.target(fake.obs()), "another Run's menu is not the tour's").toEqual([RUN_ROW]);
    fake.openRunMenu();
    expect(step.target(fake.obs()), "the menu is a portal: its Archive entry is lit").toEqual([ARCHIVE_ITEM]);
    expect(stepSoft(step, fake.obs()), "the whole menu stays clickable").toBe(true);
    fake.refuseArchive();
    expect(step.target(fake.obs())).toEqual([REFUSED_ARCHIVE]);
    expect(stepBody(step, fake.obs())).toMatch(/Archive anyway deletes that work/);
    expect(stepSoft(step, fake.obs())).toBe(false);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
    fake.archive();
    expect(fake.app.runs.some((r) => r.id === RUN_ID), "the list no longer holds it").toBe(false);
    const after = observeTour(TOUR, run, fake.obs(), 200);
    expect(after.index, "stops on the archived Run").toBe(run.index);
    expect(needsConfirm(TOUR, after, fake.obs())).toBe(true);
    expect(step.target(fake.obs()), "the row moved to the section Archived").toEqual([ARCHIVED_SECTION]);
    fake.show(RUN_ROW);
    expect(step.target(fake.obs()), "the section open, the row itself").toEqual([RUN_ROW]);
    expect(stepBody(step, fake.obs())).toMatch(/Archived section/);
    expect(stepBody(step, fake.obs()), "the row shows no archive icon").not.toMatch(/archive icon/);
    expect(stepBody(step, fake.obs())).not.toMatch(/grey|dot/);
  });

  it("advances on the tour's Run archived only, never on another Run's archive", () => {
    const fake = new FakeApp();
    const run = at("archive-run", fake);
    fake.set({ archivedRunIds: ["run-other"] });
    expect(needsConfirm(TOUR, observeTour(TOUR, run, fake.obs(), 100), fake.obs())).toBe(false);
    fake.archive();
    expect(needsConfirm(TOUR, observeTour(TOUR, run, fake.obs(), 200), fake.obs())).toBe(true);
  });

  it("lets the archive be skipped, leaving the Run as it is", () => {
    const fake = new FakeApp();
    const run = at("archive-run", fake);
    expect(stepById("archive-run").skippable).toBe(true);
    const skipped = skipStep(TOUR, run, fake.obs());
    expect(currentStep(TOUR, skipped)?.id).toBe("triggers-tab");
    expect(fake.app.runs.find((r) => r.id === RUN_ID)?.status).toBe("completed");
  });

  it("re-aims the Triggers step onto the example Trigger's row once the tab is open", () => {
    const fake = new FakeApp();
    const step = stepById("triggers-tab");
    expect(step.target(fake.obs())).toEqual([TRIGGERS_TAB]);
    fake.openTriggers();
    expect(step.target(fake.obs())).toEqual([TRIGGER_ROW]);
    expect(stepBody(step, fake.obs())).toContain(`This is \`${MY_TRIGGER}\`, set up for the tour`);
  });

  it("re-aims the Pipelines step onto tutorial-overview, with one sentence for First pipeline", () => {
    const fake = new FakeApp();
    const step = stepById("pipelines-tab");
    expect(step.target(fake.obs())).toEqual([PIPELINES_TAB]);
    fake.openPipelines();
    expect(step.target(fake.obs())).toEqual([PIPELINE_ROW]);
    expect(stepBody(step, fake.obs())).toContain("First pipeline");
  });

  it("aims the status-icon step at the row's leading slot, never at the icon hover hides", () => {
    const step = stepById("status-icon");
    const targets = step.target(new FakeApp().obs());
    expect(targets).toEqual([RUN_SELECT]);
    // The resting dot is `display: none` while the row is hovered: a hole on it
    // collapsed under the pointer and the card jumped — the flicker loop.
    for (const target of targets) expect(target).not.toContain("run-status-dot");
  });

  it("explains the Status icon by its shape, never by its colour", () => {
    const step = stepById("status-icon");
    expect(step.title).toBe("The status icon");
    const body = stepBody(step, new FakeApp().obs());
    expect(body).toBe(
      "Its shape tells you where the Run is: a check means finished, a turning circle means running, a question mark means it waits for you. Hover it for details.",
    );
    expect(body).not.toMatch(/green|orange|blue|red|colou?r|dot/i);
    expect(step.waitingFor).toBe("the status icon of your Run");
  });

  it("advances once the reader hovers their Run's status icon, and says so in its footer", () => {
    const step = stepById("status-icon");
    // The mockup's footer: Skip on the left, the gesture on the right, no Next.
    expect(step.skippable).toBe(true);
    expect(step.advanceHint).toBe("Hover the status icon of your Run");
    expect(step.confirm).toBeUndefined();

    const fake = new FakeApp();
    fake.openRunsTab();
    const run = at("status-icon", fake);
    expect(observeTour(TOUR, run, fake.obs(), 100).index, "waits while nothing is hovered").toBe(run.index);
    fake.hoverStatusIcon();
    expect(observeTour(TOUR, run, fake.obs(), 200).index).toBe(run.index + 1);
  });

  it("does not take another row's status icon for the reader's", () => {
    const fake = new FakeApp();
    fake.openRunsTab();
    fake.show(`[data-run-row="run-other"] ${t("run-select-control")}:hover`);
    const run = at("status-icon", fake);
    expect(observeTour(TOUR, run, fake.obs(), 100).index).toBe(run.index);
  });

  it("draws four Status icons inside the card, each named by its shape", () => {
    const illustration = stepById("status-icon").illustration!;
    expect(illustration.kind).toBe("rows");
    expect(illustration.rows.map((r) => [r.status, r.label])).toEqual([
      ["completed", "a check: finished"],
      ["running", "a turning circle: running"],
      ["awaiting_user", "a question mark: waits for you"],
      ["failed", "a cross: failed"],
    ]);
  });

  it("keeps the panel a gesture opened lit and read-only, and only once it is open", () => {
    const fake = new FakeApp();
    fake.openRun();
    expect(stepReadOnly(stepById("open-implementer"), fake.obs()), "nothing to light before the click").toEqual([]);
    fake.clickImplementer();
    expect(stepReadOnly(stepById("open-implementer"), fake.obs())).toEqual([RIGHT]);
    expect(stepReadOnly(stepById("outputs"), fake.obs())).toEqual([RIGHT]);
    expect(stepReadOnly(stepById("terminal"), fake.obs())).toEqual([RIGHT]);
    // FP of CORE-227 (Overview 8): an enlarged terminal covers the window; the
    // right panel's box under it would draw a dashed outline across it.
    fake.show(t("terminal-fullsize"));
    expect(stepReadOnly(stepById("terminal"), fake.obs())).toEqual([]);
    fake.hide(t("terminal-fullsize"));
    // The inspector's tabs stay clickable inside the read-only panel.
    // ADR-0085: on a Run followed in « pilotage » the second tab is Config, not Edit.
    expect(stepById("open-implementer").explore).toContain(TAB_CONFIG);
    expect(stepById("open-implementer").explore).not.toContain(t("inspector-tab-edit"));
    // With the viewer up its backdrop covers the panel: nothing else is lit.
    fake.openCode();
    expect(stepReadOnly(stepById("outputs"), fake.obs())).toEqual([]);
    fake.closeCode();

    expect(stepReadOnly(stepById("open-end-edge"), fake.obs())).toEqual([]);
    fake.clickEndEdge();
    expect(stepReadOnly(stepById("open-end-edge"), fake.obs())).toEqual([RIGHT]);
    expect(stepReadOnly(stepById("open-start"), fake.obs())).toEqual([]);
    fake.clickStart();
    expect(stepReadOnly(stepById("open-start"), fake.obs())).toEqual([RIGHT]);
  });

  it("pins side bubbles only once the gesture is done: input, condition, the Run's prompt", () => {
    const fake = new FakeApp();
    fake.openRun();
    expect(stepAsides(stepById("open-implementer"), fake.obs())).toEqual([]);
    expect(stepAsides(stepById("open-end-edge"), fake.obs())).toEqual([]);
    expect(stepAsides(stepById("open-start"), fake.obs())).toEqual([]);

    fake.clickImplementer();
    expect(stepAsides(stepById("open-implementer"), fake.obs()).map((a) => a.target)).toEqual([TASK_ROW, TAB_CONFIG]);
    fake.clickEndEdge();
    const [condition] = stepAsides(stepById("open-end-edge"), fake.obs());
    expect(condition.target).toBe(EDGE_CONDITION);
    expect(condition.text).toContain("verdict = pass");
    fake.clickStart();
    const [prompt] = stepAsides(stepById("open-start"), fake.obs());
    expect(prompt.target).toBe(START_INPUT);
    expect(prompt.text).toMatch(/input this Run was started with/);
  });

  it("lights Settings and Stats without asking for a click", () => {
    for (const id of ["settings-button", "stats-button"]) {
      const step = stepById(id);
      expect(step.done, id).toBeUndefined();
    }
    expect(stepById("settings-button").target(new FakeApp().obs())).toEqual([t("open-settings")]);
    expect(stepById("stats-button").target(new FakeApp().obs())).toEqual([t("open-stats")]);
  });

  // PDO-v2 #43: the right pane folds away when it has nothing to show.
  it("says what the right pane shows with nothing selected: Pipeline info", () => {
    expect(stepBody(stepById("right-panel"), new FakeApp().obs())).toContain("Pipeline info");
    expect(stepById("right-panel").target(new FakeApp().obs())).toEqual([RIGHT]);
  });

  it("draws the canvas as a zone to roam in", () => {
    expect(stepSoft(stepById("canvas"), new FakeApp().obs())).toBe(true);
  });

  it("points to First run in one sentence, from the Runs tab and the terminal", () => {
    const fake = new FakeApp();
    expect(stepBody(stepById("runs-tab"), fake.obs())).toContain("First run");
    fake.unfoldTerminal();
    expect(stepBody(stepById("terminal"), fake.obs())).toContain("First run");
  });
});

describe("the copy", () => {
  it("gives every step a title without a full stop and a short body", () => {
    const fake = new FakeApp();
    fake.openRun();
    for (const step of STEPS) {
      expect(step.title, step.id).not.toMatch(/\.$/);
      const sentences = stepBody(step, fake.obs()).split(/(?<=[.!?])\s+/).filter(Boolean);
      expect(sentences.length, step.id).toBeLessThanOrEqual(3);
      expect(step.waitingFor.length, step.id).toBeGreaterThan(0);
    }
  });

  it("recaps what happened to the Run", () => {
    const fake = new FakeApp();
    expect(recapOf(TOUR, fake.app).find((b) => b.label === "Run")?.text).toMatch(/still in your list/);
    fake.archive();
    expect(recapOf(TOUR, fake.app).find((b) => b.label === "Run")?.text).toMatch(/archived/);
  });

  it("names this browser's Run in the open-run step", () => {
    const fake = new FakeApp();
    expect(stepBody(stepById("open-run"), fake.obs())).toContain(`Click \`${MY_RUN}\` in the list.`);
    fake.openRun();
    expect(stepBody(stepById("open-run"), fake.obs())).toContain(`\`${MY_RUN}\` is open.`);
  });

  it("asks a reader on the Pipelines tab to click Runs first, then their Run", () => {
    const fake = new FakeApp();
    fake.openPipelines();
    const body = stepBody(stepById("open-run"), fake.obs());
    expect(body).toMatch(/^Click Runs/);
    expect(body).toContain(`\`${MY_RUN}\``);
    fake.openRunsTab();
    const after = stepBody(stepById("open-run"), fake.obs());
    expect(after).toContain(`Click \`${MY_RUN}\` in the list.`);
    expect(after).not.toMatch(/^Click Runs/);
  });

  it("asks a reader on the Triggers tab to click Runs first", () => {
    const fake = new FakeApp();
    fake.openTriggers();
    expect(stepBody(stepById("open-run"), fake.obs())).toMatch(/^Click Runs/);
  });
});

// ---- the pipeline ---------------------------------------------------------

describe("the tutorial-overview pipeline", () => {
  const here = dirname(fileURLToPath(import.meta.url));
  const fixture = readFileSync(
    resolve(here, "../../../../scripts/readme-media/fixture/targets/implement-review.yaml"),
    "utf-8",
  );
  const views = (yaml: string) =>
    [...yaml.matchAll(/- id: (\w+)[\s\S]*?view: \{ x: (-?\d+), y: (-?\d+) \}/g)].map((m) => `${m[1]}@${m[2]},${m[3]}`);
  const anchors = (yaml: string) => [...yaml.matchAll(/(source|target)_anchor: \{[^}]+\}/g)].map((m) => m[0]);

  it("takes implement-review's layout: node positions and edge anchors", () => {
    expect(views(OVERVIEW_PIPELINE_YAML)).toEqual(views(fixture));
    expect(anchors(OVERVIEW_PIPELINE_YAML)).toEqual(anchors(fixture));
  });

  it("has two script nodes and no image_list port", () => {
    expect(OVERVIEW_PIPELINE_YAML.match(/type: script/g)).toHaveLength(2);
    expect(OVERVIEW_PIPELINE_YAML).not.toContain("type: agent");
    expect(OVERVIEW_PIPELINE_YAML).not.toContain("image_list");
    expect(OVERVIEW_PIPELINE_YAML).not.toContain("pin_harness");
  });

  it("routes reviewer → End on verdict = pass and back on verdict = fail", () => {
    const edges = OVERVIEW_PIPELINE_YAML.split("edges:")[1];
    expect(edges).toMatch(/node: reviewer, port: review \}\n\s+target: \{ node: end[\s\S]*?verdict: \{ eq: pass \}/);
    expect(edges).toMatch(/node: reviewer, port: review \}\n\s+target: \{ node: implementer[\s\S]*?verdict: \{ eq: fail \}/);
  });

  it("writes readable lines and valid outputs, and never commits", () => {
    for (const body of [IMPLEMENTER_SCRIPT, REVIEWER_SCRIPT]) {
      expect(body).toMatch(/^#!\/usr\/bin\/env bash/);
      expect(body).toContain("set -euo pipefail");
      expect(body).toMatch(/echo "/);
      expect(body).not.toMatch(/git (add|commit)/);
      // It completes from inside its session, then waits for the reap, so the
      // daemon's pane snapshot still has the lines to freeze — and it leaves
      // on a poll of its own pane rather than a sleep that would outlive it.
      expect(body).toMatch(/\npdo complete\n/);
      expect(body).toContain('tmux display-message -p -t "${TMUX_PANE:-}"');
      expect(body).not.toMatch(/\n(exec )?sleep \d{2,}/);
    }
    expect(IMPLEMENTER_SCRIPT).toContain('> "$PDO_OUTPUT_CODE"');
    expect(REVIEWER_SCRIPT).toContain('> "$PDO_OUTPUT_REVIEW"');
    expect(REVIEWER_SCRIPT).toMatch(/---\nverdict: pass\n---/);
    expect(REVIEWER_SCRIPT).toContain("```mermaid");
  });

  it("is written once, with both script bodies, and left alone when it exists", async () => {
    const prepareStep = TOUR.intro!.prepare.find((p) => p.id === "pipeline")!;
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([]);
    await prepareStep.run();
    expect(api.createPipeline).toHaveBeenCalledWith(TUTORIAL_OVERVIEW_PIPELINE_ID);
    const [, yaml, prompts] = vi.mocked(api.savePipeline).mock.calls.at(-1)!;
    expect(yaml).toBe(OVERVIEW_PIPELINE_YAML);
    expect(prompts).toEqual({ implementer: IMPLEMENTER_SCRIPT, reviewer: REVIEWER_SCRIPT });

    vi.mocked(api.createPipeline).mockClear();
    vi.mocked(api.savePipeline).mockClear();
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([{ id: TUTORIAL_OVERVIEW_PIPELINE_ID } as never]);
    await prepareStep.run();
    expect(api.createPipeline).not.toHaveBeenCalled();
    expect(api.savePipeline).not.toHaveBeenCalled();
  });

  it("makes the Library the left panel shows re-read the list, so the Pipelines step finds it", async () => {
    const prepareStep = TOUR.intro!.prepare.find((p) => p.id === "pipeline")!;
    useEditStore.setState({ pipelines: [] });
    vi.mocked(api.fetchPipelines)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce([{ id: TUTORIAL_OVERVIEW_PIPELINE_ID } as never]);
    await prepareStep.run();
    expect(useEditStore.getState().pipelines.map((p) => p.id)).toEqual([TUTORIAL_OVERVIEW_PIPELINE_ID]);
  });
});

// ---- the preparations -----------------------------------------------------

describe("the Run the preparation waits for", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("reuses the newest completed, unarchived Run of this Identité de tour", async () => {
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([
      listEntry({ run_id: "run-archived", status: "archived" }),
      listEntry({ run_id: "run-mine", pipeline_name: "mine" }),
      listEntry({ run_id: "run-done" }),
      listEntry({ run_id: "run-older" }),
    ]);
    vi.mocked(api.fetchRun).mockResolvedValueOnce(runState({ run_id: "run-done" }));

    await prepareCompletedRun();

    expect(api.createRun).not.toHaveBeenCalled();
    expect(overviewRunId()).toBe("run-done");
  });

  it("ignores a newer Run of another Identité de tour and the unsuffixed Run of before", async () => {
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([
      listEntry({ run_id: "run-neighbour", name: OTHER_RUN }),
      listEntry({ run_id: "run-legacy", name: OVERVIEW_RUN_NAME }),
    ]);
    vi.mocked(api.fetchRun).mockResolvedValueOnce(runState({ run_id: "run-new", status: "completed" }));

    await prepareCompletedRun();

    expect(api.createRun).toHaveBeenCalledWith(expect.objectContaining({ name: MY_RUN }));
    const read = vi.mocked(api.fetchRun).mock.calls.map((c) => c[0]);
    expect(read).not.toContain("run-neighbour");
    expect(read).not.toContain("run-legacy");
    expect(overviewRunId()).toBe("run-new");
  });

  it("takes its own Run back even when another identity's is newer", async () => {
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([
      listEntry({ run_id: "run-neighbour", name: OTHER_RUN }),
      listEntry({ run_id: "run-mine" }),
    ]);
    vi.mocked(api.fetchRun).mockResolvedValueOnce(runState({ run_id: "run-mine" }));

    await prepareCompletedRun();

    expect(api.createRun).not.toHaveBeenCalled();
    expect(overviewRunId()).toBe("run-mine");
  });

  it("gives two identities two Runs: each browser launches and visits its own", async () => {
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([]);
    vi.mocked(api.createRun).mockResolvedValueOnce({ run_id: "run-a" } as never);
    vi.mocked(api.fetchRun).mockResolvedValueOnce(runState({ run_id: "run-a", name: MY_RUN }));
    await prepareCompletedRun();
    expect(overviewRunId()).toBe("run-a");

    // The neighbour's browser, a moment later: run-a is in the list, and not theirs.
    localStorage.setItem("pdo.tour.identity", OTHER);
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([listEntry({ run_id: "run-a", name: MY_RUN })]);
    vi.mocked(api.createRun).mockResolvedValueOnce({ run_id: "run-b" } as never);
    vi.mocked(api.fetchRun).mockResolvedValueOnce(runState({ run_id: "run-b", name: OTHER_RUN }));
    await prepareCompletedRun();

    expect(vi.mocked(api.createRun).mock.calls.map((c) => c[0].name)).toEqual([MY_RUN, OTHER_RUN]);
    expect(overviewRunId()).toBe("run-b");
  });

  it("launches a new Run once the last one was archived, and answers when it completes", async () => {
    vi.useFakeTimers();
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([listEntry({ status: "archived" })]);
    vi.mocked(api.fetchRun)
      .mockResolvedValueOnce(runState({ run_id: "run-new", status: "running" }))
      .mockResolvedValueOnce(runState({ run_id: "run-new", status: "completed" }));

    let answered = false;
    const pending = prepareCompletedRun().then(() => {
      answered = true;
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(answered, "not while the Run is still running").toBe(false);
    await vi.advanceTimersByTimeAsync(RUN_POLL_MS);
    await pending;

    expect(api.createRun).toHaveBeenCalledWith(
      expect.objectContaining({
        pipeline: TUTORIAL_OVERVIEW_PIPELINE_ID,
        pipeline_id: TUTORIAL_OVERVIEW_PIPELINE_ID,
        input: OVERVIEW_PROMPT,
        target_repo: TUTORIAL_REPO_PATH,
        name: MY_RUN,
        auto_name: false,
      }),
    );
    // The repository and the pipeline exist before the Run is asked for.
    expect(api.createRepo).toHaveBeenCalled();
    expect(overviewRunId()).toBe("run-new");
  });

  it("refuses a Run that ended anywhere but completed, quoting the reason", async () => {
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([]);
    vi.mocked(api.fetchRun).mockResolvedValueOnce(
      runState({ run_id: "run-new", status: "failed", failure_reason: "node reviewer failed: missing output review" }),
    );

    await expect(prepareCompletedRun()).rejects.toThrow(/ended `failed`.*missing output review/);
    expect(overviewRunId()).toBeNull();
  });

  it("refuses a Run parked awaiting a human", async () => {
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([]);
    vi.mocked(api.fetchRun).mockResolvedValueOnce(
      runState({ run_id: "run-new", status: "awaiting_user", awaiting_reason: "sandbox unavailable" }),
    );
    await expect(prepareCompletedRun()).rejects.toThrow(/awaiting_user.*sandbox unavailable/);
  });

  it("lets a daemon refusal at launch through, so the card can quote it", async () => {
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([]);
    vi.mocked(api.createRun).mockRejectedValueOnce(new Error("cannot launch run: script node(s) have an empty body: reviewer"));
    await expect(prepareCompletedRun()).rejects.toThrow("empty body");
  });

  it("stops polling once the card is gone", async () => {
    vi.useFakeTimers();
    vi.mocked(api.fetchRuns).mockResolvedValueOnce([listEntry({ status: "running" })]);
    vi.mocked(api.fetchRun).mockResolvedValue(runState({ status: "running" }));
    const abort = new AbortController();
    const pending = prepareCompletedRun(abort.signal);
    const settled = expect(pending).rejects.toThrow(/closed/);
    await vi.advanceTimersByTimeAsync(0);
    abort.abort();
    await settled;
    const calls = vi.mocked(api.fetchRun).mock.calls.length;
    await vi.advanceTimersByTimeAsync(RUN_POLL_MS * 5);
    expect(vi.mocked(api.fetchRun).mock.calls.length).toBe(calls);
    expect(api.createRun, "a running tour Run is waited for, not doubled").not.toHaveBeenCalled();
  });
});

describe("the example Trigger", () => {
  it("is created active, on the tour's pipeline, with a guard that always refuses", async () => {
    vi.mocked(api.fetchTriggers).mockResolvedValueOnce([]);
    await prepareExampleTrigger();

    expect(api.createTrigger).toHaveBeenCalledWith(
      expect.objectContaining({
        name: MY_TRIGGER,
        pipeline_id: TUTORIAL_OVERVIEW_PIPELINE_ID,
        target_repo: TUTORIAL_REPO_PATH,
        cron: "*/15 * * * *",
        guard_command: "false",
      }),
    );
    // Not sent disabled: the daemon creates a Trigger active.
    expect(vi.mocked(api.createTrigger).mock.calls[0][0]).not.toHaveProperty("enabled");
    expect(exampleTriggerId()).toBe("trg-new");
  });

  it("is picked up by its name when a previous pass left it behind", async () => {
    vi.mocked(api.fetchTriggers).mockResolvedValueOnce([
      { id: "trg-left", name: MY_TRIGGER, enabled: true, guard_command: "false" } as Trigger,
    ]);
    await prepareExampleTrigger();
    expect(api.createTrigger).not.toHaveBeenCalled();
    expect(api.updateTrigger).not.toHaveBeenCalled();
    expect(exampleTriggerId()).toBe("trg-left");
  });

  it("never picks up another identity's Trigger nor the unsuffixed one: this browser gets its own", async () => {
    vi.mocked(api.fetchTriggers).mockResolvedValueOnce([
      { id: "trg-neighbour", name: OTHER_TRIGGER, enabled: true, guard_command: "false" } as Trigger,
      { id: "trg-legacy", name: EXAMPLE_TRIGGER_NAME, enabled: true, guard_command: "false" } as Trigger,
    ]);
    await prepareExampleTrigger();
    expect(api.updateTrigger).not.toHaveBeenCalled();
    expect(api.createTrigger).toHaveBeenCalledWith(expect.objectContaining({ name: MY_TRIGGER }));
    expect(exampleTriggerId()).toBe("trg-new");
  });

  it("is put back active and harmless when it was left paused or edited", async () => {
    vi.mocked(api.fetchTriggers).mockResolvedValueOnce([
      { id: "trg-left", name: MY_TRIGGER, enabled: false, guard_command: "true" } as Trigger,
    ]);
    await prepareExampleTrigger();
    expect(api.updateTrigger).toHaveBeenCalledWith("trg-left", { enabled: true, guard_command: "false" });
  });

  it("is removed by the teardown — this identity's and the unsuffixed one of before, never another's", async () => {
    vi.mocked(api.fetchTriggers).mockResolvedValueOnce([
      { id: "a", name: MY_TRIGGER } as Trigger,
      { id: "b", name: "nightly" } as Trigger,
      { id: "c", name: MY_TRIGGER } as Trigger,
      { id: "d", name: OTHER_TRIGGER } as Trigger,
      { id: "e", name: EXAMPLE_TRIGGER_NAME } as Trigger,
    ]);
    await removeExampleTrigger();
    expect(vi.mocked(api.deleteTrigger).mock.calls.map((c) => c[0])).toEqual(["a", "c", "e"]);
    expect(exampleTriggerId()).toBeNull();
  });

  it("is removed for each identity by its own teardown only", async () => {
    const triggers = [{ id: "a", name: MY_TRIGGER } as Trigger, { id: "b", name: OTHER_TRIGGER } as Trigger];
    vi.mocked(api.fetchTriggers).mockResolvedValueOnce(triggers);
    await removeExampleTrigger();
    expect(vi.mocked(api.deleteTrigger).mock.calls.map((c) => c[0])).toEqual(["a"]);

    localStorage.setItem("pdo.tour.identity", OTHER);
    vi.mocked(api.fetchTriggers).mockResolvedValueOnce([triggers[1]]);
    await removeExampleTrigger();
    expect(vi.mocked(api.deleteTrigger).mock.calls.map((c) => c[0])).toEqual(["a", "b"]);
  });

  it("names this browser's Trigger when its removal fails", () => {
    expect(TOUR.teardown?.[0].failureTitle).toBe(`The example Trigger ${MY_TRIGGER} could not be removed`);
  });

  it("is the tour's only teardown: the pipeline and the Run stay", () => {
    expect(TOUR.teardown?.map((t) => t.id)).toEqual(["example-trigger"]);
    expect(TOUR.teardown?.[0].run).toBe(removeExampleTrigger);
  });
});

describe("the intro card", () => {
  it("prepares the repository, the pipeline, the Trigger and a completed Run", () => {
    expect(TOUR.intro!.prepare.map((p) => p.id)).toEqual(["repo", "pipeline", "trigger", "run"]);
    for (const item of TOUR.intro!.prepare) {
      expect(item.failureTitle.length, item.id).toBeGreaterThan(0);
      expect(item.ready, item.id).not.toBe(item.pending);
    }
  });

  it("suffixes only the Trigger and the Run, the objects of this Identité de tour", () => {
    const ready = Object.fromEntries(TOUR.intro!.prepare.map((p) => [p.id, p.ready]));
    expect(ready.trigger).toBe(`Example Trigger ${MY_TRIGGER} active (it never fires a Run)`);
    expect(ready.run).toBe(`Run ${MY_RUN} completed`);
    expect(ready.repo).toBe(`Training repository ${TUTORIAL_REPO_PATH} ready`);
    expect(ready.pipeline).toBe(`Pipeline ${TUTORIAL_OVERVIEW_PIPELINE_ID} in the Library`);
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
      outcomes.push({ from: currentStep(TOUR, r)!.id, ...probeReplay(TOUR, r, fake.obs(), now) });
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
        "open-run",
        "terminal",
      ]
    `);
  });

  /** Each one read and judged: its card still makes sense without its screen. */
  it("replays off screen only the steps that say what was done", () => {
    const { outcomes } = replays();
    expect(outcomes.filter((o) => o.offScreen).map((o) => o.from)).toMatchInlineSnapshot(`[]`);
  });

  /** Play the walk's gestures for every step before `stepId`, and enter it. */
  function at(fake: FakeApp, stepId: string): TourRun {
    const script = gestures(fake);
    const index = STEPS.findIndex((s) => s.id === stepId);
    for (const s of STEPS.slice(0, index)) script[s.id]();
    return { ...beginSteps(TOUR, startTour(TOUR, fake.obs()), fake.obs()), index };
  }

  /** The viewer is closed, which is the step done; but « close it » needs the
   *  viewer: Previous from the terminal step is greyed out. */
  it("does not replay Close the output once the viewer is closed", () => {
    const fake = new FakeApp();
    const run = at(fake, "terminal");
    expect(fake.obs().present(CODE_VIEWER)).toBe(false);
    expect(stepById("output-viewer").done!(fake.obs())).toBe(true);
    expect(canGoBack(TOUR, run, fake.obs())).toBe(false);
    expect(goBack(TOUR, run, fake.obs())).toBe(run);
  });

  /** From the viewer, the step that opened it comes back held for Next. */
  it("replays Open its output while the viewer is up, held for Next", () => {
    const fake = new FakeApp();
    let run = at(fake, "output-viewer");
    run = goBack(TOUR, run, fake.obs());
    expect(currentStep(TOUR, run)?.id).toBe("outputs");
    for (let now = 0; now <= 30_000; now += 1_000) run = observeTour(TOUR, run, fake.obs(), now);
    expect(run.phase).toBe("running");
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(true);
    expect(currentStep(TOUR, confirmStep(TOUR, run, fake.obs()))?.id).toBe("output-viewer");
  });

  /** Once Start is selected the edge no longer is: the edge step comes back
   *  live on the edge, and clicking it again stops for Next as the first time. */
  it("replays the edge step live from Start, and waits for Next once it is clicked again", () => {
    const fake = new FakeApp();
    let run = at(fake, "runs-tab");
    run = goBack(TOUR, run, fake.obs()); // open-start, satisfied
    run = goBack(TOUR, run, fake.obs());
    expect(currentStep(TOUR, run)?.id).toBe("open-end-edge");
    expect(run.satisfiedOnEntry).toBe(false);
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(false);

    fake.clickEndEdge();
    run = observeTour(TOUR, run, fake.obs(), 100);
    expect(currentStep(TOUR, run)?.id).toBe("open-end-edge");
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(true);
  });

  /** The edge panel took the terminal's place: the terminal step is greyed out
   *  from the edge step instead of coming back on a terminal that is not there. */
  it("does not replay the terminal step once the edge panel replaced it", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    let run = at(fake, "open-end-edge");
    script["open-end-edge"]();
    run = observeTour(TOUR, run, fake.obs(), 100);
    expect(currentStep(TOUR, run)?.id).toBe("open-end-edge");
    expect(canGoBack(TOUR, run, fake.obs())).toBe(false);
  });
});
