import { act, cleanup, render } from "@testing-library/react";
import { NO_SESSIONS_COST } from "../../../test/statsCost";
import type { ReactElement } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { initAppearance, updateAppearance } from "../../../hooks/useAppearance";
import type { Appearance } from "../../../lib/appearance";
import InjectedChart from "../../../run/components/chat/injected/InjectedChart";
import type { ChartKind } from "../../../run/model/chartData";
import type { StatsCost } from "../../../shared/generated/StatsCost";
import type { StatsDistribution } from "../../../shared/generated/StatsDistribution";
import type { StatsOverview } from "../../../shared/generated/StatsOverview";
import type { StatsPerformance } from "../../../shared/generated/StatsPerformance";
import StatsCharts, { type StatsTab } from "../StatsCharts";

/**
 * CORE-692: a chart on screen takes the colours of the page when the mode, the
 * Theme or the status palette changes under it. recharts is given resolved
 * colours, and the React compiler keeps what it does not see change.
 */

const TOKENS = [
  ...["running", "done", "await", "failed", "blocked", "skipped"].map((status) => `--color-st-${status}`),
  ...["--color-accent", "--color-ink-2", "--line", "--line-soft", "--hover", "--text-2", "--harness-claude", "--harness-copilot"],
];
const LOOKS = [
  { theme: "acogni", mode: "dark", colourBlindStatus: false },
  { theme: "acogni", mode: "light", colourBlindStatus: false },
  { theme: "classic", mode: "light", colourBlindStatus: false },
  { theme: "classic", mode: "light", colourBlindStatus: true },
] satisfies Partial<Appearance>[];

/** A sheet where every token has a colour of its own in every look. */
const sheet = LOOKS.map(({ theme, mode, colourBlindStatus }, look) => {
  const palette = colourBlindStatus ? '[data-status-palette="colour-blind"]' : ":not([data-status-palette])";
  const tokens = TOKENS.map((token, i) => `${token}: #${(look + 1).toString(16)}0${(i + 16).toString(16)}ff;`);
  return `html[data-theme="${theme}"][data-mode="${mode}"]${palette} { ${tokens.join(" ")} }`;
}).join("\n");

const style = document.createElement("style");
let inline = "";
beforeEach(() => {
  vi.stubGlobal("fetch", async () => new Response("{}"));
  // recharts draws nothing in a box without a size.
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 600, 300));
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  inline = document.documentElement.style.cssText;
  document.documentElement.style.cssText = "";
  style.textContent = sheet;
  document.head.append(style);
  localStorage.clear();
  initAppearance();
});
afterEach(() => {
  cleanup();
  style.remove();
  localStorage.clear();
  initAppearance();
  document.documentElement.style.cssText = inline;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Every colour on screen, in the order of the page. */
const colours = (root: HTMLElement) =>
  [...root.querySelectorAll<HTMLElement | SVGElement>("*")].flatMap((el) =>
    [el.getAttribute("fill"), el.getAttribute("stroke"), el.style.color, el.style.backgroundColor].filter(
      (value) => value && /^(#|rgb|hsl)/.test(value),
    ),
  );

const HARNESSES = ["claude", "copilot", "aider"];
const spread: StatsDistribution = {
  stats: { min: 1, q1: 2, median: 3, mean: 3, q3: 4, max: 5, fence_low: 1, fence_high: 5 },
  measured: 2,
  expected: 2,
  missing_reasons: [],
};
const measured = HARNESSES.map((harness) => ({
  ...{ harness, context: spread, duration: spread, active_duration: spread, wait_duration: spread, steering: spread },
  steered: { steered: 1, readable: 2 },
}));
const PERFORMANCE: StatsPerformance = {
  harnesses: HARNESSES,
  total: { harnesses: measured },
  by_pipeline: [{ id: "p", name: "Ship", harnesses: measured, nodes: [], subagents: [] }],
  infrastructure: [],
  infrastructure_total: { harnesses: [] },
  by_model: [],
  waited_executions: 0,
  executions: 2,
};
const spent = {
  ...{ usd: 3, average_usd: 1, median_usd: 1, estimated: true, partial: false, executions: 2, readable: 2, unknown: 0 },
  ...{ unpriced_models: [], missing_reasons: [] },
};
const spentBy = { ...spent, harnesses: HARNESSES.map((harness) => ({ harness, ...spent })) };
const spentOn = [{ bucket: "2026-08-27", ...spentBy }];
const COST: StatsCost = {
  ...{ harnesses: HARNESSES, total: spentBy, by_period: spentOn, by_project: [], by_model: [], resolved: [], sessions: NO_SESSIONS_COST },
  by_pipeline: [{ id: "p", name: "Ship", ...spentBy, by_period: spentOn, nodes: [] }],
};
const ran = HARNESSES.map((harness) => ({ harness, executions: 2 }));
const OVERVIEW: StatsOverview = {
  buckets: ["2026-08-27"],
  runs: [{ bucket: "2026-08-27", count: 3 }],
  errors: [{ bucket: "2026-08-27", count: 1 }],
  sessions: [],
  session_harnesses: HARNESSES,
  sessions_by_period: [{ bucket: "2026-08-27", harnesses: ran }],
  sessions_by_pipeline: [{ id: "p", name: "Ship", executions: 6, harnesses: ran, by_period: [], nodes: [] }],
  fires_by_pipeline: [{ pipeline_id: "p", name: "Ship", count: 2 }],
  triggers_created_runs: { fired: 2, distinct_triggers: 1, enabled_triggers: 1 },
};
const stats = (tab: StatsTab) => (
  <StatsCharts tab={tab} overview={OVERVIEW} cost={COST} costError={null} performance={PERFORMANCE} />
);
const injected = (kind: ChartKind) => (
  <InjectedChart spec={{ kind, labels: ["1", "2"], series: [{ name: "Runs", values: [3, 5] }, { name: "Failed", values: [1, 2] }] }} />
);

const CHARTS: [string, ReactElement][] = [
  ...(["runs", "sessions", "triggers", "cost", "performance"] as const).map((tab): [string, ReactElement] => [`Stats, ${tab}`, stats(tab)]),
  ...(["bar", "line", "pie", "scatter"] as const).map((kind): [string, ReactElement] => [`Mode Chat, ${kind}`, injected(kind)]),
];

it("the components under test are compiled, as in the built interface", () => {
  // The cache the compiler gives a component, one numbered cell per value kept.
  for (const component of [StatsCharts, InjectedChart]) expect(/\$\[\d+\] = /.test(String(component))).toBe(true);
});

it.each(CHARTS)("%s: every colour follows the page, as in a chart opened afterwards", (_, chart) => {
  const kept = render(chart).container;
  let before = colours(kept);
  for (const look of LOOKS.slice(1)) {
    act(() => updateAppearance((appearance) => ({ ...appearance, ...look })));
    const opened = render(chart);
    const now = colours(kept);
    expect(now, JSON.stringify(look)).toEqual(colours(opened.container));
    expect(now.length).toBeGreaterThan(0);
    expect(now, JSON.stringify(look)).not.toEqual(before);
    opened.unmount();
    before = now;
  }
});
