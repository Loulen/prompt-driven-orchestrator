/**
 * The tour machine (#823). Every case here is a rule the ticket names:
 * advancement on the observed condition (never on a delay), skippable vs not,
 * a clean stop when the target never appears, and what quitting does.
 */
import { describe, it, expect } from "vitest";
import {
  DEFAULT_TARGET_TIMEOUT_MS,
  canAdvance,
  canGoBack,
  confirmStep,
  currentStep,
  exitOf,
  goBack,
  markTidiedUp,
  needsConfirm,
  observeTour,
  shouldTidyUp,
  skipStep,
  startTour,
  stepAsides,
  stepReadOnly,
  stepSoft,
  type TourRun,
} from "./tour";
import type { TourTidyUp } from "./tourPanels";
import type {
  TourAppState,
  TourDef,
  TourObservation,
  TourStep,
} from "./tourDef";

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

function obs(
  present: string[] = [],
  values: Record<string, string> = {},
  app: Partial<TourAppState> = {},
): TourObservation {
  return {
    app: { ...EMPTY_APP, ...app },
    baseline: EMPTY_APP,
    present: (selector) => present.includes(selector),
    value: (selector) => values[selector] ?? null,
    text: (selector) => values[selector] ?? null,
  };
}

function step(id: string, extra: Partial<TourStep> = {}): TourStep {
  return {
    id,
    title: id,
    body: "",
    target: () => [`#${id}`],
    waitingFor: `the ${id} target`,
    ...extra,
  };
}

function tourOf(...steps: TourStep[]): TourDef {
  return {
    id: "t",
    title: "T",
    blurb: "",
    minutes: 1,
    steps,
    recapIntro: "",
    recap: [],
  };
}

/** The common shape: a step whose condition is a second selector appearing. */
const opensNext = (id: string, marker: string, extra: Partial<TourStep> = {}) =>
  step(id, { done: (o) => o.present(marker), ...extra });

describe("advancing", () => {
  it("moves on when the condition is observed, and not before", () => {
    const tour = tourOf(opensNext("a", "#opened"), step("b"));
    let run = startTour(tour, obs(["#a"]));
    expect(run.index).toBe(0);

    run = observeTour(tour, run, obs(["#a"]), 1_000);
    expect(run.index).toBe(0);

    run = observeTour(tour, run, obs(["#a", "#opened"]), 1_100);
    expect(run.index).toBe(1);
    expect(currentStep(tour, run)?.id).toBe("b");
  });

  it("never advances on time alone — an unmet condition can wait forever", () => {
    const tour = tourOf(opensNext("a", "#opened", { targetTimeoutMs: null }), step("b"));
    let run = startTour(tour, obs(["#a"]));
    for (const now of [1_000, 60_000, 3_600_000]) {
      run = observeTour(tour, run, obs(["#a"]), now);
    }
    expect(run.index).toBe(0);
    expect(run.phase).toBe("running");
  });

  it("finishes after the last step", () => {
    const tour = tourOf(opensNext("a", "#opened"));
    let run = startTour(tour, obs(["#a"]));
    run = observeTour(tour, run, obs(["#a", "#opened"]), 10);
    expect(run.phase).toBe("finished");
  });

  it("advances when the gesture destroys its own target", () => {
    // Clicking Create closes the dialog the step points at. Reading presence
    // first would open a "could not be completed" countdown at the exact moment
    // the user got it right.
    const tour = tourOf(step("create", { done: (o) => o.present("#editor") }), step("b"));
    let run = startTour(tour, obs(["#create"]));
    run = observeTour(tour, run, obs(["#editor"]), 1_000);
    expect(run.index).toBe(1);
  });

  it("stops waiting for a target once a free-input step is satisfied", () => {
    const tour = tourOf(
      step("name", { confirm: true, done: (o) => (o.value("#f") ?? "") !== "" }),
      step("b"),
    );
    let run = startTour(tour, obs(["#name"]));
    const typedThenGone = obs([], { "#f": "tutorial-implement-test" });
    for (const now of [0, 10_000, 20_000]) run = observeTour(tour, run, typedThenGone, now);
    expect(run.phase).toBe("running");
    expect(canAdvance(tour, run, typedThenGone)).toBe(true);
  });

  it("requires every target of a multi-target step", () => {
    const tour = tourOf(
      step("pair", { target: () => ["#one", "#two"], done: (o) => o.present("#linked") }),
      step("b"),
    );
    let run = startTour(tour, obs(["#one"]));
    // Only half the union is on screen: the step is "missing", and the timeout runs.
    run = observeTour(tour, run, obs(["#one"]), 0);
    expect(run.missingSince).toBe(0);
    run = observeTour(tour, run, obs(["#one", "#two"]), 100);
    expect(run.missingSince).toBeNull();
  });
});

describe("free input and acknowledge steps", () => {
  it("waits for Next on a free input, even once the field is filled", () => {
    const tour = tourOf(
      step("name", { confirm: true, done: (o) => (o.value("#f") ?? "") !== "" }),
      step("b"),
    );
    let run = startTour(tour, obs(["#name"]));
    expect(needsConfirm(tour, run, obs(["#name"]))).toBe(true);
    expect(canAdvance(tour, run, obs(["#name"]))).toBe(false);

    const filled = obs(["#name"], { "#f": "tester" });
    run = observeTour(tour, run, filled, 50);
    expect(run.index).toBe(0);
    expect(canAdvance(tour, run, filled)).toBe(true);

    run = confirmStep(tour, run, filled);
    expect(run.index).toBe(1);
  });

  it("refuses Next while the condition is unmet", () => {
    const tour = tourOf(step("name", { confirm: true, done: () => false }), step("b"));
    const run = startTour(tour, obs(["#name"]));
    expect(confirmStep(tour, run, obs(["#name"]))).toBe(run);
  });

  it("a step with no condition is an acknowledge step: Next, always enabled", () => {
    const tour = tourOf(step("read"), step("b"));
    let run = startTour(tour, obs(["#read"]));
    expect(needsConfirm(tour, run, obs(["#read"]))).toBe(true);
    expect(canAdvance(tour, run, obs(["#read"]))).toBe(true);
    run = observeTour(tour, run, obs(["#read"]), 9_999);
    expect(run.index).toBe(0);
    run = confirmStep(tour, run, obs(["#read"]));
    expect(run.index).toBe(1);
  });

  it("does not flash past a step whose condition already held on entry", () => {
    // A new agent node is born isolated, so the "leave it isolated" step arrives
    // already satisfied. Auto-advancing would skip the only thing it teaches.
    const tour = tourOf(step("isolated", { done: () => true }), step("b"));
    let run = startTour(tour, obs(["#isolated"]));
    expect(run.satisfiedOnEntry).toBe(true);
    run = observeTour(tour, run, obs(["#isolated"]), 5_000);
    expect(run.index).toBe(0);
    run = confirmStep(tour, run, obs(["#isolated"]));
    expect(run.index).toBe(1);
  });

  it("disables Next when a step satisfied on entry is undone, and re-enables it when redone", () => {
    let flag = true;
    const tour = tourOf(step("isolated", { done: () => flag }), step("b"));
    const o = obs(["#isolated"]);
    const run = startTour(tour, o);
    expect(run.satisfiedOnEntry).toBe(true);
    flag = false;
    expect(canAdvance(tour, run, o)).toBe(false);
    flag = true;
    expect(canAdvance(tour, run, o)).toBe(true);
    expect(needsConfirm(tour, run, o)).toBe(true);
    expect(observeTour(tour, run, o, 100).index).toBe(0);
  });
});

describe("skipping", () => {
  it("skips an optional step without touching anything", () => {
    const tour = tourOf(step("optional", { skippable: true, done: () => false }), step("b"));
    let run = startTour(tour, obs(["#optional"]));
    run = skipStep(tour, run, obs(["#optional"]));
    expect(run.index).toBe(1);
  });

  it("refuses to skip a step the rest of the tour depends on", () => {
    const tour = tourOf(step("save", { done: () => false }), step("b"));
    const run = startTour(tour, obs(["#save"]));
    expect(skipStep(tour, run, obs(["#save"]))).toBe(run);
  });

  /**
   * #825 — a step may declare that skipping it ends the tour. The case is a
   * *wait*: skipping it means "I have seen enough", and every step after it is
   * about something the thing being waited for has not produced yet. Landing on
   * the recap, which says what was actually observed, beats a failure card.
   */
  it("ends the tour when the skipped step says the rest depends on it", () => {
    const tour = tourOf(
      step("wait", { skippable: true, skipEndsTour: true, done: () => false }),
      step("after", { done: () => false }),
    );
    const run = skipStep(tour, startTour(tour, obs(["#wait"])), obs(["#wait"]));
    expect(run.phase).toBe("finished");
    expect(run.index).toBe(tour.steps.length);
  });
});

describe("a step that decides for itself whether to stop", () => {
  /**
   * #825 — `confirm` as a predicate: the wait step slides on by itself when its
   * subject ended well, and asks for a click when it did not, because the
   * sentence explaining the accident has to be read.
   */
  it("auto-advances or waits for Next depending on what it observed", () => {
    const tour = tourOf(
      step("wait", {
        done: (o) => o.present("#ended"),
        confirm: (o) => o.present("#badly"),
      }),
      step("b"),
    );

    const fine = obs(["#wait", "#ended"]);
    expect(needsConfirm(tour, startTour(tour, obs(["#wait"])), fine)).toBe(false);
    expect(observeTour(tour, startTour(tour, obs(["#wait"])), fine, 10).index).toBe(1);

    const badly = obs(["#wait", "#ended", "#badly"]);
    let run = startTour(tour, obs(["#wait"]));
    run = observeTour(tour, run, badly, 10);
    expect(run.index).toBe(0);
    expect(needsConfirm(tour, run, badly)).toBe(true);
    expect(canAdvance(tour, run, badly)).toBe(true);
    expect(confirmStep(tour, run, badly).index).toBe(1);
  });
});

/**
 * #825 — `soft` as a predicate: a step whose target changes shape under the
 * user. The last step of *First run* rings the `out` row to be clicked, then
 * lights the artifact that opens as a page to read.
 */
describe("a lit area that becomes a zone to roam in", () => {
  it("is resolved against the observation, like the body and the note", () => {
    const opened = step("out", { soft: (o) => o.present("#modal") });
    expect(stepSoft(opened, obs(["#out"]))).toBe(false);
    expect(stepSoft(opened, obs(["#out", "#modal"]))).toBe(true);
  });

  it("still reads a plain flag, and treats its absence as a target to hit", () => {
    expect(stepSoft(step("menu", { soft: true }), obs([]))).toBe(true);
    expect(stepSoft(step("plain"), obs([]))).toBe(false);
  });
});

describe("a target that never appears", () => {
  it("stops the tour cleanly after the timeout, naming what it waited for", () => {
    const tour = tourOf(step("prompt", { failureHint: "The pane was closed." }), step("b"));
    let run = startTour(tour, obs([]));

    run = observeTour(tour, run, obs([]), 1_000);
    expect(run.phase).toBe("running");
    expect(run.missingSince).toBe(1_000);

    run = observeTour(tour, run, obs([]), 1_000 + DEFAULT_TARGET_TIMEOUT_MS);
    expect(run.phase).toBe("failed");
    expect(run.failure).toEqual({
      kind: "missing",
      stepId: "prompt",
      stepNumber: 1,
      total: 2,
      waitingFor: "the prompt target",
      hint: "The pane was closed.",
    });
  });

  it("forgives a target that flickers back before the timeout", () => {
    const tour = tourOf(opensNext("a", "#opened"), step("b"));
    let run = startTour(tour, obs(["#a"]));
    run = observeTour(tour, run, obs([]), 1_000);
    expect(run.missingSince).toBe(1_000);
    run = observeTour(tour, run, obs(["#a"]), 2_000);
    expect(run.missingSince).toBeNull();
    // The clock restarts: the earlier absence is not held against the step.
    run = observeTour(tour, run, obs([]), 3_000);
    expect(run.phase).toBe("running");
    expect(run.missingSince).toBe(3_000);
  });

  it("waits forever when the step says so", () => {
    const tour = tourOf(step("slow", { targetTimeoutMs: null }));
    let run = startTour(tour, obs([]));
    run = observeTour(tour, run, obs([]), 0);
    run = observeTour(tour, run, obs([]), 10 * 60_000);
    expect(run.phase).toBe("running");
  });

  it("is inert once it has stopped", () => {
    const tour = tourOf(step("gone"), step("b"));
    let run = startTour(tour, obs([]));
    run = observeTour(tour, run, obs([]), 0);
    run = observeTour(tour, run, obs([]), DEFAULT_TARGET_TIMEOUT_MS);
    expect(run.phase).toBe("failed");
    expect(observeTour(tour, run, obs(["#gone"]), 99_999)).toBe(run);
    expect(skipStep(tour, run, obs(["#gone"]))).toBe(run);
  });
});

/**
 * #911 — the teardown. The machine decides WHEN (the hook plays it): once, at any
 * exit — the end card (a Full tour chaining on included), a clean stop, a quit —
 * and never while the tour is under way.
 */
describe("tidying up", () => {
  const TIDY: TourTidyUp = { id: "x", failureTitle: "x", run: async () => {} };
  const tidyTour = (...steps: TourStep[]): TourDef => ({ ...tourOf(...steps), teardown: [TIDY] });

  it("is due at the end card, once", () => {
    const tour = tidyTour(step("a"));
    let run = startTour(tour, obs(["#a"]));
    expect(shouldTidyUp(tour, run), "not during the tour").toBe(false);
    run = confirmStep(tour, run, obs(["#a"]));
    expect(run.phase).toBe("finished");
    expect(exitOf(run)).toBe("finish");
    expect(shouldTidyUp(tour, run)).toBe(true);
    run = markTidiedUp(run);
    expect(shouldTidyUp(tour, run), "not a second time").toBe(false);
    expect(shouldTidyUp(tour, run, "quit"), "not even on the way out").toBe(false);
  });

  it("is due on a clean stop: a target that never appeared", () => {
    const tour = tidyTour(step("a"));
    let run = startTour(tour, obs([]));
    run = observeTour(tour, run, obs([]), 0);
    expect(shouldTidyUp(tour, run)).toBe(false);
    run = observeTour(tour, run, obs([]), DEFAULT_TARGET_TIMEOUT_MS);
    expect(run.phase).toBe("failed");
    expect(exitOf(run)).toBe("stopped");
    expect(shouldTidyUp(tour, run)).toBe(true);
  });

  it("is due on a clean stop: a refusal", () => {
    const tour = tidyTour(step("a", { refused: () => "no harness on PATH" }));
    const run = observeTour(tour, startTour(tour, obs(["#a"])), obs(["#a"]), 0);
    expect(run.phase).toBe("failed");
    expect(shouldTidyUp(tour, run)).toBe(true);
  });

  it("is due on a quit, from a step or from the intro card", () => {
    const tour = tidyTour(step("a"), step("b"));
    const running = startTour(tour, obs(["#a"]));
    expect(shouldTidyUp(tour, running, "quit")).toBe(true);
    const intro = startTour(
      { ...tour, intro: { title: "", body: "", footnote: "", prepare: [] } },
      obs(),
    );
    expect(intro.phase).toBe("intro");
    expect(shouldTidyUp(tour, intro)).toBe(false);
    expect(shouldTidyUp(tour, intro, "quit")).toBe(true);
  });

  it("is never due for a tour that installs nothing", () => {
    const tour = tourOf(step("a"));
    const run = confirmStep(tour, startTour(tour, obs(["#a"])), obs(["#a"]));
    expect(run.phase).toBe("finished");
    expect(shouldTidyUp(tour, run)).toBe(false);
    expect(shouldTidyUp(tour, run, "quit")).toBe(false);
  });

  it("starts every tour untidied", () => {
    const tour = tidyTour(step("a"));
    expect(startTour(tour, obs(["#a"])).tidiedUp).toBe(false);
  });
});

// #911 — the panel a gesture opens: lit read-only, with side bubbles on it.
describe("read-only areas and side bubbles", () => {
  const aside = { target: "#prompt", text: "The Run's input." };

  it("shows a step's side bubbles only once its condition holds", () => {
    const s = opensNext("start", "#inspector", { asides: () => [aside] });
    expect(stepAsides(s, obs(["#start"]))).toEqual([]);
    expect(stepAsides(s, obs(["#start", "#inspector"]))).toEqual([aside]);
  });

  it("shows them from the start on an acknowledge step, which has nothing to wait for", () => {
    expect(stepAsides(step("read", { asides: () => [aside] }), obs())).toEqual([aside]);
  });

  it("has neither when the step declares none", () => {
    expect(stepAsides(step("a"), obs())).toEqual([]);
    expect(stepReadOnly(step("a"), obs())).toEqual([]);
  });

  it("resolves the read-only areas against the observation", () => {
    const s = step("a", { readOnly: (o) => (o.present("#panel") ? ["#panel"] : []) });
    expect(stepReadOnly(s, obs())).toEqual([]);
    expect(stepReadOnly(s, obs(["#panel"]))).toEqual(["#panel"]);
  });
});

describe("replaying the previous step (Rejeu d'étape)", () => {
  /** Run a tour up to step `index`, as if the user had walked it. */
  function at(tour: TourDef, index: number, o: TourObservation): TourRun {
    return { ...startTour(tour, o), index, phase: "running" };
  }

  it("refuses on step 1: there is nothing before it", () => {
    const tour = tourOf(opensNext("a", "#opened"), step("b"));
    const o = obs(["#a", "#opened"]);
    const run = startTour(tour, o);
    expect(canGoBack(tour, run, o)).toBe(false);
    expect(goBack(tour, run, o)).toBe(run);
  });

  it("refuses on the intro card, the stop card and the end card", () => {
    const tour = tourOf(opensNext("a", "#opened"), step("b"));
    const o = obs(["#a", "#opened"]);
    for (const phase of ["intro", "failed", "finished"] as const) {
      const run: TourRun = { ...at(tour, 1, o), phase };
      expect(canGoBack(tour, run, o)).toBe(false);
      expect(goBack(tour, run, o)).toBe(run);
    }
  });

  it("replays a satisfied step: shown again, waits for Next, never fails, even with its target gone", () => {
    // « Create it » after the dialog closed: the condition holds, the target is gone.
    const tour = tourOf(step("create", { done: (o) => o.present("#editor") }), step("b"));
    const o = obs(["#editor", "#b"]);
    expect(canGoBack(tour, at(tour, 1, o), o)).toBe(true);
    let run = goBack(tour, at(tour, 1, o), o);
    expect(run.index).toBe(0);
    expect(run.satisfiedOnEntry).toBe(true);
    expect(run.missingSince).toBeNull();
    expect(run.failure).toBeNull();
    expect(needsConfirm(tour, run, o)).toBe(true);
    expect(canAdvance(tour, run, o)).toBe(true);
    // It neither slides on by itself nor starts a missing-target countdown.
    for (const now of [1_000, 10_000, 60_000]) run = observeTour(tour, run, o, now);
    expect(run.index).toBe(0);
    expect(run.phase).toBe("running");
    expect(run.missingSince).toBeNull();
  });

  it("replays an unsatisfied step whose target is on screen as a live step", () => {
    const tour = tourOf(opensNext("a", "#opened"), step("b"));
    const o = obs(["#a", "#b"]);
    expect(canGoBack(tour, at(tour, 1, o), o)).toBe(true);
    let run = goBack(tour, at(tour, 1, o), o);
    expect(run.index).toBe(0);
    expect(run.satisfiedOnEntry).toBe(false);
    expect(needsConfirm(tour, run, o)).toBe(false);
    // Its gesture advances the tour as before.
    run = observeTour(tour, run, obs(["#a", "#opened"]), 100);
    expect(run.index).toBe(1);
  });

  it("refuses when the step before is neither satisfied nor on screen", () => {
    const tour = tourOf(opensNext("a", "#opened"), step("b"));
    const o = obs(["#b"]);
    const run = at(tour, 1, o);
    expect(canGoBack(tour, run, o)).toBe(false);
    expect(goBack(tour, run, o)).toBe(run);
  });

  it("a step flagged replayNeedsTarget is replayable only with its target on screen, condition or not", () => {
    // « Name the pipeline »: its condition holds for good once the pipeline
    // exists, but its field left with the dialog.
    const tour = tourOf(
      step("name", { target: () => ["#field"], done: (o) => o.present("#editor"), replayNeedsTarget: true }),
      step("b"),
    );
    const gone = obs(["#editor", "#b"]);
    expect(canGoBack(tour, at(tour, 1, gone), gone)).toBe(false);
    expect(goBack(tour, at(tour, 1, gone), gone)).toEqual(at(tour, 1, gone));
    const shown = obs(["#editor", "#field", "#b"]);
    expect(canGoBack(tour, at(tour, 1, shown), shown)).toBe(true);
    const run = goBack(tour, at(tour, 1, shown), shown);
    expect(run.index).toBe(0);
    expect(needsConfirm(tour, run, shown)).toBe(true);
  });

  it("needs every target of a multi-target step on screen", () => {
    const tour = tourOf(
      step("a", { target: () => ["#x", "#y"], done: (o) => o.present("#opened") }),
      step("b"),
    );
    expect(canGoBack(tour, at(tour, 1, obs(["#x"])), obs(["#x"]))).toBe(false);
    expect(canGoBack(tour, at(tour, 1, obs(["#x", "#y"])), obs(["#x", "#y"]))).toBe(true);
  });

  it("refuses a step the app is refusing right now: Previous never lands on a stop card", () => {
    const tour = tourOf(
      step("launch", { refused: (o) => o.text("#error"), done: (o) => o.present("#run") }),
      step("b"),
    );
    const o = obs(["#launch", "#run"], { "#error": "no harness" });
    expect(canGoBack(tour, at(tour, 1, o), o)).toBe(false);
  });

  it("replays a step that was skipped", () => {
    const tour = tourOf(step("optional", { skippable: true, done: (o) => o.present("#opened") }), step("b"));
    const o = obs(["#optional", "#b"]);
    let run = skipStep(tour, startTour(tour, o), o);
    expect(run.index).toBe(1);
    expect(canGoBack(tour, run, o)).toBe(true);
    run = goBack(tour, run, o);
    expect(run.index).toBe(0);
    expect(currentStep(tour, run)?.id).toBe("optional");
  });

  it("Previous then Next comes back to the starting step, which plays by its normal rules", () => {
    const tour = tourOf(
      step("name", { done: (o) => o.present("#named") }),
      step("add", { done: (o) => o.present("#node") }),
      step("c"),
    );
    const o = obs(["#named", "#add"]);
    let run = at(tour, 1, o);
    run = goBack(tour, run, o);
    expect(run.index).toBe(0);
    run = confirmStep(tour, run, o);
    expect(run.index).toBe(1);
    expect(currentStep(tour, run)?.id).toBe("add");
    expect(needsConfirm(tour, run, o)).toBe(false);
    run = observeTour(tour, run, obs(["#named", "#add", "#node"]), 100);
    expect(run.index).toBe(2);
  });

  describe("a replayed step the reader undoes: Next follows the current state", () => {
    const named = (v: string) => obs(["#name", "#b"], { "#f": v });
    const tour = tourOf(step("name", { done: (o) => (o.value("#f") ?? "") !== "" }), step("b"));

    it("disables Next once the field is cleared, though the step was satisfied on entry", () => {
      const run = goBack(tour, at(tour, 1, named("implementer")), named("implementer"));
      expect(run.satisfiedOnEntry).toBe(true);
      expect(canAdvance(tour, run, named(""))).toBe(false);
      expect(needsConfirm(tour, run, named(""))).toBe(true);
    });

    it("refuses Next while the field is cleared", () => {
      const run = goBack(tour, at(tour, 1, named("implementer")), named("implementer"));
      const confirmed = confirmStep(tour, run, named(""));
      expect(confirmed).toBe(run);
      expect(currentStep(tour, confirmed)?.id).toBe("name");
    });

    it("redone, waits for Next without advancing on its own, then Next moves on", () => {
      let run = goBack(tour, at(tour, 1, named("implementer")), named("implementer"));
      run = observeTour(tour, run, named(""), 100);
      run = observeTour(tour, run, named("implementer"), 200);
      expect(run.index).toBe(0);
      expect(canAdvance(tour, run, named("implementer"))).toBe(true);
      run = confirmStep(tour, run, named("implementer"));
      expect(currentStep(tour, run)?.id).toBe("b");
    });
  });
});
