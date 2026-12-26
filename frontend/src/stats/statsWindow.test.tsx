import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it, onTestFinished, vi } from "vitest";
import type { StatsTabContext } from "../shared/extensions/contract";
import { usePipelineLinkReturn } from "../shared/extensions/pipelineLinkReturn";
import { drawing, leave, over, paint } from "../test/charts";
import { serve } from "../test/runsList";
import { later, settle, Status } from "../test/daemon";
import { aroundEachStats, COST, hint, key, look, onClose, openStats, OVERVIEW, page, part, PERFORMANCE, press, reads, sent, session, settled, spoken, stats, tab, toggle, rank, ranking, choose } from "../test/statsWindow";

/** The Stats window: its five tabs, what each asks of the daemon and when, its period, its prices, its extensions. */
aroundEachStats();

const charts = () => [...document.querySelectorAll(".sx-chart")];
const tip = () => part("stats-chart-tooltip");

it("opens on the Runs of the last 30 days: how many, how many failed, day by day", async () => {
  const unpaint = paint(["--color-st-running", "--color-st-failed", "--color-st-done"]);
  onTestFinished(unpaint);
  await openStats();
  expect(screen.getByRole("group", { name: "Period" })).toBeInTheDocument();
  expect(look(true)).toEqual([
    "<icon>StatsRuns",
    "Computed 10:00",
    "[7d]‹7 days› [on 30d]‹30 days› [90d]‹90 days› [All]‹All time›",
    "[<rotate-cw> Refresh]",
    "[<x> Close stats]",
    "[on <play> Runs‹Runs›] [<cpu> Sessions‹Sessions›] [<timer> Triggers‹Triggers›] [<coins> Cost‹Cost›] [<gauge> Performance‹Performance›]",
    "2026-11-02 – 2026-12-01",
    "[completed runs only]‹Count only the runs that completed›",
    "Cohort: runs started in the period",
    "Runs 10",
    "Failed 3",
    "Failure rate 30%",
    "Busiest day 5",
    "Runs by outcome Not failed7 Failed3",
    "<icon>",
  ]);
  expect([drawing(charts()[0]), spoken("stats-modal"), document.activeElement?.getAttribute("data-testid")]).toEqual([
    ["x: 28 Nov 29 Nov 30 Nov 1 Dec", "y: 0 2 4 6 8", "Not failed #000001 at 74, 61 high", "Not failed #000001 at 248, 81 high", "Failed #000002 at 248, 20 high", "Failed #000002 at 335, 41 high"],
    ["7d30d90dAll: Period", "RunsSessionsTriggersCostPerformance: Stats sections", "completed runs only: Overview filters"],
    null,
  ]);
  expect([...document.querySelectorAll<HTMLElement>(".sx-swatch")].map((el) => el.style.backgroundColor)).toEqual(["rgb(0, 0, 1)", "rgb(0, 0, 2)"]);
  const steps = [];
  for (const x of [80, 200, 270]) {
    await over(charts()[0], x);
    steps.push(tip());
  }
  await leave(charts()[0], 270);
  expect([steps, tip()]).toEqual([[["28 Nov", "Not failed 3", "Failed 0"], ["29 Nov", "Not failed 0", "Failed 0"], ["30 Nov", "Not failed 4", "Failed 1"]], ["(no stats-chart-tooltip)"]]);
  // By week there is no busiest day; nothing at all is said so.
  stats.state.overview = { ...OVERVIEW, buckets: ["2026-W47"], runs: [], errors: [{ bucket: "2026-W47", count: 2 }] };
  await press("Refresh");
  const weeks = page();
  stats.state.overview = { ...OVERVIEW, runs: [{ bucket: "2026-11-28", count: 1 }], errors: [{ bucket: "2026-11-28", count: 3 }] };
  await press("Refresh");
  const reopened = page();
  stats.state.overview = { ...OVERVIEW, buckets: [] };
  await press("Refresh");
  expect([weeks, reopened, page()]).toEqual([
    ["[completed runs only]", "Cohort: runs started in the period", "Runs 0", "Failed 2", "Failure rate —", "Busiest period 0", "Runs by outcome Not failed0 Failed2", "<icon>"],
    ["[completed runs only]", "Cohort: runs started in the period", "Runs 1", "Failed 3", "Failure rate 100%", "Busiest day 1", "Runs by outcome Not failed0 Failed3", "<icon>"],
    ["[completed runs only]", "Cohort: runs started in the period", "No runs in this period."],
  ]);
});

it("the Triggers tab counts the fires, and the Runs they created", async () => {
  const unpaint = paint(["--color-st-running", "--color-st-failed", "--color-st-done"]);
  onTestFinished(unpaint);
  await openStats();
  await tab("Triggers");
  expect([page(true), drawing(charts()[0])]).toEqual([
    [
      "[completed runs only]‹Count only the runs that completed›",
      "Cohort: runs started in the period · trigger fires are not filtered by run status",
      "Fires that created a run: 4",
      "Triggers fired 2 of 3 enabled triggers fired‹enabled triggers fired›",
      "Fires 5",
      "Fires by pipeline 2",
      "<icon>",
    ],
    ["x: triage weekly-sweep-of-e…", "y: 0 1 2 3 4", "triage #000003 at 107, 162 high", "weekly-sweep-of-everything #000003 at 281, 41 high"],
  ]);
  await over(charts()[0], 280);
  expect(tip()).toEqual(["weekly-sweep-of-everything", "Fires 1"]);
  stats.state.overview = { ...OVERVIEW, fires_by_pipeline: [] };
  await press("Refresh");
  expect(page().slice(-3)).toEqual(["Fires 0", "Fires by pipeline 0", "No trigger fires in this period."]);
});

it("the Sessions tab ranks the Pipelines by their sessions, and opens on the nodes of one", async () => {
  await openStats();
  await tab("Sessions");
  expect([page(true), charts().map(drawing)]).toEqual([
    [
      "[off <arrow-up> Up a level] <layers> Total‹Total› [completed runs only]‹Count only the runs that completed›",
      "Cohort: runs started in the period",
      "Sessions 16",
      "claude 13",
      "pi 3",
      "Sessions by harness claude13 pi3",
      "<icon>",
      "By pipeline 3",
      "[on Total]‹Total›",
      "[‹Select ship› ship 9]‹ship›",
      "[‹Select triage› triage 5]‹triage›",
      "[‹Select ship› ship 2]‹ship›",
      "By pipeline 3",
      "[Name‹Name›] [Total‹Total› <arrow-down>] [claude] [pi]",
      "ship‹ship› 9 6 3",
      "triage‹triage› 5 5 —",
      "ship‹ship› 2 2 —",
    ],
    [["x: 28 Nov 30 Nov", "y: 0 3 6 9 12", "claude #f0883e at 117, 81 high", "claude #f0883e at 291, 95 high", "pi hsl(242 64% 58%) at 291, 41 high"]],
  ]);
  expect([...document.querySelectorAll<HTMLElement>(".sx-swatch")].map((el) => el.style.backgroundColor)).toEqual([
    "rgb(240, 136, 62)",
    "rgb(84, 79, 216)",
    "rgb(240, 136, 62)",
    "rgb(84, 79, 216)",
    "rgb(240, 136, 62)",
    "rgb(84, 79, 216)",
  ]);
  await over(charts()[0], 290);
  expect(tip()).toEqual(["30 Nov", "claude 7", "pi 3"]);
  await leave(charts()[0], 290);
  await rank("ship");
  expect([page(), charts().map(drawing)]).toEqual([
    [
      "[<arrow-up> Up a level] [<layers> Total] / ship [completed runs only]",
      "Cohort: runs started in the period",
      "Sessions 9",
      "claude 6",
      "pi 3",
      "Sessions by harness claude6 pi3",
      "<icon>",
      "By pipeline 3",
      "[Total]",
      "[on ship 9]",
      "[triage 5]",
      "[ship 2]",
      "ship · by node 2",
      "[Name] [Total <arrow-down>] [claude] [pi]",
      "build 6 6 —",
      "review 3 — 3",
    ],
    [["x: 30 Nov", "y: 0 3 6 9 12", "claude #f0883e at 204, 81 high", "pi hsl(242 64% 58%) at 204, 41 high"]],
  ]);
  // A column sorts, then the other way round; the largest share stays marked.
  const table = () => [...document.querySelectorAll(".sx-table tr")].map((row) => `${row.textContent}${row.querySelector("[data-top]") ? " <-" : ""} ${(row.querySelector(".sx-inbar") as HTMLElement | null)?.style.width ?? ""}`);
  const sorted = [];
  for (const column of ["claude", "Name", "Name", "Total"]) {
    fireEvent.click(within(screen.getByRole("table")).getByRole("button", { name: column }));
    await settled();
    sorted.push([column, table(), [...document.querySelectorAll("th")].map((th) => th.getAttribute("aria-sort"))]);
  }
  expect(sorted).toEqual([
    ["claude", ["NameTotalclaudepi ", "build66— <- 100%", "review3—3 50%"], [null, null, "descending", null]],
    ["Name", ["NameTotalclaudepi ", "build66— <- 100%", "review3—3 50%"], ["ascending", null, null, null]],
    ["Name", ["NameTotalclaudepi ", "review3—3 50%", "build66— <- 100%"], ["descending", null, null, null]],
    ["Total", ["NameTotalclaudepi ", "build66— <- 100%", "review3—3 50%"], [null, "descending", null, null]],
  ]);
  await press("Up a level");
  expect(page()[0]).toEqual("[off <arrow-up> Up a level] <layers> Total [completed runs only]");
  stats.state.overview = { ...OVERVIEW, sessions_by_period: [], sessions_by_pipeline: [session("quiet", {})] };
  await press("Refresh");
  expect(page()).toEqual([
    "[off <arrow-up> Up a level] <layers> Total [completed runs only]",
    "Cohort: runs started in the period",
    "Sessions 0",
    "claude 0",
    "pi 0",
    "Sessions by harness claude0 pi0",
    "No activity in this period.",
    "By pipeline 1",
    "[on Total]",
    "[quiet 0]",
    "By pipeline 1",
    "[Name] [Total <arrow-down>] [claude] [pi]",
    "quiet 0 — —",
  ]);
});

it("each tab asks for its figures once, when it opens, of its own Runs; the period and Refresh ask again", async () => {
  await openStats();
  const steps: unknown[] = [["opened", reads()]];
  let seenSoFar = reads().length;
  const step = async (name: string, act: () => Promise<unknown>) => {
    await act();
    const all = reads();
    steps.push([name, all.slice(seenSoFar).map((r) => r.replace(/from=(\S+?)T00:00:00.000Z&to=(\S+?)T00:00:00.000Z/, "$1..$2")), part("stats-period-days").join()]);
    seenSoFar = all.length;
  };
  await step("Cost", () => tab("Cost"));
  await step("Performance", () => tab("Performance"));
  await step("Cost again", () => tab("Cost"));
  await step("Cost, completed only", () => toggle("completed runs only"));
  await step("Performance again", () => tab("Performance"));
  await step("Performance, every run", () => toggle("completed runs only"));
  await step("Sessions", () => tab("Sessions"));
  await step("Sessions, completed only", () => toggle("completed runs only"));
  await step("Runs", () => tab("Runs"));
  await step("7 days", () => press("7d"));
  await step("90 days", () => press("90d"));
  await step("all time", () => press("All"));
  await step("Performance, over that time", () => tab("Performance"));
  await step("Refresh", () => press("Refresh"));
  await step("30 days, Refresh behind", () => press("30d"));
  expect(steps).toEqual([
    ["opened", ["overview?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day"]],
    ["Cost", ["cost?2026-11-02..2026-12-02&bucket=day"], "2026-11-02 – 2026-12-01"],
    ["Performance", ["performance?2026-11-02..2026-12-02&completed_only=true"], "2026-11-02 – 2026-12-01"],
    ["Cost again", [], "2026-11-02 – 2026-12-01"],
    ["Cost, completed only", ["cost?2026-11-02..2026-12-02&bucket=day&completed_only=true"], "2026-11-02 – 2026-12-01"],
    ["Performance again", [], "2026-11-02 – 2026-12-01"],
    ["Performance, every run", ["performance?2026-11-02..2026-12-02"], "2026-11-02 – 2026-12-01"],
    ["Sessions", [], "2026-11-02 – 2026-12-01"],
    ["Sessions, completed only", ["overview?2026-11-02..2026-12-02&bucket=day&completed_only=true"], "2026-11-02 – 2026-12-01"],
    ["Runs", [], "2026-11-02 – 2026-12-01"],
    ["7 days", ["overview?2026-11-25..2026-12-02&bucket=day&completed_only=true"], "2026-11-25 – 2026-12-01"],
    ["90 days", ["overview?2026-09-03..2026-12-02&bucket=week&completed_only=true"], "2026-09-03 – 2026-12-01"],
    ["all time", ["overview?1970-01-01..2026-12-02&bucket=month&completed_only=true"], "(no stats-period-days)"],
    ["Performance, over that time", ["performance?1970-01-01..2026-12-02"], "(no stats-period-days)"],
    ["Refresh", ["overview?1970-01-01..2026-12-02&bucket=month&completed_only=true", "performance?1970-01-01..2026-12-02&refresh=true"], "(no stats-period-days)"],
    ["30 days, Refresh behind", ["overview?2026-11-02..2026-12-02&bucket=day&completed_only=true", "performance?2026-11-02..2026-12-02&refresh=true"], "2026-11-02 – 2026-12-01"],
  ]);
  await tab("Runs");
  expect(page()).toEqual([
    "[on <check>completed runs only]",
    "Cohort: runs started in the period · completed runs only (failed, stopped and running runs left out)",
    "Runs 10",
    "Errors: 3 completed only",
    "Failure rate 30%",
    "Busiest day 5",
    "Runs by outcome Not failed7 Failed3",
    "<icon>",
  ]);
});

it("a click on the period while its figures are read: the last answer asked for is the one shown", async () => {
  await openStats();
  await tab("Cost");
  const [slow, quick] = [later({ ...COST, by_pipeline: COST.by_pipeline.slice(0, 1) }), later({ ...COST, by_pipeline: COST.by_pipeline.slice(1) })];
  const old = later({ ...OVERVIEW, runs: [] });
  stats.on("GET /stats/cost", slow.answer);
  stats.on("GET /stats/overview", old.answer);
  await press("7d");
  const waiting = [look().slice(1, 5), ranking().length, document.querySelector(".sx-main")!.className.includes("opacity")];
  stats.on("GET /stats/cost", quick.answer);
  stats.on("GET /stats/overview", OVERVIEW);
  await press("90d");
  const steps = [];
  for (const answer of [quick, slow, old]) {
    answer.release();
    await settled();
    steps.push(ranking().length);
  }
  await tab("Runs");
  expect([waiting, steps, page()[2]]).toEqual([[["Computed 10:00", "[on 7d] [30d] [90d] [All]", "[<rotate-cw> Refresh] [<receipt> 2]", "[<x> Close stats]"], 4, false], [3, 3, 3], "Runs 10"]);
});

it("Refresh keeps the figures on screen, dimmed, and says when they were computed", async () => {
  await openStats();
  await tab("Performance");
  const slow = later(PERFORMANCE);
  stats.on("GET /stats/performance", slow.answer);
  vi.setSystemTime(new Date(2026, 11, 1, 10, 7));
  await press("Refresh");
  const state = () => [look()[1], look()[3], screen.getByRole("button", { name: "Refresh" }).className.includes("sx-spin"), document.querySelector(".sx-main")!.className.includes("opacity"), ranking().length];
  const during = state();
  slow.release();
  await settled();
  // A scrollbar less does not move the charts (#890), and no caret blinks but in a field.
  expect(document.querySelector(".sx-main")!.className).toContain("[scrollbar-gutter:stable] [caret-color:transparent] [&_input]:[caret-color:auto] [&_textarea]:[caret-color:auto]");
  expect([during, state(), reads().at(-1)]).toEqual([
    ["Computed 10:07", "[off <rotate-cw> Refresh]", true, true, 5],
    ["Computed 10:07", "[<rotate-cw> Refresh]", false, false, 5],
    "performance?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&refresh=true&completed_only=true",
  ]);
});

it("a tab says it loads until its figures arrive", async () => {
  const slow = [later(OVERVIEW), later(COST), later(PERFORMANCE)];
  await openStats({}, {}, { "GET /stats/overview": slow[0].answer, "GET /stats/cost": slow[1].answer, "GET /stats/performance": slow[2].answer });
  const loading = () => look().filter((line) => line.startsWith("Loading"));
  const said: Record<string, unknown> = {};
  for (const name of ["Runs", "Sessions", "Triggers", "Cost", "Performance"]) {
    await tab(name);
    said[name] = loading();
  }
  for (const { release } of slow) release();
  await settled();
  const [plain, cost, performance] = [["Loading…"], ["Loading cost…"], ["Loading performance…"]];
  expect([said, loading()]).toEqual([{ Runs: plain, Sessions: plain, Triggers: plain, Cost: cost, Performance: performance }, []]);
});

it("a request that fails says so in the page of its tab alone, until one succeeds", async () => {
  const broken = new Status(500, { error: "the journal is locked" });
  await openStats({ overview: broken, cost: broken, performance: broken });
  const said: Record<string, unknown> = {};
  for (const name of ["Runs", "Sessions", "Triggers", "Cost", "Performance"]) {
    await tab(name);
    said[name] = [look()[1], page(), screen.getAllByRole("alert").map((el) => el.textContent)];
  }
  stats.state.performance = PERFORMANCE;
  await press("Refresh");
  said["Performance, refreshed"] = [look()[1], page().slice(0, 2), screen.queryAllByRole("alert").length];
  await tab("Cost");
  said["Cost, refreshed"] = page();
  expect(said).toEqual({
    "Runs": ["[7d] [on 30d] [90d] [All]", ["[completed runs only]", "Cohort: runs started in the period", "the journal is locked"], ["the journal is locked"]],
    "Sessions": ["[7d] [on 30d] [90d] [All]", ["[completed runs only]", "Cohort: runs started in the period", "the journal is locked"], ["the journal is locked"]],
    "Triggers": ["[7d] [on 30d] [90d] [All]", ["[completed runs only]", "Cohort: runs started in the period · trigger fires are not filtered by run status", "the journal is locked"], ["the journal is locked"]],
    "Cost": ["[7d] [on 30d] [90d] [All]", ["[completed runs only] [<git-fork>roll up child runs] <info>", "the journal is locked"], ["the journal is locked"]],
    "Performance": ["[7d] [on 30d] [90d] [All]", ["the journal is locked"], ["the journal is locked"]],
    "Performance, refreshed": ["Computed 10:00", ["[off <arrow-up> Up a level] <layers> Total [on <check>completed runs only]", "[Total] [on Active] [Waiting]"], 0],
    "Cost, refreshed": ["[completed runs only] [<git-fork>roll up child runs] <info>", "the journal is locked"],
  });
});

it("every setting is forgotten when Stats closes, but not from tab to tab", async () => {
  localStorage.setItem("pdo.stats.performance.zoom", "box");
  const kept = { ...localStorage };
  const { close, reopen } = await openStats();
  await tab("Cost");
  const bars = async () => {
    const all: Record<string, string[]> = {};
    for (const name of ["Cost", "Performance", "Runs"]) {
      await tab(name);
      all[name] = [look()[2], ...page().filter((l) => /\[(on |off )?(<|Total|completed|{)/.test(l) || /{/.test(l)).slice(0, 9)];
    }
    return all;
  };
  const first = await bars();
  await press("7d");
  await toggle("completed runs only");
  await tab("Cost");
  await choose("Cost grouping", "By project");
  await toggle("roll up child runs");
  await tab("Performance");
  fireEvent.click(screen.getByRole("radio", { name: "Waiting" }));
  fireEvent.click(screen.getByRole("radio", { name: "Box" }));
  fireEvent.click(screen.getByRole("switch", { name: "Independent scales" }));
  await toggle("completed runs only");
  await settled();
  const changed = await bars();
  await close();
  expect(document.querySelector("[data-testid=stats-modal]")).toBeNull();
  await reopen();
  const again = await bars();
  expect(again).toEqual(first);
  expect(changed).toEqual({
    "Cost": [
      "[on 7d] [30d] [90d] [All]",
      "[off <arrow-up> Up a level] <layers> Total [completed runs only] [on <check>roll up child runs] <info>",
      "Ranked by cost {Cost grouping: By pipeline | (By project) | By model}",
      "[on Total]",
      "[Name] [Total <arrow-down>] [claude] [pi] [opencode]",
    ],
    "Performance": [
      "[on 7d] [30d] [90d] [All]",
      "[off <arrow-up> Up a level] <layers> Total [completed runs only]",
      "[Total] [Active] [on Waiting]",
      "<info> [on <check>interactive1] [on <check>orchestrator1] [on <check>standard2]",
      "[<icon> Full] [<icon> Fenced] [on <icon> Box]",
      "[ Independent scales] [<x> Reset filters]",
      "{Performance grouping: (By pipeline) | By model} {Performance sort: (By context) | By waiting | By steering}",
      "[on Total]",
    ],
    "Runs": ["[on 7d] [30d] [90d] [All]", "[on <check>completed runs only]"],
  });
  expect({ ...localStorage }).toEqual(kept);
});

const report = (over = {}) => ({ ok: true, source: "https://prices.example/table.json", fetched_at: "2026-12-01T09:59:00Z", rows: 312, added: ["gpt-x"], updated: ["claude-opus-5"], unchanged: 310, rejected: ["free-model: no price"], shadowed_by_manual: ["gpt-5.2"], ...over });

it("the prices are beside the costs: what each model costs, what has none, and a sync of the table", async () => {
  await openStats();
  await tab("Cost");
  const trigger = () => screen.getByRole("button", { name: "Pricing details" });
  const at_ = () => [trigger().getAttribute("aria-expanded"), trigger().getAttribute("aria-pressed"), document.activeElement === trigger()];
  const before = at_();
  act(() => trigger().focus());
  await press("Pricing details");
  expect([before, at_(), part("stats-pricing-details", true)]).toEqual([
    ["false", "false", false],
    ["true", "true", true],
    ["Pricing details", "[Sync costs] Esc returns to Stats", "[<x> Close panel]", "gpt-x", "harness has no cost source", "claude-opus-5 fetched $5/$25 /MTok", "gpt-5.2 manual $1.25/$10 /MTok"],
  ]);
  const read = reads().length;
  const slow = later(report());
  stats.on("POST /settings/cost-prices/sync", slow.answer);
  await press("Sync costs");
  const during = part("stats-pricing-details").slice(0, 3);
  slow.release();
  await settled();
  // Only a refusal stands in a red box.
  const red = () => part("stats-pricing-details").filter((line) => document.querySelector("[data-testid=stats-pricing-details] .sx-err")?.textContent === line);
  const boxes = () => document.querySelectorAll("[data-testid=stats-pricing-details] .sx-err").length;
  expect([boxes(), red()]).toEqual([0, []]);
  const said: Record<string, unknown> = { during, synced: [part("stats-pricing-details").slice(0, 8), reads().slice(read), sent()] };
  const outcomes: Record<string, unknown> = {
    "nothing new": report({ noop: true, reason: "The source has not changed since 09:59." }),
    "nothing new, no reason": report({ noop: true, reason: null }),
    "a few rows": report({ added: [], updated: [], rejected: [], shadowed_by_manual: [], fetched_at: null, rows: 1 }),
    "refused by the source": new Status(502, { error: "prices.example did not answer" }),
  };
  for (const [name, answer] of Object.entries(outcomes)) {
    stats.on("POST /settings/cost-prices/sync", answer);
    await press("Sync costs");
    said[name] = part("stats-pricing-details").slice(2, 5);
  }
  expect([boxes(), red()]).toEqual([1, ["prices.example did not answer"]]);
  expect(said).toEqual({
    "during": ["Pricing details", "[off <loader-circle>Syncing…] Esc returns to Stats", "[<x> Close panel]"],
    "synced": [
      [
        "Pricing details",
        "[Sync costs] Esc returns to Stats",
        "[<x> Close panel]",
        "312 price row(s) from https://prices.example/table.json at 2026-12-01T09:59:00Z.",
        "Newly priced: gpt-x",
        "Price changed: claude-opus-5",
        "Kept from your models.yaml (overrides the fetched price): gpt-5.2",
        "Refused by the source: free-model: no price",
      ],
      ["overview?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day", "cost?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day"],
      ["POST /settings/cost-prices/sync"],
    ],
    "nothing new": ["[<x> Close panel]", "The source has not changed since 09:59.", "gpt-x"],
    "nothing new, no reason": ["[<x> Close panel]", "Price table already up to date.", "gpt-x"],
    "a few rows": ["[<x> Close panel]", "1 price row(s) from https://prices.example/table.json.", "gpt-x"],
    "refused by the source": ["[<x> Close panel]", "prices.example did not answer", "gpt-x"],
  });
  // Without any price, and to whoever may not sync.
  stats.state.cost = { ...COST, resolved: [], total: { ...COST.total, unpriced_models: [], missing_reasons: [] } };
  stats.state.denied = { "price_table sync": "Only an administrator syncs the prices." };
  await press("Refresh");
  await press("Close panel");
  await press("Pricing details");
  await settled();
  const calls = sent().length;
  const button = screen.getByRole("button", { name: "Sync costs" });
  fireEvent.click(button);
  await settled();
  expect([trigger().textContent, part("stats-pricing-details"), await hint(button), sent().length - calls]).toEqual([
    "",
    ["Pricing details", "[off Sync costs] Esc returns to Stats", "[<x> Close panel]", "prices.example did not answer", "No resolved prices."],
    ["Pricing details", "Only an administrator syncs the prices."],
    0,
  ]);
});

it("Escape closes the prices before Stats; they close with their tab, and give the focus back", async () => {
  const { close, reopen } = await openStats({}, { initialTab: "cost", initialPricingOpen: true });
  const open_ = () => screen.queryByTestId("stats-pricing-details") !== null;
  const trigger = () => screen.getByRole("button", { name: "Pricing details" });
  const steps: unknown[] = [["opened by a link", open_(), look()[5]]];
  const step = async (name: string, act: () => unknown) => {
    await act();
    await settled();
    steps.push([name, open_(), onClose.mock.calls.length, document.activeElement === screen.queryByRole("button", { name: "Pricing details" })]);
  };
  await step("a click beside", () => fireEvent.click(screen.getByRole("listbox")));
  await step("another period", () => press("7d"));
  await step("its cross", () => press("Close panel"));
  await step("again", () => (act(() => trigger().focus()), press("Pricing details")));
  await step("the panel takes the focus, then its cross", () => (act(() => screen.getByRole("button", { name: "Close panel" }).focus()), press("Close panel")));
  await step("again", () => press("Pricing details"));
  await step("the keyboard in the panel", async () => (act(() => screen.getByRole("button", { name: "Sync costs" }).focus()), await settle(400)));
  await step("Escape", () => key({ key: "Escape" }));
  await step("Escape once more", () => key({ key: "Escape" }));
  await settle(400);
  await step("again", () => press("Pricing details"));
  await step("its button", () => press("Pricing details"));
  await step("again", () => press("Pricing details"));
  await step("another tab", () => tab("Runs"));
  await step("back", () => tab("Cost"));
  await step("Escape without the prices", () => key({ key: "Escape" }, document.body));
  await step("the cross of Stats", () => press("Close stats"));
  await close();
  await reopen({ initialTab: "runs", initialPricingOpen: true });
  steps.push(["opened elsewhere", open_(), look()[4]]);
  expect(steps).toEqual([
    ["opened by a link", true, "[<play> Runs] [<cpu> Sessions] [<timer> Triggers] [on <coins> Cost] [<gauge> Performance]"],
    ["a click beside", true, 0, false],
    ["another period", true, 0, false],
    ["its cross", false, 0, false],
    ["again", true, 0, true],
    ["the panel takes the focus, then its cross", false, 0, true],
    ["again", true, 0, true],
    ["the keyboard in the panel", true, 0, false],
    ["Escape", false, 0, true],
    ["Escape once more", false, 1, true],
    ["again", true, 1, true],
    ["its button", false, 1, true],
    ["again", true, 1, true],
    ["another tab", false, 1, false],
    ["back", false, 1, false],
    ["Escape without the prices", false, 2, false],
    ["the cross of Stats", false, 3, false],
    ["opened elsewhere", false, "[<x> Close stats]"],
  ]);
  // A hint on screen takes the key first.
  await openStats({}, { initialTab: "cost" });
  onClose.mockClear();
  const cell = screen.getAllByRole("button", { name: /readable costs/ })[0];
  fireEvent.pointerEnter(cell);
  fireEvent.pointerMove(cell);
  await settle(300);
  const hints = () => screen.queryAllByRole("tooltip").length;
  const shown = hints();
  await key({ key: "Escape" }, document.body);
  await settled();
  const taken = [hints(), onClose.mock.calls.length];
  await key({ key: "Escape" }, document.body);
  expect([shown, taken, onClose.mock.calls.length]).toEqual([1, [0, 0], 1]);
});

it("« uncombined » reads the rows as they were, on every tab with Pipelines, once something is combined", async () => {
  const chip = () => screen.queryByRole("checkbox", { name: "uncombined" });
  const names = ["Sessions", "Triggers", "Cost", "Performance", "Runs"];
  const on = async () => {
    const shown = [];
    for (const name of names) {
      await tab(name);
      shown.push(chip() ? `${name}${chip()!.getAttribute("aria-checked") === "true" ? " on" : ""}` : "");
    }
    return shown.join();
  };
  await openStats();
  const none = await on();
  await openStats({ absorptions: new Status(500, { error: "down" }) });
  const unread = await on();
  const { close, reopen } = await openStats({ absorptions: [{ dimension: "pipeline", scope: "", absorbent: { key: "ship2", name: "ship" }, members: [] }] });
  const some = await on();
  await tab("Cost");
  const read = reads().length;
  const hover = chip()!.title;
  await toggle("uncombined");
  const ticked = [look()[6], screen.queryAllByTestId("stats-row-select").length, reads().slice(read)];
  const everywhere = await on();
  const all = reads().slice(read).filter((r) => r.includes("uncombined=true")).length;
  await close();
  await reopen();
  expect([none, unread, some, hover, ticked, everywhere, all, await on()]).toEqual([
    ",,,,",
    ",,,,",
    "Sessions,Triggers,Cost,Performance,",
    "Show the original rows, as if nothing were combined",
    [
      "2026-11-02 – 2026-12-01",
      0,
      ["overview?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day&uncombined=true", "cost?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day&uncombined=true"],
    ],
    "Sessions on,Triggers on,Cost on,Performance on,",
    3,
    "Sessions,Triggers,Cost,Performance,",
  ]);
});

const FLOW = ({ context }: { context: StatsTabContext }) => <p>{JSON.stringify(context)}</p>;
it("an extension adds its tabs after Performance: each hears the period, Refresh and the path of its link", async () => {
  const warned = vi.spyOn(console, "error").mockImplementation(() => {});
  const ext = serve([["stats/tab", "tab", "flow", "Flow"], ["stats/tab", "tab", "boom", "Boom"], ["stats/tab", "tab", "load", "Load"]], { Flow: FLOW, Boom: () => { throw new Error("boom"); }, Load: () => <p>load</p> });
  const { close } = await openStats({}, { initialExtensionTab: { key: "demo:flow", path: "a b/c" } }, { "GET /ext": ext });
  const back = () => usePipelineLinkReturn.getState().screen;
  const steps: unknown[] = [["its link", look(), reads(), back()]];
  const step = async (name: string, act: () => Promise<unknown>) => (await act(), steps.push([name, page(), back()]));
  await step("Refresh, 7 days", async () => (await press("Refresh"), press("7d")));
  await step("the same tab again", () => tab("Flow"));
  await step("a tab of PDO", () => tab("Runs"));
  await step("by its tab", () => tab("Flow"));
  await step("one that breaks", () => tab("Boom"));
  await step("another after it", () => tab("Load"));
  expect(steps).toEqual([
    [
      "its link",
      [
        "<icon>StatsFlow",
        "Computed 10:00",
        "[7d] [on 30d] [90d] [All]",
        "[<rotate-cw> Refresh]",
        "[<x> Close stats]",
        "[<play> Runs] [<cpu> Sessions] [<timer> Triggers] [<coins> Cost] [<gauge> Performance] [on <blocks> Flow] [<blocks> Boom] [<blocks> Load]",
        "2026-11-02 – 2026-12-01",
        "{\"run\":null,\"project\":null,\"location\":\"stats/tab\",\"period\":{\"preset\":\"30d\",\"from\":\"2026-11-02T00:00:00.000Z\",\"to\":\"2026-12-02T00:00:00.000Z\",\"bucket\":\"day\"},\"refresh\":0,\"path\":\"a b/c\"}",
      ],
      ["overview?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day"],
      { label: "Flow", link: "#/ext/demo/stats/tab/a%20b/c" },
    ],
    [
      "Refresh, 7 days",
      [
        "{\"run\":null,\"project\":null,\"location\":\"stats/tab\",\"period\":{\"preset\":\"7d\",\"from\":\"2026-11-25T00:00:00.000Z\",\"to\":\"2026-12-02T00:00:00.000Z\",\"bucket\":\"day\"},\"refresh\":1,\"path\":\"a b/c\"}",
      ],
      { label: "Flow", link: "#/ext/demo/stats/tab/a%20b/c" },
    ],
    [
      "the same tab again",
      [
        "{\"run\":null,\"project\":null,\"location\":\"stats/tab\",\"period\":{\"preset\":\"7d\",\"from\":\"2026-11-25T00:00:00.000Z\",\"to\":\"2026-12-02T00:00:00.000Z\",\"bucket\":\"day\"},\"refresh\":1,\"path\":\"a b/c\"}",
      ],
      { label: "Flow", link: "#/ext/demo/stats/tab/a%20b/c" },
    ],
    ["a tab of PDO", ["[completed runs only]", "Cohort: runs started in the period", "Runs 10", "Failed 3", "Failure rate 30%", "Busiest day 5", "Runs by outcome Not failed7 Failed3", "<icon>"], null],
    [
      "by its tab",
      ["{\"run\":null,\"project\":null,\"location\":\"stats/tab\",\"period\":{\"preset\":\"7d\",\"from\":\"2026-11-25T00:00:00.000Z\",\"to\":\"2026-12-02T00:00:00.000Z\",\"bucket\":\"day\"},\"refresh\":1}"],
      { label: "Flow", link: "#/ext/demo/stats/tab" },
    ],
    ["one that breaks", ["This element of the extension demo failed."], null],
    ["another after it", ["load"], null],
  ]);
  expect(warned).toHaveBeenCalled();
  await close();
  // Its extension gone, the window falls back on the Runs.
  await openStats({}, { initialExtensionTab: { key: "gone:flow", path: "" } });
  expect([look()[4], page().slice(0, 3)]).toEqual(["[<x> Close stats]", ["[completed runs only]", "Cohort: runs started in the period", "Runs 10"]]);
});
