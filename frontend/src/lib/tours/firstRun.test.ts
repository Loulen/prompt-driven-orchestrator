/**
 * The *First run* tour definition (#824, extended by #825).
 *
 * Same two kinds of check as *First pipeline*. The **walk** plays the whole tour
 * against a simulated app — the New Run form, then the Run the launch created:
 * the user does exactly the gesture each step describes, and the machine must
 * reach `finished` without stalling. A step whose condition its own copy cannot
 * satisfy is caught here rather than by a person ten minutes into a real tour.
 *
 * Then the cases the walk cannot express: the two-beat targets (trigger, then the
 * option inside the popup), the wrong pick that must NOT advance, the refused
 * Launch, the unbounded wait and what it says when the node ends badly, and the
 * recap that names what the tour actually observed.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  canAdvance,
  canGoBack,
  confirmStep,
  copyBlockOf,
  currentStep,
  goBack,
  needsConfirm,
  observeTour,
  recapOf,
  skipStep,
  startTour,
  stepBody,
  stepNote,
  stepReadOnly,
  stepSoft,
  type TourRun,
} from "../tour";
import type {
  TourAppState,
  TourObservation,
  TourRunNode,
  TourRunSummary,
  TourStep,
} from "../tourDef";
import { FIRST_RUN_TOUR } from "./firstRun";
import {
  TUTORIAL_PROJECT_NAME,
  TUTORIAL_PROMPT,
  TUTORIAL_REPO_PATH,
  TUTORIAL_RUN_PIPELINE_ID,
  TUTORIAL_TERMINAL_LINE,
  firstRunName,
} from "./firstRunPreparation";
import { CARD_HEIGHT, CARD_WIDTH } from "../nodePlacement";
import { probeReplay, type ReplayOutcome } from "../../test/tourReplay";

const TOUR = FIRST_RUN_TOUR;

/** This browser's Identité de tour, pinned for every test. */
const ME = "k3x9";
const MY_RUN_NAME = `my-first-run-${ME}`;

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("pdo.tour.identity", ME);
});
const STEPS = TOUR.steps;

const t = (id: string) => `[data-testid="${id}"]`;

const RUNS_TAB = t("left-tab-runs");
const NEW_RUN = t("new-run-button");
const NAME_INPUT = t("run-name-input");
/** The whole Auto control, box and word (FP of CORE-227). */
const AUTO_NAME = t("auto-name");
const REPO_INPUT = t("target-repo-input");
const BROWSE = t("repo-browse-trigger");
const EXPLORER = t("repo-browser-modal");
const ENTRY = `${t("repo-browse-entry")}[data-entry-name="pdo-tutorial"]`;
const REPO_VALID = t("repo-valid");
const PIPELINE_TRIGGER = t("pipeline-select");
const PIPELINE_CHOSEN = `${PIPELINE_TRIGGER}[data-pipeline-id="${TUTORIAL_RUN_PIPELINE_ID}"]`;
const PIPELINE_OPTION = t(`pipeline-select-option-${TUTORIAL_RUN_PIPELINE_ID}`);
const AGENT_TRIGGER = t("run-agent-control");
const AGENT_POPOVER = t("run-agent-control-popover");
const AGENT_DEFAULT_ROW = t("run-agent-control-choice-default");
const AGENT_DEFAULT_CHOSEN = `${AGENT_TRIGGER}[data-choice="profile:default"]`;
const SKILLS_TRIGGER = t("run-skill-selector");
const SKILLS_POPOVER = t("run-skill-selector-popover");
const SKILLS_FOLDER = t("run-skill-selector-folder-skf-pdo");
const skillOption = (id: string) => t(`run-skill-selector-option-${id}`);
/** #849 — a skill reads as chosen by its **ticked box** in the popover. */
const skillChecked = (id: string) => `${t(`run-skill-selector-check-${id}`)}:checked`;
const PROMPT_INPUT = t("input-textarea");
// #825 — the reading half: the Run, its node, and what the node produced.
const NODE_ID = "assistant";
const NODE_CARD = `.react-flow__node[data-id="${NODE_ID}"]`;
const INSPECTOR_RUN = t("inspector-pane-run");
const TERMINAL = t("tmux-terminal");
const ENLARGED_TERMINAL = t("terminal-fullsize");
const COLLAPSE_TERMINAL = `${ENLARGED_TERMINAL} ${t("term-expand")}`;
const INTERRUPTED_BANNER = t("interrupted-banner");
const REOPEN = t("interrupted-reopen-btn");
const RELEASE = t("approve-btn-menu");
const APPROVE_MENU = '[role="menu"][aria-label="Approve options"]';
const AUTO_APPROVE_ENTRY = `${APPROVE_MENU} [role="menuitemcheckbox"]`;
const OUT_ROW = `${t("port-row")}[data-kind="output"][data-port="out"]`;
const OUT_MODAL = `${t("artifact-modal")}[data-port="out"]`;
const LAUNCH = t("launch-button");
const LAUNCH_ERROR = t("launch-error");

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

// ---- the simulator --------------------------------------------------------

/**
 * A stand-in for the app around the New Run form: which elements are on screen,
 * what the fields hold, and the Runs the instance has. The gestures below move it
 * the way the real UI does — opening the modal shows its fields, picking a folder
 * fills the repo field and validates it, Launch adds a Run and closes the modal.
 *
 * It starts with **two Runs already in the list**: this instance is not empty, so
 * a last step that merely asked "is there a Run?" would be satisfied before the
 * user pressed anything. And the instance is **shared**: {@link foreignLaunch}
 * is a neighbour's Launch, which puts a newer Run at the head of the list
 * without being this browser's.
 */
class FakeApp {
  app: TourAppState = {
    ...EMPTY_APP,
    runCount: 2,
    runs: [summary("r-old", "older"), summary("r-older", "oldest")],
  };
  /** Frozen at construction — what "did this tour cause it?" is measured against. */
  readonly baseline: TourAppState = { ...this.app };
  private dom = new Set<string>([RUNS_TAB, NEW_RUN]);
  private values: Record<string, string> = {};
  private texts: Record<string, string> = {};

  obs(): TourObservation {
    return {
      app: this.app,
      baseline: this.baseline,
      present: (selector) => this.dom.has(selector),
      value: (selector) => this.values[selector] ?? null,
      text: (selector) => this.texts[selector] ?? null,
    };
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
  say(selector: string, text: string) {
    this.texts[selector] = text;
    this.dom.add(selector);
  }

  openModal() {
    this.hide(NEW_RUN);
    this.show(NAME_INPUT, AUTO_NAME, REPO_INPUT, BROWSE, PIPELINE_TRIGGER, AGENT_TRIGGER, SKILLS_TRIGGER, PROMPT_INPUT, LAUNCH);
  }

  /** The explorer's own dialog, listing the training repo's row. */
  openExplorer() {
    this.show(EXPLORER, ENTRY);
  }

  pickRepo(path: string, valid: boolean) {
    this.hide(EXPLORER, ENTRY);
    this.type(REPO_INPUT, path);
    if (valid) this.show(REPO_VALID);
    else this.hide(REPO_VALID);
  }

  openPipelineMenu() {
    this.show(PIPELINE_OPTION);
  }
  choosePipeline(id: string) {
    this.hide(PIPELINE_OPTION);
    if (id === TUTORIAL_RUN_PIPELINE_ID) this.show(PIPELINE_CHOSEN);
    else this.hide(PIPELINE_CHOSEN);
  }

  openAgentPopover() {
    this.show(AGENT_POPOVER, AGENT_DEFAULT_ROW);
  }
  chooseProfile(id: string) {
    this.hide(AGENT_POPOVER, AGENT_DEFAULT_ROW);
    if (id === "default") this.show(AGENT_DEFAULT_CHOSEN);
    else this.hide(AGENT_DEFAULT_CHOSEN);
  }

  openSkillsPopover() {
    this.show(SKILLS_POPOVER, SKILLS_FOLDER, skillOption("pdo-orchestrate"), skillOption("pdo-interactive"));
  }
  /** Ticking leaves the picker open (#849): the box stays on screen, ticked. */
  tickSkill(id: string) {
    this.show(skillChecked(id));
  }
  /** Folding the picker takes its boxes with it — nothing is un-ticked, but
   *  nothing is readable either. */
  closeSkillsPopover() {
    this.hide(
      SKILLS_POPOVER,
      SKILLS_FOLDER,
      skillOption("pdo-orchestrate"),
      skillOption("pdo-interactive"),
      skillChecked("pdo-orchestrate"),
      skillChecked("pdo-interactive"),
    );
  }
  /** The folder's chevron: its rows go, the folder itself stays on screen. */
  collapseSkillsFolder() {
    this.hide(skillOption("pdo-orchestrate"), skillOption("pdo-interactive"));
  }
  /** A filter that matches nothing: even the PDO folder leaves the tree. */
  filterSkillsAway() {
    this.hide(SKILLS_FOLDER, skillOption("pdo-orchestrate"), skillOption("pdo-interactive"));
  }

  /** A launch the daemon accepted: the modal closes itself, the form hands the
   *  id it received to the app, and the Run is in the list. */
  launch(name = MY_RUN_NAME, id = "r-new") {
    this.hide(NAME_INPUT, AUTO_NAME, REPO_INPUT, BROWSE, PIPELINE_TRIGGER, AGENT_TRIGGER, SKILLS_TRIGGER, PROMPT_INPUT, LAUNCH);
    this.app = {
      ...this.app,
      runCount: this.app.runCount + 1,
      runs: [summary(id, name), ...this.app.runs],
      launchedRunId: id,
      // The list entry only. Its nodes arrive with the detail, which the UI
      // fetches when the Run is opened — which is what step 10 asks for.
      myRun: { id, name, nodes: [] },
    };
    this.show(runRow(id));
  }

  /** Somebody else's Launch on the same instance: a newer Run heads the list,
   *  and nothing this browser holds changes. */
  foreignLaunch(name = "my-first-run-zzzz", id = "r-foreign") {
    this.app = {
      ...this.app,
      runCount: this.app.runCount + 1,
      runs: [summary(id, name), ...this.app.runs],
    };
    this.show(runRow(id));
  }

  /** A launch the daemon refused: the modal stays, with its error line showing. */
  refuseLaunch(reason: string) {
    this.say(LAUNCH_ERROR, reason);
  }

  // ---- the reading half (#825) --------------------------------------------

  /** Clicking the Run's row: its tab opens on the canvas, and the detail lands
   *  with the node the tour is about to talk about. */
  openRun() {
    this.show(NODE_CARD);
    this.app = {
      ...this.app,
      activeRunId: this.app.myRun?.id ?? null,
      myRun: this.app.myRun
        ? {
            ...this.app.myRun,
            nodes: [{ id: NODE_ID, name: NODE_ID, type: "agent", status: "running", released: false }],
          }
        : null,
    };
  }

  /** Clicking the node card: the Run pane of the inspector takes over, with the
   *  live terminal and the completion guard's buttons in it. */
  selectNode() {
    this.show(INSPECTOR_RUN, TERMINAL, RELEASE);
    this.app = { ...this.app, selection: { kind: "node", id: NODE_ID, edgeIndex: null } };
  }

  /** Clicking Approve ▾'s chevron: its menu opens, in a portal. */
  openApproveMenu() {
    this.show(APPROVE_MENU, AUTO_APPROVE_ENTRY);
  }

  releaseCompletion() {
    this.hide(APPROVE_MENU, AUTO_APPROVE_ENTRY);
    this.patchNode({ released: true });
  }

  /** The node stops. Only a completed one leaves an output row behind. */
  finishNode(status = "completed") {
    this.hide(RELEASE);
    this.patchNode({ status });
    if (status === "completed") this.show(OUT_ROW);
  }

  openOutput() {
    this.show(OUT_MODAL);
  }

  private patchNode(patch: Partial<TourRunNode>) {
    const run = this.app.myRun;
    if (!run) return;
    this.app = {
      ...this.app,
      myRun: { ...run, nodes: run.nodes.map((n) => ({ ...n, ...patch })) },
    };
  }
}

const runRow = (id: string) => `[data-run-row="${id}"]`;

function summary(id: string, name: string): TourRunSummary {
  return { id, name, pipeline: TUTORIAL_RUN_PIPELINE_ID, status: "running" };
}

/** What the user does at each step. Keys are checked against the definition, so a
 *  new step with no gesture fails loudly instead of being walked past. */
function gestures(fake: FakeApp): Record<string, () => void> {
  return {
    "open-new-run": () => fake.openModal(),
    "name-run": () => fake.type(NAME_INPUT, MY_RUN_NAME),
    "browse-repo": () => fake.openExplorer(),
    "pick-repo": () => fake.pickRepo(TUTORIAL_REPO_PATH, true),
    "pick-pipeline": () => {
      fake.openPipelineMenu();
      fake.choosePipeline(TUTORIAL_RUN_PIPELINE_ID);
    },
    "pick-profile": () => {
      fake.openAgentPopover();
      fake.chooseProfile("default");
    },
    "add-skills": () => {
      fake.openSkillsPopover();
      fake.tickSkill("pdo-orchestrate");
      fake.tickSkill("pdo-interactive");
    },
    "write-prompt": () => fake.type(PROMPT_INPUT, TUTORIAL_PROMPT),
    launch: () => fake.launch(),
    "find-run": () => fake.openRun(),
    "open-node": () => fake.selectNode(),
    // Nothing observable: what happens in tmux is a pane of text. The walk's
    // `Next` is the gesture.
    "talk-to-agent": () => {},
    "release-completion": () => {
      fake.openApproveMenu();
      fake.releaseCompletion();
    },
    "wait-for-node": () => fake.finishNode("completed"),
    "open-output": () => fake.openOutput(),
  };
}

/** Drive the machine the way the host does, one step at a time. */
function walk(
  fake: FakeApp,
  script: Record<string, () => void>,
  /** Called on entering each step, before its gesture (the replay probe). */
  onStep?: (run: TourRun, now: number) => void,
) {
  let run = startTour(TOUR, fake.obs());
  // A tour with an intro opens on its card; the walk is about the steps.
  expect(run.phase).toBe("intro");
  run = { ...run, phase: "running" as const };
  let clock = 0;
  const visited: string[] = [];

  for (let guard = 0; guard < STEPS.length * 3 && run.phase === "running"; guard++) {
    const step = currentStep(TOUR, run)!;
    if (visited.at(-1) !== step.id) {
      visited.push(step.id);
      onStep?.(run, clock);
    }

    const gesture = script[step.id];
    expect(gesture, `no gesture scripted for step "${step.id}"`).toBeDefined();
    gesture();

    clock += 200;
    run = observeTour(TOUR, run, fake.obs(), clock);
    if (run.phase !== "running" || currentStep(TOUR, run)?.id !== step.id) continue;

    if (needsConfirm(TOUR, run, fake.obs())) {
      expect(canAdvance(TOUR, run, fake.obs()), `Next stuck on "${step.id}"`).toBe(true);
      run = confirmStep(TOUR, run, fake.obs());
    } else if (step.skippable) {
      run = skipStep(TOUR, run, fake.obs());
    }
    expect(currentStep(TOUR, run)?.id, `stalled on "${step.id}"`).not.toBe(step.id);
  }
  return { run, visited };
}

// ---- the walk -------------------------------------------------------------

describe("walking the whole tour", () => {
  it("reaches the end when the user performs the gesture each step asks for", () => {
    const fake = new FakeApp();
    const { run, visited } = walk(fake, gestures(fake));

    expect(run.phase).toBe("finished");
    expect(visited).toEqual(STEPS.map((s) => s.id));
  });

  it("produces the Run the ticket describes", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    for (const step of STEPS) script[step.id]();

    // The training repo, the tutorial pipeline, the Default profile, both skills.
    expect(fake.obs().value(REPO_INPUT)).toBe(TUTORIAL_REPO_PATH);
    expect(fake.obs().present(PIPELINE_CHOSEN)).toBe(true);
    expect(fake.obs().present(AGENT_DEFAULT_CHOSEN)).toBe(true);
    expect(fake.obs().present(skillChecked("pdo-orchestrate"))).toBe(true);
    expect(fake.obs().present(skillChecked("pdo-interactive"))).toBe(true);
    expect(fake.obs().value(PROMPT_INPUT)).toBe(TUTORIAL_PROMPT);
    expect(fake.app.runCount).toBe(3);
  });
});

// ---- the targets ----------------------------------------------------------

const stepById = (id: string) => STEPS.find((s) => s.id === id)!;

describe("targets that re-aim as the user works", () => {
  it("sends a reader on another left tab to the Runs tab first", () => {
    const fake = new FakeApp();
    fake.hide(NEW_RUN);
    expect(stepById("open-new-run").target(fake.obs())).toEqual([RUNS_TAB]);
    // The card says the tab it lights (CORE-232).
    expect(stepBody(stepById("open-new-run"), fake.obs())).toMatch(/^Open the Runs tab, then click New Run\./);
    fake.show(NEW_RUN);
    expect(stepById("open-new-run").target(fake.obs())).toEqual([NEW_RUN]);
    expect(stepBody(stepById("open-new-run"), fake.obs())).toMatch(/^Click New Run\./);
  });

  /**
   * FP of CORE-227: card 1/15 said « Click New Run » while the Runs tab was
   * what was lit — the full tour arrives from the Pipelines tab. The body names
   * the lit thing.
   */
  it.each([
    ["pick-pipeline", PIPELINE_TRIGGER, () => {}, PIPELINE_OPTION],
    ["pick-profile", AGENT_TRIGGER, () => {}, AGENT_DEFAULT_ROW],
  ])("points at the trigger of %s until its popup is open", (id, trigger, _open, option) => {
    const fake = new FakeApp();
    fake.openModal();
    expect(stepById(id).target(fake.obs())).toEqual([trigger]);
    if (id === "pick-pipeline") fake.openPipelineMenu();
    else fake.openAgentPopover();
    expect(stepById(id).target(fake.obs())).toEqual([option]);
  });

  it("lights the PDO folder and both of its skills as one rectangle", () => {
    const fake = new FakeApp();
    fake.openModal();
    expect(stepById("add-skills").target(fake.obs())).toEqual([SKILLS_TRIGGER]);
    fake.openSkillsPopover();
    expect(stepById("add-skills").target(fake.obs())).toEqual([
      SKILLS_FOLDER,
      skillOption("pdo-orchestrate"),
      skillOption("pdo-interactive"),
    ]);
  });

  /**
   * Collapsing the folder is not a mistake, and it is the one gesture that takes
   * the two rows off screen while leaving the step's subject in plain sight. An
   * `every` over the three selectors read that as "the target is gone" and
   * counted down to a failure card the user could not understand.
   */
  it("keeps pointing at the PDO folder when its rows are collapsed away", () => {
    const fake = new FakeApp();
    fake.openModal();
    fake.openSkillsPopover();
    fake.collapseSkillsFolder();

    const target = stepById("add-skills").target(fake.obs());
    expect(target).toEqual([SKILLS_FOLDER]);
    // …and it is a target the machine can still see, which is the whole point.
    expect(target.every((s) => fake.obs().present(s))).toBe(true);
  });

  it("falls back to the picker when a filter hides the PDO folder too", () => {
    const fake = new FakeApp();
    fake.openModal();
    fake.openSkillsPopover();
    fake.filterSkillsAway();
    expect(stepById("add-skills").target(fake.obs())).toEqual([SKILLS_POPOVER]);
  });

  it("does not stop the tour while the folder stays collapsed", () => {
    const fake = new FakeApp();
    fake.openModal();
    let run = startTour(TOUR, fake.obs());
    run = {
      ...run,
      phase: "running" as const,
      index: STEPS.findIndex((s) => s.id === "add-skills"),
    };
    fake.openSkillsPopover();
    fake.collapseSkillsFolder();

    // Well past the 5 s the engine gives a missing target.
    for (const clock of [100, 3_000, 9_000, 20_000]) {
      run = observeTour(TOUR, run, fake.obs(), clock);
    }
    expect(run.phase).toBe("running");
    expect(currentStep(TOUR, run)?.id).toBe("add-skills");
  });

  /**
   * The explorer is a soft zone, and a user who climbed out of `/tmp` has no
   * `pdo-tutorial` row to ring. The dialog itself is the fallback target, because
   * the alternative — an empty target list — starts a countdown to a failure card
   * on someone who is only looking around.
   */
  it("falls back to the explorer dialog when the training repo is out of view", () => {
    const fake = new FakeApp();
    fake.openModal();
    expect(stepById("pick-repo").target(fake.obs())).toEqual([BROWSE]);
    fake.openExplorer();
    expect(stepById("pick-repo").target(fake.obs())).toEqual([ENTRY]);
    fake.hide(ENTRY);
    expect(stepById("pick-repo").target(fake.obs())).toEqual([EXPLORER]);
  });

  it("asks the explorer to open on /tmp", () => {
    expect(stepById("browse-repo").explorerStart).toBe("/tmp");
    // A reopen after a wrong pick must land where the card's row is, not inside
    // the folder just picked.
    expect(stepById("pick-repo").explorerStart).toBe("/tmp");
    // Only the magnifier's step and the pick step carry the override.
    expect(STEPS.filter((s) => s.explorerStart).map((s) => s.id)).toEqual([
      "browse-repo",
      "pick-repo",
    ]);
  });
});

// ---- the wrong gesture ----------------------------------------------------

describe("a wrong choice does not advance the tour", () => {
  it("refuses another folder than the training repository", () => {
    const fake = new FakeApp();
    fake.openModal();
    const step = stepById("pick-repo");
    fake.pickRepo("/home/someone/real-project", true);
    expect(step.done!(fake.obs())).toBe(false);
    // …and a path that is right but not a repository is not enough either.
    fake.pickRepo(TUTORIAL_REPO_PATH, false);
    expect(step.done!(fake.obs())).toBe(false);
    fake.pickRepo(TUTORIAL_REPO_PATH, true);
    expect(step.done!(fake.obs())).toBe(true);
  });

  it("refuses another pipeline, and another profile", () => {
    const fake = new FakeApp();
    fake.openModal();
    fake.choosePipeline("some-other-pipeline");
    expect(stepById("pick-pipeline").done!(fake.obs())).toBe(false);
    fake.chooseProfile("inherit");
    expect(stepById("pick-profile").done!(fake.obs())).toBe(false);
  });

  it("waits for BOTH skills, and says which one is still missing", () => {
    const fake = new FakeApp();
    const step = stepById("add-skills");
    fake.openModal();
    fake.openSkillsPopover();

    expect(step.done!(fake.obs())).toBe(false);
    expect(step.checklist!(fake.obs())).toEqual([
      { label: "pdo-orchestrate", done: false },
      { label: "pdo-interactive", done: false },
    ]);

    fake.tickSkill("pdo-interactive");
    expect(step.done!(fake.obs())).toBe(false);
    expect(step.checklist!(fake.obs())).toEqual([
      { label: "pdo-orchestrate", done: false },
      { label: "pdo-interactive", done: true },
    ]);

    // Order is free — and the second tick is read while the first is still on
    // screen, because a pick no longer folds the picker away (#849).
    fake.tickSkill("pdo-orchestrate");
    expect(step.done!(fake.obs())).toBe(true);
  });

  /**
   * #849 — the list of active skills under the trigger is gone, so the boxes in
   * the picker are the only thing left to read. Folding the picker takes them off
   * screen: the step goes back to pointing at the trigger instead of claiming a
   * selection it can no longer see. Nothing was un-ticked, and reopening says so.
   */
  it("reads the boxes, so folding the picker sends the step back to the trigger", () => {
    const fake = new FakeApp();
    const step = stepById("add-skills");
    fake.openModal();
    fake.openSkillsPopover();
    fake.tickSkill("pdo-orchestrate");
    fake.tickSkill("pdo-interactive");
    expect(step.done!(fake.obs())).toBe(true);

    fake.closeSkillsPopover();
    expect(step.done!(fake.obs())).toBe(false);
    expect(step.target(fake.obs())).toEqual([SKILLS_TRIGGER]);

    fake.openSkillsPopover();
    fake.tickSkill("pdo-orchestrate");
    fake.tickSkill("pdo-interactive");
    expect(step.done!(fake.obs())).toBe(true);
  });

  /**
   * An instance that already delivers both PDO skills to every Run shows them
   * ticked AND disabled — there is no gesture left to make. The step reads the
   * boxes, inherited ones included, so opening the picker is enough: the reader
   * still gets the card and its explanation first, since the step before it hands
   * over with the picker shut.
   */
  it("counts a skill the Run inherits, since the user cannot tick it", () => {
    const fake = new FakeApp();
    fake.openModal();

    // Entered through the machine's own path (the step before it completing), so
    // `satisfiedOnEntry` is computed rather than assumed.
    let run = startTour(TOUR, fake.obs());
    run = {
      ...run,
      phase: "running" as const,
      index: STEPS.findIndex((s) => s.id === "pick-profile"),
    };
    fake.chooseProfile("default");
    run = observeTour(TOUR, run, fake.obs(), 100);

    expect(currentStep(TOUR, run)?.id).toBe("add-skills");
    // The picker is shut, so nothing is readable yet: the card is shown, not skipped.
    expect(run.satisfiedOnEntry).toBe(false);
    expect(canAdvance(TOUR, run, fake.obs())).toBe(false);

    // Opening it shows both already ticked by a coarser tier — no gesture left.
    fake.openSkillsPopover();
    fake.tickSkill("pdo-orchestrate");
    fake.tickSkill("pdo-interactive");
    expect(stepById("add-skills").done!(fake.obs())).toBe(true);
    expect(canAdvance(TOUR, run, fake.obs())).toBe(true);
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(false);
    expect(currentStep(TOUR, observeTour(TOUR, run, fake.obs(), 300))?.id).toBe("write-prompt");
  });
});

// ---- the last step --------------------------------------------------------

describe("the Launch step", () => {
  it("is not skippable — the whole tour exists for that click", () => {
    expect(stepById("launch").skippable).toBeFalsy();
  });

  /**
   * On an instance that already has Runs, "a Run exists" is true before the user
   * touches anything. The condition is the id THIS browser's Launch received,
   * against the one the tour started with.
   */
  it("advances on a Run this tour caused, not on any Run at all", () => {
    const fake = new FakeApp();
    const step = stepById("launch");
    expect(fake.app.runCount).toBe(2);
    expect(step.done!(fake.obs())).toBe(false);

    fake.launch();
    expect(step.done!(fake.obs())).toBe(true);
  });

  /** On a shared instance a neighbour's Launch adds a Run too: one more Run in
   *  the list is not yours. */
  it("does not advance on another browser's Launch", () => {
    const fake = new FakeApp();
    const step = stepById("launch");
    fake.foreignLaunch();
    expect(fake.app.runCount).toBe(3);
    expect(step.done!(fake.obs())).toBe(false);
  });

  /** A replay of the tour starts from a browser that already launched once: its
   *  baseline holds that id, and only a NEW Launch moves the step on. */
  it("advances on a new id, not on the one an earlier Launch left behind", () => {
    const fake = new FakeApp();
    fake.launch("first-try", "r-earlier");
    const replay = new FakeApp();
    replay.app = { ...fake.app };
    Object.assign(replay, { baseline: { ...fake.app } });
    const step = stepById("launch");
    expect(step.done!(replay.obs())).toBe(false);

    replay.launch();
    expect(step.done!(replay.obs())).toBe(true);
  });

  it("stops the tour on a refusal, quoting the daemon verbatim", () => {
    const fake = new FakeApp();
    const script = gestures(fake);
    for (const id of ["open-new-run", "name-run", "browse-repo", "pick-repo", "pick-pipeline", "pick-profile", "add-skills", "write-prompt"]) {
      script[id]();
    }

    let run = startTour(TOUR, fake.obs());
    run = { ...run, phase: "running" as const, index: STEPS.findIndex((s) => s.id === "launch") };

    fake.refuseLaunch('harness "claude" not found on PATH');
    run = observeTour(TOUR, run, fake.obs(), 1_000);

    expect(run.phase).toBe("failed");
    expect(run.failure).toMatchObject({
      kind: "refused",
      stepId: "launch",
      stepNumber: STEPS.findIndex((s) => s.id === "launch") + 1,
      reason: 'harness "claude" not found on PATH',
      title: "The Run could not be launched",
    });
    // Not finished, so nothing marks the tour done — and the failure card's hint
    // tells the user their form is still there.
    expect(run.failure?.hint).toContain("still open");
  });

  /**
   * The refusal is read BEFORE the condition. Otherwise a stale error line next to
   * a Run that did start would stop a tour that actually succeeded — and, the
   * other way round, a refusal could be walked past by any predicate that went
   * true in the same tick.
   */
  it("prefers the refusal to the condition when both hold", () => {
    const fake = new FakeApp();
    let run = startTour(TOUR, fake.obs());
    run = { ...run, phase: "running" as const, index: STEPS.findIndex((s) => s.id === "launch") };

    fake.launch();
    fake.refuseLaunch("sandbox unavailable");
    run = observeTour(TOUR, run, fake.obs(), 1_000);

    expect(run.phase).toBe("failed");
    expect(run.failure?.reason).toBe("sandbox unavailable");
  });
});

// ---- reading the Run (#825) -----------------------------------------------

/** Put the machine on a named step, with the app already where that step starts. */
function at(fake: FakeApp, id: string): TourRun {
  const run = startTour(TOUR, fake.obs());
  return { ...run, phase: "running", index: STEPS.findIndex((s) => s.id === id) };
}

describe("finding the Run, and opening its node", () => {
  it("points at the row of the Run this tour launched, and advances when its tab opens", () => {
    const fake = new FakeApp();
    const step = stepById("find-run");
    fake.launch();

    expect(step.target(fake.obs())).toEqual([runRow("r-new")]);
    expect(step.done!(fake.obs())).toBe(false);
    fake.openRun();
    expect(step.done!(fake.obs())).toBe(true);
  });

  /**
   * Launch opens the Run's tab itself, a tick after this step is entered — so
   * `satisfiedOnEntry` is false and a step that advanced on its own was never
   * shown to anybody (the FP of #825 watched the tour jump from 9 to 11). It
   * asks for an explicit `Next` instead, and says what already happened rather
   * than instructing a click nobody needs to make.
   */
  it("shows its card even when Launch already opened the Run", () => {
    const fake = new FakeApp();
    let run = at(fake, "launch");
    fake.launch();
    run = observeTour(TOUR, run, fake.obs(), 100);
    expect(currentStep(TOUR, run)?.id).toBe("find-run");

    // The app catches up a tick later: the tab opens by itself.
    fake.openRun();
    run = observeTour(TOUR, run, fake.obs(), 200);

    expect(currentStep(TOUR, run)?.id).toBe("find-run");
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(true);
    expect(canAdvance(TOUR, run, fake.obs())).toBe(true);
    expect(stepBody(stepById("find-run"), fake.obs())).toContain("already opened its tab");
    // …and only the reader's click moves it on.
    expect(currentStep(TOUR, confirmStep(TOUR, run, fake.obs()))?.id).toBe("open-node");
  });

  it("asks for the click when the reader is somewhere else", () => {
    const fake = new FakeApp();
    fake.launch();
    const run = at(fake, "find-run");
    expect(stepBody(stepById("find-run"), fake.obs())).toContain(`Click \`${MY_RUN_NAME}\` in the list on the left.`);
    expect(canAdvance(TOUR, run, fake.obs())).toBe(false);
    // …and no dead `Next` in the way of the instruction: the footer keeps the
    // waiting line the design drew, until there is something to confirm.
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(false);
    expect(stepById("find-run").advanceHint).toContain("advances");
  });

  /**
   * « Open the session » is two gestures a newcomer does not know: the Run is a
   * row, the node is where the agent lives. Neither is the run list's own
   * `open-session-button`, which opens a bash shell on a FINISHED run — the wrong
   * thing, and absent while the node runs.
   */
  it("aims at the node card on the canvas, never at the run list's shell button", () => {
    const fake = new FakeApp();
    const step = stepById("open-node");
    fake.launch();
    // Before the detail lands there is no node to aim at, and no claim to make.
    expect(step.target(fake.obs())).toEqual([]);
    fake.openRun();
    expect(step.target(fake.obs())).toEqual([NODE_CARD]);
    expect(step.target(fake.obs())).not.toContain(t("open-session-button"));
  });

  /** The Run pane can be up for another node entirely: both halves are required. */
  it("waits for the inspector to show THIS node", () => {
    const fake = new FakeApp();
    const step = stepById("open-node");
    fake.launch();
    fake.openRun();
    expect(step.done!(fake.obs())).toBe(false);

    fake.selectNode();
    expect(step.done!(fake.obs())).toBe(true);

    fake.app = { ...fake.app, selection: { kind: "node", id: "someone-else", edgeIndex: null } };
    expect(step.done!(fake.obs())).toBe(false);
  });

  /**
   * Opening the Run selects the node it is running, so this step is usually
   * entered already satisfied — and a card that instructs a click which changes
   * nothing reads as an overlay that swallowed it. Same shape, same answer as
   * `find-run`: say what already happened (FP finding, #825).
   */
  it("says the inspector is already on the node instead of asking for a dead click", () => {
    const fake = new FakeApp();
    let run = at(fake, "find-run");
    fake.launch();
    fake.openRun();
    fake.selectNode();
    run = observeTour(TOUR, run, fake.obs(), 100);
    run = confirmStep(TOUR, run, fake.obs());

    expect(currentStep(TOUR, run)?.id).toBe("open-node");
    // Entered satisfied: it stops for a `Next` rather than flashing past…
    expect(run.satisfiedOnEntry).toBe(true);
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(true);
    // …and the card describes the state instead of ordering a click.
    const body = stepBody(stepById("open-node"), fake.obs());
    expect(body).toContain("already showing");
    expect(body).not.toContain("Click the");
  });

  it("asks for the click while the inspector is not on the node", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    const run = at(fake, "open-node");
    expect(stepBody(stepById("open-node"), fake.obs())).toContain("Click the");
    expect(canAdvance(TOUR, run, fake.obs())).toBe(false);
    // No `confirm` of its own: the click the card asks for is what advances it.
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(false);
  });

  /**
   * A neighbour launched a second after you, so THEIR Run heads the list. The
   * frame goes to yours wherever it sits, and the card never claims a « top
   * row » it cannot see.
   */
  it("follows the Run this browser launched, even with a newer foreign Run on top", () => {
    const fake = new FakeApp();
    const step = stepById("find-run");
    fake.launch();
    fake.foreignLaunch();
    expect(fake.app.runs[0].id).toBe("r-foreign");

    expect(fake.app.myRun?.id).toBe("r-new");
    expect(step.target(fake.obs())).toEqual([runRow("r-new")]);
    const asked = stepBody(step, fake.obs());
    expect(asked).toBe(
      `Click \`${MY_RUN_NAME}\` in the list on the left. Every Run is a row here; the icon is its status.`,
    );
    expect(asked).not.toMatch(/top/i);

    fake.openRun();
    expect(step.done!(fake.obs())).toBe(true);
    expect(stepBody(step, fake.obs())).toBe(
      `Your Run, \`${MY_RUN_NAME}\`, is lit in the list on the left, and Launch already opened its tab. Every Run is a row here; the icon is its status.`,
    );
  });

  /** A foreign Run being open on the canvas is not yours being open. */
  it("does not count a foreign Run's tab as yours", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.foreignLaunch();
    fake.app = { ...fake.app, activeRunId: "r-foreign" };
    expect(stepById("find-run").done!(fake.obs())).toBe(false);
  });

  it("names the Run by what the reader typed, suffixed or not", () => {
    const fake = new FakeApp();
    fake.launch("release-check");
    expect(stepBody(stepById("find-run"), fake.obs())).toContain("Click `release-check` in the list");
  });

  it("says « your Run » while this browser has launched nothing", () => {
    const fake = new FakeApp();
    expect(stepBody(stepById("find-run"), fake.obs())).toContain("Click your Run in the list on the left.");
    expect(stepById("find-run").target(fake.obs())).toEqual([]);
  });

  it("names the node the Run actually has, rather than assuming one", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.app = {
      ...fake.app,
      myRun: {
        ...fake.app.myRun!,
        nodes: [{ id: "n1", name: "reviewer", type: "agent", status: "running", released: false }],
      },
    };
    expect(stepBody(stepById("open-node"), fake.obs())).toContain("reviewer");
  });
});

describe("the completion guard", () => {
  it("advances on the release flag, not on the click", () => {
    const fake = new FakeApp();
    const step = stepById("release-completion");
    fake.launch();
    fake.openRun();
    fake.selectNode();

    expect(step.target(fake.obs())).toEqual([RELEASE]);
    expect(step.done!(fake.obs())).toBe(false);
    fake.openApproveMenu();
    expect(step.done!(fake.obs())).toBe(false);
    fake.releaseCompletion();
    expect(step.done!(fake.obs())).toBe(true);
  });

  it("points at Approve ▾'s chevron, then at « Auto-approve when ready » once its menu is open", () => {
    const fake = new FakeApp();
    const step = stepById("release-completion");
    fake.launch();
    fake.openRun();
    fake.selectNode();
    const soft = step.soft as (o: ReturnType<typeof fake.obs>) => boolean;
    expect(step.target(fake.obs())).toEqual([RELEASE]);
    expect(soft(fake.obs())).toBe(false);
    fake.openApproveMenu();
    expect(step.target(fake.obs())).toEqual([AUTO_APPROVE_ENTRY]);
    // A zone, so the open menu stays clickable.
    expect(soft(fake.obs())).toBe(true);
  });

  it("speaks of Approve ▾ and « Auto-approve when ready », never of Mark ready / Mark complete", () => {
    const step = stepById("release-completion");
    const obs = new FakeApp().obs();
    const text = [stepBody(step, obs), stepNote(step, obs), step.waitingFor, step.failureHint].join(" ");
    expect(text).toContain("Approve ▾");
    expect(text).toContain("Auto-approve when ready");
    expect(text).not.toMatch(/Mark (ready|complete)/);
  });

  /**
   * Approve is the other gesture, and it ends the node without ever
   * setting the flag. Reading only the flag would strand the tour on a card about
   * a gesture whose button is no longer on screen.
   */
  it("treats a node that stopped as past this step, whatever opened its guard", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.finishNode("completed");
    expect(stepById("release-completion").done!(fake.obs())).toBe(true);
  });

  it("names the look-alike gesture it is NOT about", () => {
    expect(stepNote(stepById("release-completion"), new FakeApp().obs())).toContain(
      "Approve itself completes the node now",
    );
  });
});

/**
 * FP of CORE-227: the node's session died during the tour, and « Reopen » —
 * the one gesture that brings it back — sat under the dim while the step lit
 * the node's terminal. On the steps about that node, its interrupted banner is
 * lit beside the target and Reopen stays live.
 */
describe("a node whose session died during the tour", () => {
  it.each(["talk-to-agent", "release-completion"])("leaves Reopen reachable on %s", (id) => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    const step = stepById(id);
    expect(stepReadOnly(step, fake.obs())).toEqual([]);
    fake.show(INTERRUPTED_BANNER, REOPEN);
    expect(stepReadOnly(step, fake.obs())).toEqual([INTERRUPTED_BANNER]);
    expect(step.explore).toContain(REOPEN);
  });
});

describe("waiting for the node to finish", () => {
  const waitStep = () => stepById("wait-for-node");

  /** The ticket's « sans limite de temps »: an agent takes as long as it takes. */
  it("never gives up, however long the node runs", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.releaseCompletion();
    let run = at(fake, "wait-for-node");
    // The inspector is on screen throughout, and a whole hour passes.
    for (const clock of [100, 5_000, 60_000, 3_600_000]) {
      run = observeTour(TOUR, run, fake.obs(), clock);
    }
    expect(run.phase).toBe("running");
    expect(currentStep(TOUR, run)?.id).toBe("wait-for-node");
    expect(waitStep().targetTimeoutMs).toBeNull();
  });

  /**
   * The card used to open on « Nothing to do », and that is a lie in an ordinary
   * race: an agent that called `pdo complete` before the release was refused, and
   * parks on a question — the node then ends only once somebody answers it. The
   * terminal is inside the soft zone, so the reader can (FP finding, #825).
   */
  it("tells the reader to answer the agent instead of promising there is nothing to do", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.releaseCompletion();

    expect(stepBody(waitStep(), fake.obs())).not.toContain("Nothing to do");
    // The release tells the agent nothing: the reader is the one who says it may finish (CORE-232).
    expect(stepNote(waitStep(), fake.obs())).toContain("tell it in the terminal above that it can finish now");
  });

  it("lights the whole inspector as a zone to roam in", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    expect(waitStep().target(fake.obs())).toEqual([INSPECTOR_RUN]);
    expect(waitStep().soft).toBe(true);
    expect(waitStep().waitingNote).toContain("no time limit");
  });

  /**
   * FP of CORE-227: with the terminal enlarged over the whole app, the zone
   * stayed the inspector's box — a dashed outline and a dim drawn across the
   * enlarged terminal. The zone follows the terminal the reader enlarged.
   */
  it("follows the terminal the reader enlarged, instead of drawing across it", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.show(ENLARGED_TERMINAL);
    expect(waitStep().target(fake.obs())).toEqual([ENLARGED_TERMINAL]);
    fake.hide(ENLARGED_TERMINAL);
    expect(waitStep().target(fake.obs())).toEqual([INSPECTOR_RUN]);
  });

  it("slides on by itself when the node completes", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.releaseCompletion();
    let run = at(fake, "wait-for-node");
    fake.finishNode("completed");
    run = observeTour(TOUR, run, fake.obs(), 1_000);
    expect(currentStep(TOUR, run)?.id).toBe("open-output");
  });

  /**
   * A failure is still an ending, so the step is done — but it stops for a click,
   * because the sentence explaining what happened is the only thing it has left
   * to give.
   */
  it("stops for a Next when the node ended without completing", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.releaseCompletion();
    let run = at(fake, "wait-for-node");
    fake.finishNode("failed");
    run = observeTour(TOUR, run, fake.obs(), 1_000);

    expect(currentStep(TOUR, run)?.id).toBe("wait-for-node");
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(true);
    expect(canAdvance(TOUR, run, fake.obs())).toBe(true);
    // The instruction gives way to the explanation.
    expect(stepBody(waitStep(), fake.obs())).toBe("");
    expect(stepNote(waitStep(), fake.obs())).toContain("ended without completing");
    expect(waitStep().checklist!(fake.obs())[1]).toMatchObject({ done: true, badge: "failed" });
  });

  /**
   * The engine has no « back ». A reader who skipped the release would otherwise
   * sit in front of a spinner that can never end — so the checklist says, in
   * place, what the node is waiting for. The button is inside the soft zone.
   */
  it("says in the checklist why nothing is happening after a skipped release", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();

    const [released, finished] = waitStep().checklist!(fake.obs());
    expect(released).toMatchObject({ done: false });
    expect(released.note).toContain("Auto-approve when ready");
    expect(released.note).not.toMatch(/Mark (ready|complete)/);
    expect(finished).toMatchObject({ done: false, badge: undefined });

    fake.releaseCompletion();
    expect(waitStep().checklist!(fake.obs())[0]).toMatchObject({ done: true, note: undefined });
  });

  /** Skipping a wait means "I have seen enough" (design Q3): the steps after it
   *  are about a file the node has not written. */
  it("ends the tour on Skip, rather than pointing at an output nobody wrote", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    const run = skipStep(TOUR, at(fake, "wait-for-node"), fake.obs());
    expect(run.phase).toBe("finished");
  });
});

describe("opening the output", () => {
  it("points at the out row under Outputs, and is satisfied when the file opens", () => {
    const fake = new FakeApp();
    const step = stepById("open-output");
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.finishNode("completed");

    expect(step.target(fake.obs())).toEqual([OUT_ROW]);
    expect(step.done!(fake.obs())).toBe(false);
    fake.openOutput();
    expect(step.done!(fake.obs())).toBe(true);
  });

  /**
   * The step ends the tour, and the recap card is centred — so a step that
   * advanced the instant the artifact appeared put the card straight on top of
   * the summary it had just told the reader to open (FP finding, #825). It
   * re-aims onto the artifact instead: lit as a zone to read, popover beside it,
   * and the reader presses `Next` when they are done.
   */
  it("re-aims onto the artifact and lets the reader read it before the recap", () => {
    const fake = new FakeApp();
    const step = stepById("open-output");
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.finishNode("completed");

    expect(stepSoft(step, fake.obs())).toBe(false);
    let run = at(fake, "open-output");
    // Before the click the footer is the waiting line, not a dead button.
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(false);
    fake.openOutput();
    run = observeTour(TOUR, run, fake.obs(), 1_000);

    expect(currentStep(TOUR, run)?.id).toBe("open-output");
    expect(step.target(fake.obs())).toEqual([OUT_MODAL]);
    expect(stepSoft(step, fake.obs())).toBe(true);
    expect(stepBody(step, fake.obs())).toContain("Read it");
    expect(needsConfirm(TOUR, run, fake.obs())).toBe(true);
    expect(canAdvance(TOUR, run, fake.obs())).toBe(true);
    expect(confirmStep(TOUR, run, fake.obs()).phase).toBe("finished");
  });

  /**
   * FP of CORE-227 (F3-13): a reader who enlarged the terminal at the wait step
   * finds the out row buried under it — the hole lit the terminal's screen, and
   * its collapse button sat under the dim. The step aims at that button first,
   * and says so; once the terminal is back in the inspector it aims at the row.
   */
  it("has the reader collapse an enlarged terminal before pointing at the row", () => {
    const fake = new FakeApp();
    const step = stepById("open-output");
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.finishNode("completed");
    fake.show(ENLARGED_TERMINAL, COLLAPSE_TERMINAL);

    expect(step.target(fake.obs())).toEqual([COLLAPSE_TERMINAL]);
    expect(stepSoft(step, fake.obs())).toBe(false);
    expect(stepBody(step, fake.obs())).toContain("Collapse terminal");
    let run = at(fake, "open-output");
    for (const clock of [0, 20_000]) run = observeTour(TOUR, run, fake.obs(), clock);
    expect(run.phase).not.toBe("failed");
    expect(currentStep(TOUR, run)?.id).toBe("open-output");

    fake.hide(ENLARGED_TERMINAL, COLLAPSE_TERMINAL);
    expect(step.target(fake.obs())).toEqual([OUT_ROW]);
    expect(stepBody(step, fake.obs())).not.toContain("Collapse terminal");
  });

  /** A node that failed writes nothing: the tour stops on the usual card, with a
   *  hint that says why the row is not there. */
  it("stops cleanly when a failed node left no output", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.selectNode();
    fake.finishNode("failed");

    let run = at(fake, "open-output");
    for (const clock of [0, 20_000]) run = observeTour(TOUR, run, fake.obs(), clock);

    expect(run.phase).toBe("failed");
    expect(run.failure).toMatchObject({ kind: "missing", stepId: "open-output" });
    expect(run.failure?.hint).toContain("writes no output");
  });
});

// ---- the end card ---------------------------------------------------------

describe("the recap", () => {
  it("names the Run the user actually created", () => {
    const fake = new FakeApp();
    fake.launch("release-check");

    const [first] = recapOf(TOUR, fake.app);
    expect(first.label).toBe("release-check");
    expect(first.text).toContain(TUTORIAL_REPO_PATH);
  });

  /** The recap reads YOUR Run, never the head of the list. */
  it("never names the Run somebody else launched after you", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.foreignLaunch("their-run");
    const [first] = recapOf(TOUR, fake.app);
    expect(first.label).toBe(MY_RUN_NAME);
  });

  it("falls back to a neutral label when this browser has launched nothing", () => {
    const [first] = recapOf(TOUR, EMPTY_APP);
    expect(first.label).toBe("your Run");
  });

  /**
   * The card is the honest record of what the tour saw (#825). A reader who
   * skipped the wait must not be congratulated for a node that is still running,
   * and one whose node failed must not be told it finished.
   */
  it("says where the node actually got to", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    expect(recapOf(TOUR, fake.app)[1].text).toContain("still running");
    expect(recapOf(TOUR, fake.app)[1].text).toContain("guarded until a human releases it");

    fake.releaseCompletion();
    expect(recapOf(TOUR, fake.app)[1].text).toContain("released by you");

    fake.finishNode("failed");
    expect(recapOf(TOUR, fake.app)[1].text).toContain("ended `failed`");
    expect(recapOf(TOUR, fake.app)[1].text).not.toContain("finished");

    fake.finishNode("completed");
    expect(recapOf(TOUR, fake.app)[1].text).toContain("finished `completed`");
  });

  /**
   * The wait card stopped promising there was nothing to do, because the agent
   * can stop and ask a question mid-run. The recap is one card later and was
   * still saying the node « finished on its own » — false for exactly the reader
   * who had to answer it (FP finding, #825). It names the status instead, which
   * is true of both endings.
   */
  it("never claims the node finished by itself", () => {
    const fake = new FakeApp();
    fake.launch();
    fake.openRun();
    fake.releaseCompletion();
    fake.finishNode("completed");

    for (const bullet of recapOf(TOUR, fake.app)) {
      expect(bullet.text).not.toContain("on its own");
    }
  });

  /** The tour no longer ends at Launch, so « Open the Run » would send the reader
   *  where they already are (#825). */
  it("ends on « done », with no button that goes nowhere", () => {
    expect(TOUR.outro?.title).toBeUndefined();
    expect(TOUR.outro?.primaryLabel).toBeUndefined();
    expect(TOUR.outro?.closing).toContain("every interactive node");
  });
});

// ---- the shape of the definition -----------------------------------------

describe("the definition holds the copy rules", () => {
  it("is the nine form steps plus the six reading ones", () => {
    expect(STEPS).toHaveLength(15);
    expect(STEPS.slice(9).map((s) => s.id)).toEqual([
      "find-run",
      "open-node",
      "talk-to-agent",
      "release-completion",
      "wait-for-node",
      "open-output",
    ]);
    expect(TOUR.minutes).toBeGreaterThanOrEqual(4);
  });

  it("gives every step an imperative title and at most two sentences", () => {
    const fake = new FakeApp();
    for (const step of STEPS) {
      expect(step.title, step.id).not.toMatch(/\.$/);
      const body = stepBody(step, fake.obs());
      const sentences = body.split(/(?<=[.!?])\s+/).filter(Boolean);
      expect(sentences.length, `"${step.id}" body: ${body}`).toBeLessThanOrEqual(2);
    }
  });

  /**
   * Every free input carries the exact block to paste — the prompt, the Run's
   * name, and the line to type into the agent's own session (#825) — and hands
   * the moment to the user instead of advancing the instant they stop typing.
   * For the terminal there is nothing to observe at all, which is the strongest
   * form of the same rule: `Next` is the only way on.
   */
  it("carries a block to paste for every free input, and waits for Next", () => {
    const free = ["name-run", "write-prompt", "talk-to-agent"];
    for (const step of STEPS) {
      expect(Boolean(step.copyBlock), step.id).toBe(free.includes(step.id));
      if (free.includes(step.id)) expect(step.confirm === true || !step.done, step.id).toBe(true);
    }
    expect(stepById("talk-to-agent").copyBlock).toBe(TUTORIAL_TERMINAL_LINE);
  });

  /** CORE-363: the panel opens on its Conversation, the terminal one tab away:
   *  the step lights the Terminal tab first, then the terminal. */
  it("sends the reader to the Terminal tab when the panel shows its Conversation", () => {
    const fake = new FakeApp();
    const step = stepById("talk-to-agent");
    const tab = t("session-tab-terminal");
    fake.show(INSPECTOR_RUN, tab);
    expect(step.target(fake.obs())).toEqual([tab]);
    expect(stepBody(step, fake.obs())).toContain("Click the Terminal tab");
    fake.show(TERMINAL);
    expect(step.target(fake.obs())).toEqual([TERMINAL]);
    expect(stepBody(step, fake.obs())).toContain("Click in the terminal");
  });

  /** The card is placed beside its hole: the word « Auto » the copy points at
   *  must be inside the hole, not under the card (FP of CORE-227). */
  it("lights the Name field and the whole Auto control, word included", () => {
    expect(stepById("name-run").target(new FakeApp().obs())).toEqual([NAME_INPUT, AUTO_NAME]);
  });

  /** The name to paste carries this browser's Identité de tour, and the card
   *  says why in the one place the suffix is pasted. */
  it("suggests a Run name suffixed with this browser's identity", () => {
    const step = stepById("name-run");
    expect(copyBlockOf(step)).toBe(MY_RUN_NAME);
    expect(firstRunName()).toBe(MY_RUN_NAME);
    expect(stepBody(step, new FakeApp().obs())).toBe(
      "Untick Auto, next to the Name field, then paste the name. A name you chose is easier to find in the list; the four characters at the end are this browser's, so yours stays apart from other people's on a shared instance.",
    );
  });

  /**
   * The ticket says "Start"; the button says **Run** (design Q1). The copy
   * names what is on screen — a tour that told someone to press a button that is
   * not there is worse than no tour. Same correction for "the session": the UI
   * calls it the terminal, inside the Run inspector (#825).
   */
  it("says Run, because that is what the button says", () => {
    const fake = new FakeApp();
    const step = stepById("launch");
    expect(step.title).toContain("Launch");
    expect(stepBody(step, fake.obs())).toContain("Click Run.");
    const says = (s: TourStep, re: RegExp) =>
      re.test(stepBody(s, fake.obs())) || re.test(s.title);
    expect(STEPS.some((s) => says(s, /\bStart\b/))).toBe(false);
    expect(stepBody(stepById("talk-to-agent"), fake.obs())).toContain("terminal");
  });

  /** Every reading step is optional: a reader who already knows this half should
   *  not have to sit through it to earn the checkmark. */
  it("makes every reading step skippable, and only the wait unbounded", () => {
    for (const step of STEPS.slice(9)) expect(step.skippable, step.id).toBe(true);
    const unbounded = STEPS.filter((s) => s.targetTimeoutMs === null);
    expect(unbounded.map((s) => s.id)).toEqual(["wait-for-node"]);
  });

  it("gives every step a waitingFor, so a stop can name what it wanted", () => {
    for (const step of STEPS) expect(step.waitingFor.length, step.id).toBeGreaterThan(0);
  });

  it("declares its preparations, each with a failure headline", () => {
    const prepare = TOUR.intro!.prepare;
    expect(prepare.map((p) => p.id)).toEqual(["repo", "pipeline", "project"]);
    for (const item of prepare) {
      expect(item.failureTitle.length).toBeGreaterThan(0);
      expect(item.pending.length).toBeGreaterThan(0);
      expect(item.ready.length).toBeGreaterThan(0);
      expect(typeof item.run).toBe("function");
    }
  });
});

// ---- the preparations -----------------------------------------------------

vi.mock("../../settings/api/settings", async () => {
  const actual = await vi.importActual<typeof import("../../settings/api/settings")>("../../settings/api/settings");
  return {
    ...actual,
    fetchPipelines: vi.fn(async () => [] as unknown[]),
    createPipeline: vi.fn(async () => ({ id: TUTORIAL_RUN_PIPELINE_ID, scope: "instance", path: "p" })),
    savePipeline: vi.fn(async () => ({ ok: true })),
    setPipelineValidation: vi.fn(async () => ({ ok: true, id: "x", validation: { kind: "all" } })),
  };
});
// The agentic profiles' API answers with the mock of `../../settings/api/settings` too.
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
// The pipeline context's API answers with the mock of `../../settings/api/settings` above.
vi.mock("../../pipeline/api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));

vi.mock("../../workspace/api/repos", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/repos")>()),
  createRepo: vi.fn(async () => ({ path: "/tmp/pdo-tutorial", created: true })),
}));

vi.mock("../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/projects")>()),
  fetchProjects: vi.fn(async () => [] as unknown[]),
  createProject: vi.fn(async (name: string, members: string[] = []) => ({
    id: "prj-tuto",
    name,
    members,
  })),
  addProjectMember: vi.fn(async (id: string, path: string) => ({
    id,
    name: "Tutorial",
    members: [path],
  })),
}));

describe("what the intro card prepares", () => {
  it("creates the training repository under /tmp with a README and notes.txt", async () => {
    const repos = await import("../../workspace/api/repos");
    await TOUR.intro!.prepare[0].run();

    expect(repos.createRepo).toHaveBeenCalledWith("/tmp", "pdo-tutorial", [
      expect.objectContaining({ path: "README.md" }),
      expect.objectContaining({ path: "notes.txt" }),
    ]);
  });

  it("writes the tutorial pipeline when the Library does not have it", async () => {
    const api = await import("../../pipeline/api/pipelines");
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([]);

    await TOUR.intro!.prepare[1].run();

    expect(api.createPipeline).toHaveBeenCalledWith(TUTORIAL_RUN_PIPELINE_ID);
    const [, yaml, prompts] = vi.mocked(api.savePipeline).mock.calls.at(-1)!;
    // One interactive node, no harness pinned, one markdown output that says what
    // it must hold — and a prompt for the node.
    expect(yaml).toContain("interactive: true");
    expect(yaml).toContain("port_type: markdown");
    expect(yaml).toContain("Summary of what you changed");
    expect(yaml).not.toContain("pin_harness");
    expect(Object.keys(prompts)).toEqual(["assistant"]);
  });

  /**
   * The very first canvas a newcomer sees had two cards on top of each other
   * (#825, FP iteration 2): only `assistant` carried a `view`, so the canvas laid
   * Start and End out itself, in a column that ran straight under it.
   */
  it("gives every node of the tutorial pipeline a place of its own", async () => {
    const api = await import("../../pipeline/api/pipelines");
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([]);
    await TOUR.intro!.prepare[1].run();
    const [, yaml] = vi.mocked(api.savePipeline).mock.calls.at(-1)!;

    const views = [...yaml.matchAll(/view:\s*\{\s*x:\s*(-?\d+),\s*y:\s*(-?\d+)\s*\}/g)].map((m) => ({
      x: Number(m[1]),
      y: Number(m[2]),
    }));
    expect(views, "one per node: start, assistant, end").toHaveLength(3);
    for (let i = 0; i < views.length; i++) {
      for (let j = i + 1; j < views.length; j++) {
        const apart =
          Math.abs(views[i].x - views[j].x) >= CARD_WIDTH ||
          Math.abs(views[i].y - views[j].y) >= CARD_HEIGHT;
        expect(apart, `node ${i} sits on node ${j}`).toBe(true);
      }
    }
  });

  /**
   * Idempotence is the whole contract of a preparation: replaying the tour must be
   * free, and a user who edited the tutorial pipeline keeps their edit.
   */
  it("leaves an existing tutorial pipeline exactly as the user left it", async () => {
    const api = await import("../../pipeline/api/pipelines");
    vi.mocked(api.createPipeline).mockClear();
    vi.mocked(api.savePipeline).mockClear();
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([
      { id: TUTORIAL_RUN_PIPELINE_ID } as never,
    ]);

    await TOUR.intro!.prepare[1].run();

    expect(api.createPipeline).not.toHaveBeenCalled();
    expect(api.savePipeline).not.toHaveBeenCalled();
  });

  it("lets a refusal through, so the card can quote it", async () => {
    const repos = await import("../../workspace/api/repos");
    vi.mocked(repos.createRepo).mockRejectedValueOnce(
      new Error("/tmp/pdo-tutorial exists and is not a git repository"),
    );

    await expect(TOUR.intro!.prepare[0].run()).rejects.toThrow(
      "exists and is not a git repository",
    );
  });
});

/**
 * CONTEXT.md « Pipeline validé » — the First run tour keeps its pipeline out of
 * everybody else's launch form: a Projet « Tutorial » holds the training
 * repository, and `tutorial-interactive` is validated for it alone.
 */
describe("the Tutorial project the intro card prepares", () => {
  const project = () => TOUR.intro!.prepare.find((p) => p.id === "project")!;

  it("creates the Projet with the training repository, and validates the pipeline for it only", async () => {
    const api = await import("../../pipeline/api/pipelines");
    const projects = await import("../../workspace/api/projects");
    vi.mocked(projects.fetchProjects).mockResolvedValueOnce([]);
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([{ id: TUTORIAL_RUN_PIPELINE_ID } as never]);
    vi.mocked(projects.createProject).mockClear();
    vi.mocked(projects.addProjectMember).mockClear();

    await project().run();

    expect(projects.createProject).toHaveBeenCalledWith(TUTORIAL_PROJECT_NAME, [TUTORIAL_REPO_PATH]);
    expect(projects.addProjectMember).not.toHaveBeenCalled();
    expect(api.setPipelineValidation).toHaveBeenLastCalledWith(TUTORIAL_RUN_PIPELINE_ID, {
      kind: "projects",
      project_ids: ["prj-tuto"],
    });
    // ADR-0087: New Run opens on the Tutorial Projet.
    expect(window.localStorage.getItem("pdo.newRun.lastProject")).toBe("prj-tuto");
  });

  it("prefers the Projet named Tutorial when the training repository is in several", async () => {
    const api = await import("../../pipeline/api/pipelines");
    const projects = await import("../../workspace/api/projects");
    vi.mocked(projects.fetchProjects).mockResolvedValueOnce([
      { id: "prj-mine", name: "Sandbox", members: [TUTORIAL_REPO_PATH] },
      { id: "prj-tuto-old", name: TUTORIAL_PROJECT_NAME, members: [TUTORIAL_REPO_PATH] },
    ]);
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([{ id: TUTORIAL_RUN_PIPELINE_ID } as never]);
    vi.mocked(projects.addProjectMember).mockClear();

    await project().run();

    expect(projects.addProjectMember).not.toHaveBeenCalled();
    expect(api.setPipelineValidation).toHaveBeenLastCalledWith(TUTORIAL_RUN_PIPELINE_ID, {
      kind: "projects",
      project_ids: ["prj-tuto-old"],
    });
    expect(window.localStorage.getItem("pdo.newRun.lastProject")).toBe("prj-tuto-old");
  });

  it("reuses the Projet that already holds the training repository, without a second one", async () => {
    const api = await import("../../pipeline/api/pipelines");
    const projects = await import("../../workspace/api/projects");
    vi.mocked(projects.fetchProjects).mockResolvedValueOnce([
      { id: "prj-mine", name: "Sandbox", members: [TUTORIAL_REPO_PATH] },
    ]);
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([{ id: TUTORIAL_RUN_PIPELINE_ID } as never]);
    vi.mocked(projects.createProject).mockClear();
    vi.mocked(projects.addProjectMember).mockClear();

    await project().run();

    expect(projects.createProject).not.toHaveBeenCalled();
    expect(projects.addProjectMember).not.toHaveBeenCalled();
    expect(api.setPipelineValidation).toHaveBeenLastCalledWith(TUTORIAL_RUN_PIPELINE_ID, {
      kind: "projects",
      project_ids: ["prj-mine"],
    });
  });

  it("reuses a Projet named Tutorial and attaches the repository to it", async () => {
    const api = await import("../../pipeline/api/pipelines");
    const projects = await import("../../workspace/api/projects");
    vi.mocked(projects.fetchProjects).mockResolvedValueOnce([
      { id: "prj-tuto-old", name: TUTORIAL_PROJECT_NAME, members: [] },
    ]);
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([{ id: TUTORIAL_RUN_PIPELINE_ID } as never]);
    vi.mocked(projects.createProject).mockClear();

    await project().run();

    expect(projects.createProject).not.toHaveBeenCalled();
    expect(projects.addProjectMember).toHaveBeenLastCalledWith("prj-tuto-old", TUTORIAL_REPO_PATH);
    expect(api.setPipelineValidation).toHaveBeenLastCalledWith(TUTORIAL_RUN_PIPELINE_ID, {
      kind: "projects",
      project_ids: ["prj-tuto-old"],
    });
  });

  it("writes the pipeline first when it is not there yet", async () => {
    const api = await import("../../pipeline/api/pipelines");
    const projects = await import("../../workspace/api/projects");
    vi.mocked(projects.fetchProjects).mockResolvedValueOnce([]);
    vi.mocked(api.fetchPipelines).mockResolvedValueOnce([]);
    vi.mocked(api.createPipeline).mockClear();
    vi.mocked(api.setPipelineValidation).mockClear();

    await project().run();

    expect(api.createPipeline).toHaveBeenCalledWith(TUTORIAL_RUN_PIPELINE_ID);
    const created = vi.mocked(api.createPipeline).mock.invocationCallOrder[0];
    const validated = vi.mocked(api.setPipelineValidation).mock.invocationCallOrder[0];
    expect(validated).toBeGreaterThan(created);
  });

  it("names the pipeline's section in the Pick step", () => {
    const step = STEPS.find((s) => s.id === "pick-pipeline")!;
    expect(typeof step.body === "string" ? step.body : "").toContain("Project pipelines");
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
    const { run } = walk(fake, gestures(fake), (r, now) => {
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
        "open-new-run",
      ]
    `);
  });

  /** Each one read and judged: its card still makes sense without its screen. */
  it("replays off screen only the steps that say what was done", () => {
    const { outcomes } = replays();
    expect(outcomes.filter((o) => o.offScreen).map((o) => o.from)).toMatchInlineSnapshot(`
      [
        "find-run",
      ]
    `);
  });

  /** Play the walk's gestures for every step before `stepId`, and enter it. */
  function at(fake: FakeApp, stepId: string): TourRun {
    const script = gestures(fake);
    const index = STEPS.findIndex((s) => s.id === stepId);
    for (const s of STEPS.slice(0, index)) script[s.id]();
    return { ...startTour(TOUR, fake.obs()), phase: "running", index };
  }

  /**
   * Back on Launch once the Run is launched. The form is gone, so the step is
   * held, saying what the click did, and Next walks on to the Run that was
   * launched.
   */
  it("replays Launch after the launch, saying it happened, and goes on with the same Run", () => {
    const fake = new FakeApp();
    let run = at(fake, "find-run");
    run = goBack(TOUR, run, fake.obs());
    const step = currentStep(TOUR, run)!;
    expect(step.id).toBe("launch");
    expect(run.satisfiedOnEntry).toBe(true);
    expect(fake.obs().present(LAUNCH)).toBe(false);
    expect(stepBody(step, fake.obs())).toMatch(/^Launched: /);

    run = confirmStep(TOUR, run, fake.obs());
    expect(currentStep(TOUR, run)?.id).toBe("find-run");
    expect(fake.app.myRun?.id).toBe("r-new");
  });

  /**
   * The accepted side effect: on the replayed Launch the reader may open New
   * Run again and launch a second Run. The tour then follows THAT one, the id
   * this browser's last Launch received (Identité de tour).
   */
  it("follows a Run launched anew from the replayed Launch step", () => {
    const fake = new FakeApp();
    let run = at(fake, "find-run");
    run = goBack(TOUR, run, fake.obs());
    fake.openModal();
    fake.launch("my-second-run", "r-again");
    run = observeTour(TOUR, run, fake.obs(), 200);
    expect(currentStep(TOUR, run)?.id).toBe("launch");
    run = confirmStep(TOUR, run, fake.obs());
    expect(currentStep(TOUR, run)?.id).toBe("find-run");
    expect(stepById("find-run").target(fake.obs())).toEqual([runRow("r-again")]);
    expect(stepBody(stepById("find-run"), fake.obs())).toContain("my-second-run");
  });

  /** The form closed with the launch: the prompt step before Launch is greyed
   *  out rather than replayed over a field nobody can see. */
  it("does not replay the prompt step once the form is gone", () => {
    const fake = new FakeApp();
    let run = at(fake, "find-run");
    // The fake keeps what was typed; the DOM has no value left to read once the
    // textarea is gone (the hook's `value` answers null).
    fake.type(PROMPT_INPUT, "");
    run = goBack(TOUR, run, fake.obs());
    expect(currentStep(TOUR, run)?.id).toBe("launch");
    expect(canGoBack(TOUR, run, fake.obs())).toBe(false);
  });
});
