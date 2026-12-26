import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import type { PerformanceEffortEntity } from "../shared/generated/PerformanceEffortEntity";
import type { PerformanceModelEffortPair } from "../shared/generated/PerformanceModelEffortPair";
import type { StatsAbsorbedMember } from "../shared/generated/StatsAbsorbedMember";
import type { StatsAbsorption } from "../shared/generated/StatsAbsorption";
import type { StatsCost } from "../shared/generated/StatsCost";
import type { StatsCostAggregate } from "../shared/generated/StatsCostAggregate";
import type { StatsCostEntity } from "../shared/generated/StatsCostEntity";
import type { StatsDistribution } from "../shared/generated/StatsDistribution";
import type { StatsEffortCostEntity } from "../shared/generated/StatsEffortCostEntity";
import type { StatsHarnessCost } from "../shared/generated/StatsHarnessCost";
import type { StatsHarnessPerformance } from "../shared/generated/StatsHarnessPerformance";
import type { StatsModelCostEntity } from "../shared/generated/StatsModelCostEntity";
import type { StatsModelEffortPair } from "../shared/generated/StatsModelEffortPair";
import type { StatsModelPerformanceEntity } from "../shared/generated/StatsModelPerformanceEntity";
import type { StatsOverview } from "../shared/generated/StatsOverview";
import type { StatsPerformance } from "../shared/generated/StatsPerformance";
import type { StatsPerformanceEntity } from "../shared/generated/StatsPerformanceEntity";
import type { StatsProjectCostEntity } from "../shared/generated/StatsProjectCostEntity";
import type { StatsSessionEntity } from "../shared/generated/StatsSessionEntity";
import { resetExtensions } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import Toaster from "../shared/ui/Toaster";
import StatsModal from "../stats/components/StatsModal";
import { layChartsOut } from "./charts";
import { setClock } from "./clock";
import { type Asked, fakeDaemon, Status } from "./daemon";
import { settled } from "./hands";
import { seen } from "./seen";

/**
 * The Stats window over a daemon in memory: what the scenarios of `stats/*.test.tsx` share. It is 10:00 on
 * 1 December 2026. Two harnesses have a price, `claude` and `pi`; `opencode` has none.
 *
 * The Pipelines are « ship » (its last version `ship2`, the one before `ship1`) and « triage ».
 */
export { hint, key, press, settled } from "./hands";

/** That day at `HH:MM`, in the time the daemon counts its days in. */
export const at = (clock: string) => `2026-12-01T${clock}:00Z`;

// --- What the daemon counts --------------------------------------------------------

/** Rows that absorbed others. */
export const absorbed = (...members: (Partial<StatsAbsorbedMember> & { key: string })[]): StatsAbsorbedMember[] => members.map((m) => ({ name: m.key, runs: 1, ...m }));

export function session(id: string, counts: Record<string, number>, over: Partial<StatsSessionEntity> = {}): StatsSessionEntity {
  const harnesses = Object.entries(counts).map(([harness, executions]) => ({ harness, executions }));
  return { id, name: id, executions: harnesses.reduce((sum, h) => sum + h.executions, 0), harnesses, by_period: [{ bucket: "2026-11-30", harnesses }], nodes: [], ...over };
}

/** What a harness cost: `[dollars or null, executions, median]`, all of them readable unless `over` says so. */
export function cost(harness: string, usd: number | null, executions = 1, over: Partial<StatsHarnessCost> = {}): StatsHarnessCost {
  const readable = over.readable ?? (usd === null ? 0 : executions);
  const mean = usd === null ? null : usd / Math.max(1, readable);
  return { harness, usd, estimated: true, partial: false, executions, readable, unknown: executions - readable, average_usd: mean, median_usd: mean, unpriced_models: [], missing_reasons: [], ...over };
}
/** The sum of what harnesses cost. */
export function sum(harnesses: StatsHarnessCost[]): StatsCostAggregate {
  const priced = harnesses.filter((h) => h.usd !== null);
  const add = (of: (h: StatsHarnessCost) => number) => harnesses.reduce((total, h) => total + of(h), 0);
  const usd = priced.length ? priced.reduce((total, h) => total + h.usd!, 0) : null;
  const median = priced.length ? Math.max(...priced.map((h) => h.median_usd ?? 0)) : null;
  return {
    usd, average_usd: usd === null ? null : usd / Math.max(1, add((h) => h.readable)), median_usd: median, estimated: priced.some((h) => h.estimated) || !priced.length, partial: priced.some((h) => h.partial),
    executions: add((h) => h.executions), readable: add((h) => h.readable), unknown: add((h) => h.unknown), harnesses,
    unpriced_models: [...new Set(harnesses.flatMap((h) => h.unpriced_models))], missing_reasons: [...new Set(harnesses.flatMap((h) => h.missing_reasons))],
  };
}
export const spent = (id: string, harnesses: StatsHarnessCost[], over: Partial<StatsCostEntity> = {}): StatsCostEntity => ({ id, name: id, ...sum(harnesses), by_period: [{ bucket: "2026-11-30", ...sum(harnesses) }], nodes: [], ...over });
/** A model at an effort, among the couples of a node. */
export const couple = (model: string, effort: string | null, harnesses: StatsHarnessCost[], over: Partial<StatsModelEffortPair> = {}): StatsModelEffortPair => ({
  model, model_provenance: "observed", effort, effort_provenance: effort === null ? null : "requested", key: JSON.stringify([model, effort]), runs: 1, ...sum(harnesses), ...over,
});
export const effortCost = (effort: string | null, harnesses: StatsHarnessCost[], pipelines: StatsCostEntity[], over: Partial<StatsEffortCostEntity> = {}): StatsEffortCostEntity => ({
  ...spent(effort ?? "", harnesses), name: effort ?? "not set", effort, provenance: effort === null ? null : "observed", pipelines, ...over,
});
export const modelCost = (id: string, efforts: StatsEffortCostEntity[], over: Partial<StatsModelCostEntity> = {}): StatsModelCostEntity => {
  const names = [...new Set(efforts.flatMap((e) => e.harnesses.map((h) => h.harness)))];
  const harnesses = names.map((name) => {
    const all = efforts.flatMap((e) => e.harnesses).filter((h) => h.harness === name);
    return cost(name, all.reduce((total, h) => total + (h.usd ?? 0), 0), all.reduce((total, h) => total + h.executions, 0), { provenance: "observed" });
  });
  return { ...spent(id, harnesses), provenance: "observed", efforts, ...over };
};

/** A distribution by its min, Q1, median, Q3 and max; its mean is a tenth over the median, its fences halfway to the ends. */
export function spread(values: [number, number, number, number, number] | string, measured = 4, expected = measured, reasons: string[] = []): StatsDistribution {
  if (typeof values === "string") return { stats: null, measured: 0, expected: expected || 1, missing_reasons: [values] };
  const [min, q1, median, q3, max] = values;
  return { stats: { min, q1, median, q3, max, mean: median * 1.1, fence_low: (min + q1) / 2, fence_high: (q3 + max) / 2 }, measured, expected, missing_reasons: reasons };
}
const MIN = 60_000;
/** What a harness took: the middle of its context in tokens, of its minutes, of the minutes it waited, and the messages that steered it. */
export function took(harness: string, [context, minutes, waited = 0, messages = 0]: [number, number, number?, number?], over: Partial<StatsHarnessPerformance> = {}): StatsHarnessPerformance {
  const around = (v: number): [number, number, number, number, number] => [v / 2, v * 0.8, v, v * 1.5, v * 4];
  return {
    harness, context: spread(around(context)), duration: spread(around(minutes * MIN)), active_duration: spread(around((minutes - waited) * MIN)), wait_duration: spread(around(waited * MIN)),
    steering: spread(around(messages)), steered: { steered: messages ? 3 : 0, readable: 4 }, ...over,
  };
}
export const played = (id: string, harnesses: StatsHarnessPerformance[], over: Partial<StatsPerformanceEntity> = {}): StatsPerformanceEntity => ({ id, name: id, harnesses, nodes: [], subagents: [], ...over });
export const effortPlayed = (effort: string | null, harnesses: StatsHarnessPerformance[], pipelines: StatsPerformanceEntity[], over: Partial<PerformanceEffortEntity> = {}): PerformanceEffortEntity => ({
  ...played(effort ?? "", harnesses), name: effort ?? "not set", effort, provenance: effort === null ? null : "observed", pipelines, ...over,
});
export const modelPlayed = (id: string, harnesses: StatsHarnessPerformance[], efforts: PerformanceEffortEntity[], over: Partial<StatsModelPerformanceEntity> = {}): StatsModelPerformanceEntity => ({ ...played(id, harnesses), provenance: "observed", efforts, ...over });
export const pairPlayed = (model: string, effort: string | null, harnesses: StatsHarnessPerformance[], over: Partial<PerformanceModelEffortPair> = {}): PerformanceModelEffortPair => ({
  model, model_provenance: "observed", effort, effort_provenance: effort === null ? null : "requested", key: JSON.stringify([model, effort]), runs: 1, harnesses, ...over,
});

const SHIP = { name: "ship" };
export const OVERVIEW: StatsOverview = {
  buckets: ["2026-11-28", "2026-11-29", "2026-11-30", "2026-12-01"],
  runs: [{ bucket: "2026-11-28", count: 3 }, { bucket: "2026-11-30", count: 5 }, { bucket: "2026-12-01", count: 2 }],
  errors: [{ bucket: "2026-11-30", count: 1 }, { bucket: "2026-12-01", count: 2 }],
  sessions: [],
  fires_by_pipeline: [{ pipeline_id: "triage", name: "triage", count: 4 }, { pipeline_id: "sweep", name: "weekly-sweep-of-everything", count: 1 }],
  triggers_created_runs: { fired: 4, distinct_triggers: 2, enabled_triggers: 3 },
  session_harnesses: ["claude", "pi"],
  sessions_by_period: [{ bucket: "2026-11-28", harnesses: [{ harness: "claude", executions: 6 }] }, { bucket: "2026-11-30", harnesses: [{ harness: "claude", executions: 7 }, { harness: "pi", executions: 3 }] }],
  sessions_by_pipeline: [
    session("ship1", { claude: 2 }, { ...SHIP, runs: 1, last_run: at("07:00") }),
    session("ship2", { claude: 6, pi: 3 }, { ...SHIP, runs: 4, last_run: at("09:00"), nodes: [session("review", { pi: 3 }, { runs: 3, last_run: at("09:00") }), session("build", { claude: 6 }, { runs: 4, last_run: at("08:00") })] }),
    session("triage", { claude: 5 }, { runs: 5, last_run: at("06:00") }),
  ],
};

const infra = (pipeline: string) => spent(`${pipeline}:infrastructure`, [cost("claude", 0.1, 2)], { name: "Infrastructure", models: [couple("claude-opus-5", null, [cost("claude", 0.1, 2)])] });
const BUILD = spent("build", [cost("claude", 6, 4, { provenance: "observed", effort_provenance: "requested" })], {
  runs: 4, last_run: at("08:00"), models: [couple("claude-opus-5", "high", [cost("claude", 5, 3, { provenance: "observed", effort_provenance: "requested" })], { runs: 3, last_run: at("07:00") }), couple("claude-opus-5", null, [cost("claude", 1, 1, { provenance: "observed" })], { last_run: at("08:00") })],
});
const REVIEW = spent("review", [cost("pi", 1.5, 3, { provenance: "requested", effort_provenance: "observed", provider: "openrouter" }), cost("opencode", null, 1, { missing_reasons: ["harness has no cost source"] })], { runs: 3, last_run: at("09:00") });
const SHIP2 = spent("ship2", [cost("claude", 6.1, 6), cost("pi", 1.5, 3, { partial: true, unpriced_models: ["gpt-x"] }), cost("opencode", null, 1, { missing_reasons: ["harness has no cost source"] })], {
  ...SHIP, runs: 4, last_run: at("09:00"), nodes: [REVIEW, BUILD, infra("ship2")],
});
const SHIP1 = spent("ship1", [cost("claude", 0.5, 2)], { ...SHIP, runs: 1, last_run: at("07:00"), nodes: [spent("build", [cost("claude", 0.5, 2)], { runs: 1 })] });
const TRIAGE = spent("triage", [cost("claude", 2, 5)], { runs: 5, last_run: at("06:00"), nodes: [spent("sort", [cost("claude", 2, 5)], { runs: 5 })] });
const project = (id: string, pipelines: StatsCostEntity[], harnesses: StatsHarnessCost[]): StatsProjectCostEntity => ({ ...spent(id, harnesses), pipelines });
const OPUS = modelCost("claude-opus-5", [
  effortCost("high", [cost("claude", 5, 3, { effort_provenance: "requested" })], [spent("ship2", [cost("claude", 5, 3)], { ...SHIP, runs: 3, nodes: [BUILD] })], { runs: 3, last_run: at("07:00"), provenance: "requested" }),
  effortCost("low", [cost("claude", 2, 5, { effort_provenance: "observed" })], [TRIAGE], { runs: 5, last_run: at("06:00") }),
  effortCost(null, [cost("claude", 1.1, 3)], [spent("ship2", [cost("claude", 1.1, 3)], { ...SHIP, nodes: [infra("ship2")] })], { runs: 4, last_run: at("09:00") }),
], { runs: 9, last_run: at("09:00") });
const GPT = modelCost("gpt-5.2", [effortCost("medium", [cost("pi", 1.5, 3)], [SHIP2])], { runs: 3, last_run: at("08:30"), provenance: "requested", harnesses: [cost("pi", 1.5, 3, { provenance: "requested", provider: "openrouter" })] });
export const COST: StatsCost = {
  harnesses: ["claude", "pi", "opencode"],
  total: sum([cost("claude", 8.6, 13), cost("pi", 1.5, 3, { partial: true, unpriced_models: ["gpt-x"] }), cost("opencode", null, 1, { missing_reasons: ["harness has no cost source"] })]),
  by_period: [{ bucket: "2026-11-28", ...sum([cost("claude", 2.5, 7)]) }, { bucket: "2026-11-30", ...sum([cost("claude", 6.1, 6), cost("pi", 1.5, 3, { partial: true })]) }],
  by_pipeline: [SHIP2, TRIAGE, SHIP1],
  by_project: [project("Shop", [SHIP1, SHIP2], [cost("claude", 6.6, 8), cost("pi", 1.5, 3, { partial: true })]), project("No project", [TRIAGE], [cost("claude", 2, 5)])],
  by_model: [OPUS, GPT],
  resolved: [{ key: "claude-opus-5", tier: "fetched", input: 5, output: 25 }, { key: "gpt-5.2", tier: "manual", input: 1.25, output: 10 }],
};

const CLAUDE_BUILD = took("claude", [90_000, 10, 4, 2]);
const PI_REVIEW = took("pi", [30_000, 3, 0, 0]);
const NONE = took("opencode", [0, 1], { context: spread("harness has no context source"), steering: spread("no transcript"), steered: { steered: 0, readable: 0 } });
export const PERFORMANCE: StatsPerformance = {
  harnesses: ["claude", "pi"],
  total: { harnesses: [took("claude", [60_000, 8, 2, 1]), PI_REVIEW] },
  waited_executions: 2,
  executions: 14,
  by_pipeline: [
    played("ship2", [took("claude", [80_000, 9, 3, 1]), PI_REVIEW], {
      ...SHIP, runs: 4, last_run: at("09:00"),
      nodes: [
        played("review", [PI_REVIEW], { runs: 3, last_run: at("09:00"), interactive: false, orchestrator: true }),
        played("build", [CLAUDE_BUILD], {
          runs: 4, last_run: at("08:00"), interactive: true, orchestrator: false, subagents: [played("explore", [took("claude", [20_000, 2])]), played("verify", [took("claude", [40_000, 1])])],
          models: [pairPlayed("claude-opus-5", "high", [CLAUDE_BUILD], { runs: 3, last_run: at("07:00") }), pairPlayed("claude-opus-5", null, [took("claude", [50_000, 5])], { last_run: at("08:00") })],
        }),
      ],
    }),
    played("ship1", [took("claude", [70_000, 12])], { ...SHIP, runs: 1, last_run: at("07:00"), nodes: [played("build", [took("claude", [70_000, 12])], { runs: 1, interactive: false, orchestrator: false })] }),
    played("triage", [took("claude", [15_000, 2])], { runs: 5, last_run: at("06:00"), nodes: [played("sort", [took("claude", [15_000, 2])], { runs: 5, interactive: false, orchestrator: false })] }),
  ],
  infrastructure: [played("manager", [took("claude", [25_000, 30])]), played("merge-resolver", [NONE])],
  infrastructure_total: { harnesses: [took("claude", [25_000, 30])] },
  by_model: [
    modelPlayed("gpt-5.2", [PI_REVIEW], [effortPlayed("medium", [PI_REVIEW], [played("ship2", [PI_REVIEW], { ...SHIP, nodes: [played("review", [PI_REVIEW], { interactive: false, orchestrator: true })] })])], { runs: 3, last_run: at("08:30"), provenance: "requested" }),
    modelPlayed("claude-opus-5", [took("claude", [60_000, 8, 2, 1])], [
      effortPlayed("high", [CLAUDE_BUILD], [played("ship2", [CLAUDE_BUILD], { ...SHIP, nodes: [played("build", [CLAUDE_BUILD], { interactive: true, orchestrator: false })] })], { runs: 3, last_run: at("07:00"), provenance: "mixed" }),
      effortPlayed(null, [took("claude", [15_000, 2])], [played("triage", [took("claude", [15_000, 2])], { nodes: [played("sort", [took("claude", [15_000, 2])], { interactive: false, orchestrator: false })] })], { runs: 5, last_run: at("08:00") }),
    ], { runs: 9, last_run: at("09:00") }),
  ],
};

// --- The window ----------------------------------------------------------------------

interface Held {
  overview: StatsOverview | Status;
  cost: StatsCost | Status;
  performance: StatsPerformance | Status;
  absorptions: StatsAbsorption[] | Status;
  /** The refused operations, by the sentence of the refusal: `price_table sync`. */
  denied: Record<string, string>;
}
export let stats: ReturnType<typeof stand>;
function stand(held: Partial<Held>, routes: Parameters<typeof fakeDaemon>[0] = {}) {
  const state: Held = { overview: OVERVIEW, cost: COST, performance: PERFORMANCE, absorptions: [], denied: {}, ...held };
  const list = () => (state.absorptions instanceof Status ? state.absorptions : { absorptions: state.absorptions });
  return Object.assign(fakeDaemon({
    "GET /ext": [],
    "GET /stats/overview": () => state.overview,
    "GET /stats/cost": () => state.cost,
    "GET /stats/performance": () => state.performance,
    "GET /stats/absorptions": list,
    "POST /stats/absorptions": list,
    "DELETE /stats/absorptions/member": list,
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { resource: string; verb: string | { action: string } }[] }).operations.map(({ resource, verb }) => {
        const sentence = state.denied[`${resource} ${typeof verb === "string" ? verb : verb.action}`];
        return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
      }),
    }),
    ...routes,
  }), { state });
}

/** The size of the charts is set once a scenario, however many times it opens Stats. */
let laidOut = false;
export const onClose = vi.fn();
export function aroundEachStats() {
  beforeEach(() => {
    localStorage.clear();
    sessionStorage.clear();
    onClose.mockClear();
  });
  afterEach(() => {
    laidOut = false;
    cleanup();
    resetToasts();
    resetExtensions();
    window.history.replaceState(null, "", "/");
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    expect(stats.unknown.join()).toBe("");
  });
}

let resized: Map<object, [(entries: object[]) => void, Set<Element>]>;
/** An element changed size: whoever watches it hears so. */
export const grow = (el: Element) => act(() => { for (const [heard, els] of [...resized.values()]) if (els.has(el)) heard([{ target: el, contentRect: {} }]); });

type Entry = Partial<Parameters<typeof StatsModal>[0]>;
/** Open Stats, the daemon holding `held`. */
export async function openStats(held: Partial<Held> = {}, entry: Entry = {}, routes?: Parameters<typeof fakeDaemon>[0]) {
  cleanup();
  stats = stand(held, routes);
  setClock();
  if (!laidOut) layChartsOut();
  laidOut = true;
  resized = new Map();
  vi.stubGlobal("ResizeObserver", class {
    constructor(heard: (entries: object[]) => void) { resized.set(this, [heard, new Set()]); }
    observe(el: Element) {
      resized.get(this)?.[1].add(el);
      if (el.matches(".recharts-responsive-container")) resized.get(this)?.[0]([{ target: el, contentRect: { width: 400, height: 200 } }]);
    }
    unobserve(el: Element) { resized.get(this)?.[1].delete(el); }
    disconnect() { resized.delete(this); }
  });
  const ui = (open: boolean, more: Entry = {}) => (
    <>
      <StatsModal open={open} onClose={onClose} {...entry} {...more} />
      <Toaster />
    </>
  );
  const view = render(ui(true));
  await settled();
  await settled();
  return {
    close: async () => (view.rerender(ui(false)), settled()),
    reopen: async (more: Entry = {}) => (view.rerender(ui(true, more)), await settled(), settled()),
  };
}

export const tab = async (name: string) => (fireEvent.click(within(screen.getByRole("tablist")).getByRole("tab", { name })), await settled(), settled());
/** What a part of the window says, its hovers with `titles`. */
export const part = (testId: string, titles = false) => {
  const el = screen.queryByTestId(testId);
  return el ? seen(el, { titles }) : [`(no ${testId})`];
};
/** What was asked of the figures. */
export const reads = () => stats.asked(/^GET \/stats\/(overview|cost|performance)/).map((line) => line.replace("GET /stats/", ""));
export const sent = () => stats.asked(/^(POST|PUT|DELETE) (?!\/(authorize|actors))/);
export const look = (titles = false, root: Element = screen.getByTestId("stats-modal")) => seen(root, { titles });
/** The page under the window's bars. */
export const page = (titles = false) => [...document.querySelectorAll(".sx-filt, .sx-page")].flatMap((el) => seen(el, { titles }));
/** What a screen reader hears of the marks and figures whose words are longer than what they show. */
export const spoken = (root: Element | string) =>
  [...(typeof root === "string" ? screen.getByTestId(root) : root).querySelectorAll<HTMLElement>("[aria-label]")].filter((el) => el.getAttribute("role") === "img" || (el.textContent && el.textContent !== el.getAttribute("aria-label"))).map((el) => `${el.textContent || "(mark)"}: ${el.getAttribute("aria-label")}`);
/** The rows of the ranking, then those of the table beside it. */
const rows = () => [...document.querySelectorAll<HTMLElement>(".sx-rank [role=option]")];
export const ranking = () => rows().map((el) => `${el.dataset.checked === "true" ? "* " : ""}${el.dataset.flash ? "! " : ""}${seen(el).join().slice(1, -1)}`);
export const table = (root: ParentNode = document) => [...root.querySelectorAll<HTMLElement>(".sx-table tr")].map((el) => `${el.dataset.checked === "true" ? "* " : ""}${el.dataset.flash ? "! " : ""}${[...el.children].map((cell) => seen(cell).join(" ")).join(" | ")}`);
export const crumbs = () => seen(screen.getByRole("navigation", { name: "Level" })).join().replace(/<layers> /, "");
/** The row `name` of the ranking, the `nth` of that name. */
export const ranked = (name: string, nth = 0) => rows().filter((el) => el.title === name)[nth];
export const rank = async (name: string, nth = 0) => (fireEvent.click(ranked(name, nth)), settled());
/** Tick or untick a chip of the filters. */
export const toggle = async (name: string) => (fireEvent.click(screen.getByRole("checkbox", { name })), settled());
export const choose = async (select: string, option: string) => {
  const field = screen.getByRole<HTMLSelectElement>("combobox", { name: select });
  fireEvent.change(field, { target: { value: [...field.options].find((o) => o.text === option)!.value } });
  await settled();
};
/** Open a row of the table by its name. */
export const openRow = async (name: string, nth = 0) => (fireEvent.click(screen.getAllByRole("button", { name: `Open ${name}` })[nth]), settled());
