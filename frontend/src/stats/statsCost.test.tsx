import { fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { drawing, over } from "../test/charts";
import { later } from "../test/daemon";
import { aroundEachStats, choose, COST, cost, crumbs, grow, hint, look, openRow, openStats, page, part, press, rank, ranking, reads, settled, spent, spoken, stats, table, tab, toggle } from "../test/statsWindow";

/** The Cost tab: what the Runs cost, by Pipeline, by Projet or by model, down to each model of each node. */
aroundEachStats();

const charts = () => [...document.querySelectorAll(".sx-chart")];
const open = async (held: Parameters<typeof openStats>[0] = {}) => (await openStats(held), tab("Cost"));
/** The figures over the chart: the total, then each harness; what could not be counted. */
const figures = () => page().slice(2, page().findIndex((l) => l.startsWith("Cost by harness")));

it("the total, what each harness cost, over time; each figure says how much of it could be read", async () => {
  await open();
  expect([page(true), drawing(charts()[0])]).toEqual([
    [
      "[off <arrow-up> Up a level] <layers> Total‹Total› [completed runs only]‹Count only the runs that completed› [<git-fork>roll up child runs] <info>",
      "Cohort: runs started in the period",
      "Total ~$10.10† ~$0.6615† median per Run‹~$0.6615† median per Run›",
      "claude ~$8.60 ~$0.6615 median‹~$0.6615 median›",
      "pi ~$1.50† ~$0.5000† median‹~$0.5000† median›",
      "opencode — — median‹— median›",
      "1 Run without computable cost",
      "Cost by harness claude~$8.60 pi~$1.50† opencode—",
      "<icon>",
      "Ranked by cost {Cost grouping: (By pipeline) | By project | By model}",
      "[on Total]‹Total›",
      "[‹Select ship› ship ~$7.60†]‹ship›",
      "[‹Select triage› triage ~$2.00]‹triage›",
      "[‹Select ship› ship ~$0.5000]‹ship›",
      "By pipeline 3",
      "[Name‹Name›] [Total‹Total› <arrow-down>] [claude] [pi] [opencode]",
      "ship‹ship› ~$7.60† [~$1.02† median] ~$6.10 [~$1.02 median] ~$1.50† [~$0.5000† median] — [— median]",
      "triage‹triage› ~$2.00 [~$0.4000 median] ~$2.00 [~$0.4000 median] — —",
      "ship‹ship› ~$0.5000 [~$0.2500 median] ~$0.5000 [~$0.2500 median] — —",
    ],
    ["x: 28 Nov 30 Nov", "y: 0 2 4 6 8", "claude #f0883e at 117, 51 high", "claude #f0883e at 291, 124 high", "pi hsl(242 64% 58%) at 291, 30 high"],
  ]);
  await over(charts()[0], 290);
  expect(part("stats-chart-tooltip")).toEqual(["30 Nov", "claude ~$6.10", "pi ~$1.50†"]);
  expect(spoken(screen.getByRole("table"))).toEqual([
    "~$1.02† median: 9 readable costs of 10 Runs. Lower bound; unpriced: gpt-x. harness has no cost source",
    "~$1.02 median: 6 readable costs of 6 Runs",
    "~$0.5000† median: 3 readable costs of 3 Runs. Lower bound; unpriced: gpt-x",
    "— median: 0 readable costs of 1 Run. harness has no cost source",
    "~$0.4000 median: 5 readable costs of 5 Runs",
    "~$0.4000 median: 5 readable costs of 5 Runs",
    "~$0.2500 median: 2 readable costs of 2 Runs",
    "~$0.2500 median: 2 readable costs of 2 Runs",
  ]);
  // The hover reads it too.
  expect(await hint(screen.getByText("— median", { selector: "button" }))).toEqual(["0 readable costs of 1 Run. harness has no cost source"]);
});

it("several Runs without a cost are counted as several", async () => {
  await open({ cost: { ...COST, total: { ...COST.total, unknown: 2 } } });
  expect(page().filter((line) => line.includes("computable"))).toEqual(["2 Runs without computable cost"]);
});

it("a Pipeline opens on its nodes, a node on its models; the path leads back up", async () => {
  await open();
  await rank("ship");
  expect(look(false, screen.getByTestId("stats-drilldown-detail")).find((l) => !/~/.test(l))).toEqual("ship 3");
  expect([crumbs(), figures(), ranking(), table(), drawing(charts()[0])]).toEqual([
    "[<arrow-up> Up a level] [Total] / ship",
    ["Total ~$7.60† ~$1.02† median per execution", "claude ~$6.10 ~$1.02 median", "pi ~$1.50† ~$0.5000† median", "opencode — — median", "1 execution without computable cost"],
    ["Total", "on ship ~$7.60†", "triage ~$2.00", "ship ~$0.5000"],
    [
      "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
      "[<chevron-right> Expand build models] build | ~$6.00 [~$1.50 median] | ~$6.00 [~$1.50 median] | — | —",
      "review | ~$1.50 [~$0.5000 median] | — | ~$1.50 [~$0.5000 median] | — [— median]",
      "[<chevron-right> Expand Infrastructure models] Infrastructure | ~$0.1000 [~$0.0500 median] | ~$0.1000 [~$0.0500 median] | — | —",
    ],
    ["x: 30 Nov", "y: 0 2 4 6 8", "claude #f0883e at 204, 124 high", "pi hsl(242 64% 58%) at 204, 30 high"],
  ]);
  await press("Expand build models");
  expect(table()).toEqual([
    "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
    "[<chevron-down> Collapse build models] build | ~$6.00 [~$1.50 median] | ~$6.00 [~$1.50 median] | — | —",
    "claude-opus-5 · high ? | ~$5.00 [~$1.67 median] | ~$5.00 [~$1.67 median] | — | —",
    "claude-opus-5 · not set | ~$1.00 [~$1.00 median] | ~$1.00 [~$1.00 median] | — | —",
    "review | ~$1.50 [~$0.5000 median] | — | ~$1.50 [~$0.5000 median] | — [— median]",
    "[<chevron-right> Expand Infrastructure models] Infrastructure | ~$0.1000 [~$0.0500 median] | ~$0.1000 [~$0.0500 median] | — | —",
  ]);
  const names = [];
  for (const el of screen.getAllByTestId(/^stats-(model|effort)-name$/)) names.push([el.textContent, await hint(el)]);
  names.push(await hint(screen.getByText("not set")));
  expect([names, spoken(screen.getAllByTestId("stats-model-effort-row")[0])]).toEqual([
    [
      ["claude-opus-5", ["claude: observed — each message in the transcript"]],
      ["high", ["claude: requested — node startup event, the source is silent"]],
      ["claude-opus-5", ["claude: observed — each message in the transcript"]],
      ["no effort requested at node startup nor observed in transcripts"],
    ],
    ["?: requested at node startup, not observed in transcripts", "~$1.67 median: 3 readable costs of 3 executions", "~$1.67 median: 3 readable costs of 3 executions"],
  ]);
  expect(spoken(screen.getAllByTestId("stats-model-effort-row")[1])).toEqual(["~$1.00 median: 1 readable cost of 1 execution", "~$1.00 median: 1 readable cost of 1 execution"]);
  await press("Expand Infrastructure models");
  const both = table().length;
  await press("Collapse build models");
  expect([both, table().length]).toEqual([7, 5]);
  await press("Up a level");
  expect([crumbs(), table().length]).toEqual(["[off <arrow-up> Up a level] Total", 4]);
});

it("by Projet: its Pipelines, then their nodes", async () => {
  await open();
  await choose("Cost grouping", "By project");
  const steps: unknown[] = [[crumbs(), ranking(), table(), screen.queryAllByRole("button", { name: /^Select/ }).length]];
  await rank("Shop");
  steps.push([crumbs(), figures()[0], table()]);
  await openRow("ship");
  steps.push([crumbs(), figures()[0], table()]);
  await press("Back to Shop");
  steps.push([crumbs(), table().length]);
  await openRow("ship");
  await press("Back to Total");
  steps.push([crumbs(), table().length]);
  expect(steps).toEqual([
    [
      "[off <arrow-up> Up a level] Total",
      ["on Total", "Shop ~$8.10†", "No project ~$2.00"],
      [
        "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
        "Shop | ~$8.10† [~$0.8250† median] | ~$6.60 [~$0.8250 median] | ~$1.50† [~$0.5000† median] | —",
        "No project | ~$2.00 [~$0.4000 median] | ~$2.00 [~$0.4000 median] | — | —",
      ],
      0,
    ],
    [
      "[<arrow-up> Up a level] [Total] / Shop",
      "Total ~$8.10† ~$0.8250† median per Run",
      [
        "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
        "[ship] | ~$7.60† [~$1.02† median] | ~$6.10 [~$1.02 median] | ~$1.50† [~$0.5000† median] | — [— median]",
        "[ship] | ~$0.5000 [~$0.2500 median] | ~$0.5000 [~$0.2500 median] | — | —",
      ],
    ],
    [
      "[<arrow-up> Up a level] [Total] / [Shop] / ship",
      "Total ~$7.60† ~$1.02† median per execution",
      [
        "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
        "[<chevron-right> Expand build models] build | ~$6.00 [~$1.50 median] | ~$6.00 [~$1.50 median] | — | —",
        "review | ~$1.50 [~$0.5000 median] | — | ~$1.50 [~$0.5000 median] | — [— median]",
        "[<chevron-right> Expand Infrastructure models] Infrastructure | ~$0.1000 [~$0.0500 median] | ~$0.1000 [~$0.0500 median] | — | —",
      ],
    ],
    ["[<arrow-up> Up a level] [Total] / Shop", 3],
    ["[off <arrow-up> Up a level] Total", 3],
  ]);
});

it("by model: its efforts, their Pipelines, their nodes, all counted by execution; where each value was read", async () => {
  await open();
  await choose("Cost grouping", "By model");
  expect([page(true), spoken("stats-drilldown-navigation")]).toEqual([
    [
      "[off <arrow-up> Up a level] <layers> Total‹Total› [completed runs only]‹Count only the runs that completed›",
      "Cohort: runs started in the period",
      "Total ~$10.10† ~$0.6615† median per execution‹~$0.6615† median per execution›",
      "claude ~$8.60 ~$0.6615 median‹~$0.6615 median›",
      "pi ~$1.50† ~$0.5000† median‹~$0.5000† median›",
      "opencode — — median‹— median›",
      "1 execution without computable cost",
      "Cost by harness claude~$8.60 pi~$1.50† opencode—",
      "<icon>",
      "Ranked by cost <info> {Cost grouping: By pipeline | By project | (By model)}",
      "[on Total]‹Total›",
      "[‹Select claude-opus-5› claude-opus-5 ~$8.10]‹claude-opus-5›",
      "[‹Select gpt-5.2› gpt-5.2 ~$1.50]‹gpt-5.2›",
      "By model 2",
      "[Name‹Name›] [Total‹Total› <arrow-down>] [claude] [pi]",
      "[claude-opus-5]‹claude-opus-5› ~$8.10 [~$0.7364 median] ~$8.10 [~$0.7364 median] —",
      "[gpt-5.2 ?]‹gpt-5.2› ~$1.50 [~$0.5000 median] — ~$1.50 [~$0.5000 median]",
    ],
    [
      "(mark): Model ids verbatim, one row per id — the same id run through two harnesses is one row, one column per harness. Hover a model or an effort for where the value was read and its provider. opencode has no cost source and is not on this axis.",
      "By pipelineBy projectBy model: Cost grouping",
      "Totalclaude-opus-5~$8.10gpt-5.2~$1.50: Spenders",
    ],
  ]);
  const said = [];
  for (const el of screen.getAllByTestId("stats-model-name")) said.push([el.textContent, await hint(el)]);
  const mark = screen.getByTestId("stats-provenance-model");
  said.push([mark.textContent, mark.getAttribute("aria-label"), await hint(mark)]);
  expect(said).toEqual([
    ["claude-opus-5", ["claude: observed — each message in the transcript"]],
    ["gpt-5.2", ["pi: requested — node startup event, the source is silent · via openrouter"]],
    ["?", "requested at node startup, not observed in transcripts", ["requested at node startup, not observed in transcripts"]],
  ]);
  await rank("claude-opus-5");
  const steps: unknown[] = [[crumbs(), figures(), table()]];
  const efforts = [];
  for (const el of screen.getAllByTestId("stats-effort-name")) efforts.push([el.textContent, await hint(el)]);
  steps.push(efforts, await hint(screen.getByText("not set")));
  await openRow("not set");
  steps.push([crumbs(), figures()[0], table()]);
  await openRow("ship");
  steps.push([crumbs(), figures()[0], table()]);
  await press("Back to not set");
  steps.push([crumbs(), table().length]);
  await press("Back to claude-opus-5");
  steps.push([crumbs(), table().length]);
  await openRow("high");
  await openRow("ship");
  await press("Up a level");
  steps.push([crumbs(), table().length]);
  await press("Back to Total");
  steps.push([crumbs(), table().length]);
  await openRow("gpt-5.2");
  steps.push(crumbs());
  await choose("Cost grouping", "By pipeline");
  steps.push([crumbs(), table().length]);
  expect(steps).toEqual([
    [
      "[<arrow-up> Up a level] [Total] / claude-opus-5",
      ["Total ~$8.10 ~$0.7364 median per execution", "claude ~$8.10 ~$0.7364 median"],
      [
        "[Name] | [Total <arrow-down>] | [claude] | [pi]",
        "[high ?] | ~$5.00 [~$1.67 median] | ~$5.00 [~$1.67 median] | —",
        "[low] | ~$2.00 [~$0.4000 median] | ~$2.00 [~$0.4000 median] | —",
        "[not set] | ~$1.10 [~$0.3667 median] | ~$1.10 [~$0.3667 median] | —",
      ],
    ],
    [["high", ["claude: requested — node startup event, the source is silent"]], ["low", ["claude: observed — harness source"]]],
    ["no effort requested at node startup nor observed in transcripts"],
    [
      "[<arrow-up> Up a level] [Total] / [claude-opus-5] / not set",
      "Total ~$1.10 ~$0.3667 median per execution",
      ["[Name] | [Total <arrow-down>] | [claude] | [pi]", "[ship] | ~$1.10 [~$0.3667 median] | ~$1.10 [~$0.3667 median] | —"],
    ],
    [
      "[<arrow-up> Up a level] [Total] / [claude-opus-5] / [not set] / ship",
      "Total ~$1.10 ~$0.3667 median per execution",
      ["[Name] | [Total <arrow-down>] | [claude] | [pi]", "Infrastructure | ~$0.1000 [~$0.0500 median] | ~$0.1000 [~$0.0500 median] | —"],
    ],
    ["[<arrow-up> Up a level] [Total] / [claude-opus-5] / not set", 2],
    ["[<arrow-up> Up a level] [Total] / claude-opus-5", 4],
    ["[<arrow-up> Up a level] [Total] / [claude-opus-5] / high", 2],
    ["[off <arrow-up> Up a level] Total", 3],
    "[<arrow-up> Up a level] [Total] / gpt-5.2",
    ["[off <arrow-up> Up a level] Total", 4],
  ]);
});

it("the table sorts by any column; what has no cost stays last; the largest share is marked", async () => {
  await open();
  const rows = () => [...document.querySelectorAll("tbody tr")].map((row) => `${row.querySelector("td")!.textContent}${row.querySelector("[data-top]") ? " <-" : ""}${[...row.querySelectorAll<HTMLElement>(".sx-inbar")].map((bar) => ` ${Math.round(parseFloat(bar.style.width))} %`)}`);
  const steps: unknown[] = [rows()];
  for (const column of ["Name", "Name", "pi", "pi", "claude", "Total"]) {
    fireEvent.click(within(screen.getByRole("table")).getByRole("button", { name: column }));
    await settled();
    steps.push([column, rows(), [...document.querySelectorAll("th")].findIndex((th) => th.hasAttribute("aria-sort")), document.querySelector("th[aria-sort]")!.getAttribute("aria-sort")]);
  }
  expect(steps).toEqual([
    ["ship <- 100 %", "triage 26 %", "ship 7 %"],
    ["Name", ["ship <- 100 %", "ship 7 %", "triage 26 %"], 0, "ascending"],
    ["Name", ["triage 26 %", "ship <- 100 %", "ship 7 %"], 0, "descending"],
    ["pi", ["ship <- 100 %", "triage 26 %", "ship 7 %"], 3, "descending"],
    ["pi", ["ship <- 100 %", "triage 26 %", "ship 7 %"], 3, "ascending"],
    ["claude", ["ship <- 100 %", "triage 26 %", "ship 7 %"], 2, "descending"],
    ["Total", ["ship <- 100 %", "triage 26 %", "ship 7 %"], 1, "descending"],
  ]);
  stats.state.cost = { ...COST, by_pipeline: [spent("idle", [cost("claude", null, 2, { missing_reasons: ["no transcript"] })]), spent("free", [cost("claude", 0, 1, { estimated: false })])], by_period: [] };
  await press("Refresh");
  expect([rows(), page().slice(7)]).toEqual([
    ["free", "idle"],
    [
      "Cost by harness claude— pi— opencode—",
      "No activity in this period.",
      "Ranked by cost {Cost grouping: (By pipeline) | By project | By model}",
      "[on Total]",
      "[idle —]",
      "[free $0.0000]",
      "By pipeline 2",
      "[Name] [Total <arrow-down>] [claude] [pi] [opencode]",
      "free $0.0000 [$0.0000 median] $0.0000 [$0.0000 median] — —",
      "idle — [— median] — [— median] — —",
    ],
  ]);
});

it("the columns past the edge fade until the table is scrolled to its end", async () => {
  await open();
  const pane = document.querySelector<HTMLElement>(".sx-hscroll")!;
  const more = () => screen.getByTestId("stats-cost-scroll").dataset.more;
  const steps = [more()];
  let [width, all, left] = [300, 500, 0];
  Object.defineProperties(pane, { clientWidth: { get: () => width }, scrollWidth: { get: () => all }, scrollLeft: { get: () => left } });
  grow(pane);
  steps.push(more());
  left = 199;
  fireEvent.scroll(pane);
  steps.push(more());
  left = 150;
  fireEvent.scroll(pane);
  steps.push(more());
  width = 500;
  grow(pane);
  steps.push(more());
  all = 700;
  grow(pane.firstElementChild!);
  steps.push(more());
  expect(steps).toEqual(["false", "true", "false", "true", "false", "true"]);
});

/** A Run of « ship » launched two more, one of which launched a third. */
const rolledUp = () => {
  const [ship, triage] = COST.by_pipeline;
  const child = (id: string, usd: number) => spent(id, [cost("claude", usd, 2)], { nodes: [spent("sort", [cost("claude", usd, 2)])] });
  const own = { ...ship, id: "ship2/parent", name: "Parent run", nodes: ship.nodes };
  const depth = (n: number, pipelines: ReturnType<typeof child>[], usd: number) => ({ ...spent(`depth-${n}`, [cost("claude", usd, 2 * pipelines.length)], { name: `Depth ${n}`, runs: pipelines.length }), depth: n, pipelines });
  const children = spent("ship2/children", [cost("claude", 5, 6)], { name: "Child runs", runs: 3 });
  const roll_up = { parent: own, children, levels: 2, depths: [depth(1, [child("triage", 2), child("fix", 1)], 3), depth(2, [child("triage", 2)], 2)] };
  const root = { ...spent("ship2", [cost("claude", 11.1, 12), cost("pi", 1.5, 3)], { name: "ship", runs: 4, nodes: ship.nodes }), roll_up };
  return { ...COST, by_pipeline: [root, { ...triage, roll_up: { parent: { ...triage, id: "t/parent", name: "Parent run" }, children: { ...children, runs: 0 }, levels: 0, depths: [] } }], by_project: [{ ...COST.by_project[0], pipelines: [root] }] };
};

it("« roll up child runs » counts each child Run under the Run it came from, and opens on both sides of it", async () => {
  await open();
  const info = document.querySelector("[data-testid=stats-roll-up-info]")!;
  const before = [info.getAttribute("aria-label"), await hint(info), reads().at(-1)];
  // The cohort is told in amber only when it is not the usual one.
  const cohort = () => document.querySelector("[data-testid=stats-cohort-line]")!.className;
  const tones = [cohort()];
  // A thin line parts the two choices of the bar.
  expect([...document.querySelectorAll(".sx-filt .sx-vsep")].map((el) => [el.previousElementSibling?.textContent, el.nextElementSibling?.textContent])).toEqual([["completed runs only", "roll up child runs"]]);
  await toggle("completed runs only");
  tones.push(cohort());
  await toggle("completed runs only");
  expect(tones).toEqual(["sx-note", "sx-note sx-note--warn"]);
  stats.state.cost = rolledUp();
  await toggle("roll up child runs");
  expect([before, reads().at(-1), page().slice(0, 2), document.querySelector("[data-testid=stats-cohort-line]")!.className, ranking(), table(), spoken(screen.getByRole("table")).filter((l) => l.includes("Orchestrated"))]).toEqual([
    [
      "Child runs count under the pipeline, the project and the period of their root run. A pipeline's cost then includes everything it orchestrated, and a child pipeline keeps only the runs nobody orchestrated. Resets each time Stats opens.",
      [
        "Child runs count under the pipeline, the project and the period of their root run. A pipeline's cost then includes everything it orchestrated, and a child pipeline keeps only the runs nobody orchestrated. Resets each time Stats opens.",
      ],
      "cost?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day",
    ],
    "cost?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day&roll_up_children=true",
    [
      "[off <arrow-up> Up a level] <layers> Total [completed runs only] [on <check>roll up child runs] <info>",
      "Cohort: root runs started in the period · child runs counted under their root run · totals per pipeline and project differ from the default view",
    ],
    "sx-note sx-note--warn",
    ["on Total", "ship <git-fork>3 ~$12.60", "triage ~$2.00"],
    [
      "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
      "ship <git-fork>3 | ~$12.60 [~$0.9250 median] | ~$11.10 [~$0.9250 median] | ~$1.50 [~$0.5000 median] | —",
      "triage | ~$2.00 [~$0.4000 median] | ~$2.00 [~$0.4000 median] | — | —",
    ],
    ["3: Orchestrated 3 child runs"],
  ]);
  await rank("ship");
  const steps: unknown[] = [[crumbs(), figures()[0], table()]];
  const inTable = async (name: string) => (fireEvent.click(within(screen.getByRole("table")).getAllByRole("button", { name })[0]), settled());
  await inTable("Expand triage");
  await inTable("Expand Parent run");
  await inTable("Collapse Depth 1");
  steps.push([table(), spoken(screen.getByRole("table")).map((l) => l.split(" of ")[1])]);
  await inTable("Open Parent run");
  steps.push([crumbs(), figures()[0], table()]);
  await press("Back to ship");
  await inTable("Open Child runs");
  steps.push([crumbs(), figures()[0], table()]);
  await inTable("Open Depth 1");
  steps.push([crumbs(), figures()[0], table()]);
  await inTable("Open triage");
  steps.push([crumbs(), figures()[0], table()]);
  for (const back of ["Back to Depth 1", "Back to Child runs", "Back to ship"]) {
    await press(back);
    steps.push([crumbs(), table().length]);
  }
  // Straight to a row from where it is unfolded.
  await inTable("Open triage");
  steps.push(crumbs());
  await press("Back to ship");
  await inTable("Total");
  steps.push(table().slice(0, 2));
  await choose("Cost grouping", "By project");
  await rank("Shop");
  const listed = table();
  await openRow("ship");
  await inTable("Open Child runs");
  steps.push([crumbs(), screen.getByRole("checkbox", { name: "roll up child runs" }).getAttribute("aria-checked")]);
  await press("Back to ship");
  steps.push(crumbs());
  // It has nothing to do with the models, and is back with the Pipelines.
  await choose("Cost grouping", "By model");
  steps.push([page()[0], page()[1], reads().at(-1)]);
  await choose("Cost grouping", "By pipeline");
  steps.push([page()[0], reads().at(-1)]);
  // Off again, a Pipeline is no longer the one its child Runs came from, before its own figures are there.
  const slow = later(COST);
  const marked = [ranking()];
  stats.on("GET /stats/cost", slow.answer);
  await toggle("roll up child runs");
  marked.push(ranking());
  slow.release();
  await settled();
  expect(marked).toEqual([["on Total", "ship <git-fork>3 ~$12.60", "triage ~$2.00"], ["on Total", "ship ~$12.60", "triage ~$2.00"]]);
  expect(steps).toEqual([
    [
      "[<arrow-up> Up a level] [Total] / ship",
      "Total ~$12.60 ~$0.9250 median per Run",
      [
        "[Name] | [Total] | [claude] | [pi] | [opencode]",
        "[<chevron-right> Expand Parent run] [Parent run this run's own nodes] | ~$7.60† [~$1.02† median] | ~$6.10 [~$1.02 median] | ~$1.50† [~$0.5000† median] | — [— median]",
        "[<chevron-down> Collapse Child runs] [Child runs 3 runs · 2 levels] | ~$5.00 [~$0.8333 median] | ~$5.00 [~$0.8333 median] | — | —",
        "[<chevron-down> Collapse Depth 1] [Depth 1 2 runs] | ~$3.00 [~$0.7500 median] | ~$3.00 [~$0.7500 median] | — | —",
        "[<chevron-right> Expand triage] [triage] | ~$2.00 [~$1.00 median] | ~$2.00 [~$1.00 median] | — | —",
        "[<chevron-right> Expand fix] [fix] | ~$1.00 [~$0.5000 median] | ~$1.00 [~$0.5000 median] | — | —",
        "[<chevron-right> Expand Depth 2] [Depth 2 1 run] | ~$2.00 [~$1.00 median] | ~$2.00 [~$1.00 median] | — | —",
      ],
    ],
    [
      [
        "[Name] | [Total] | [claude] | [pi] | [opencode]",
        "[<chevron-down> Collapse Parent run] [Parent run this run's own nodes] | ~$7.60† [~$1.02† median] | ~$6.10 [~$1.02 median] | ~$1.50† [~$0.5000† median] | — [— median]",
        "review | ~$1.50 [~$0.5000 median] | — | ~$1.50 [~$0.5000 median] | — [— median]",
        "build | ~$6.00 [~$1.50 median] | ~$6.00 [~$1.50 median] | — | —",
        "Infrastructure | ~$0.1000 [~$0.0500 median] | ~$0.1000 [~$0.0500 median] | — | —",
        "[<chevron-down> Collapse Child runs] [Child runs 3 runs · 2 levels] | ~$5.00 [~$0.8333 median] | ~$5.00 [~$0.8333 median] | — | —",
        "[<chevron-right> Expand Depth 1] [Depth 1 2 runs] | ~$3.00 [~$0.7500 median] | ~$3.00 [~$0.7500 median] | — | —",
        "[<chevron-right> Expand Depth 2] [Depth 2 1 run] | ~$2.00 [~$1.00 median] | ~$2.00 [~$1.00 median] | — | —",
      ],
      [
        undefined,
        "10 Runs. Lower bound; unpriced: gpt-x. harness has no cost source",
        "6 Runs",
        "3 Runs. Lower bound; unpriced: gpt-x",
        "1 Run. harness has no cost source",
        "4 executions. harness has no cost source",
        "3 executions",
        "1 execution. harness has no cost source",
        "4 executions",
        "4 executions",
        "2 executions",
        "2 executions",
        undefined,
        "6 Runs",
        "6 Runs",
        undefined,
        "4 Runs",
        "4 Runs",
        undefined,
        "2 Runs",
        "2 Runs",
      ],
    ],
    [
      "[<arrow-up> Up a level] [Total] / [ship] / Parent run",
      "Total ~$7.60† ~$1.02† median per execution",
      [
        "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
        "[<chevron-right> Expand build models] build | ~$6.00 [~$1.50 median] | ~$6.00 [~$1.50 median] | — | —",
        "review | ~$1.50 [~$0.5000 median] | — | ~$1.50 [~$0.5000 median] | — [— median]",
        "[<chevron-right> Expand Infrastructure models] Infrastructure | ~$0.1000 [~$0.0500 median] | ~$0.1000 [~$0.0500 median] | — | —",
      ],
    ],
    [
      "[<arrow-up> Up a level] [Total] / [ship] / Child runs",
      "Total ~$5.00 ~$0.8333 median per Run",
      [
        "[Name] | [Total] | [claude] | [pi] | [opencode]",
        "[<chevron-down> Collapse Depth 1] [Depth 1 2 runs] | ~$3.00 [~$0.7500 median] | ~$3.00 [~$0.7500 median] | — | —",
        "[<chevron-right> Expand triage] [triage] | ~$2.00 [~$1.00 median] | ~$2.00 [~$1.00 median] | — | —",
        "[<chevron-right> Expand fix] [fix] | ~$1.00 [~$0.5000 median] | ~$1.00 [~$0.5000 median] | — | —",
        "[<chevron-right> Expand Depth 2] [Depth 2 1 run] | ~$2.00 [~$1.00 median] | ~$2.00 [~$1.00 median] | — | —",
      ],
    ],
    [
      "[<arrow-up> Up a level] [Total] / [ship] / [Child runs] / Depth 1",
      "Total ~$3.00 ~$0.7500 median per Run",
      [
        "[Name] | [Total] | [claude] | [pi] | [opencode]",
        "[<chevron-right> Expand triage] [triage] | ~$2.00 [~$1.00 median] | ~$2.00 [~$1.00 median] | — | —",
        "[<chevron-right> Expand fix] [fix] | ~$1.00 [~$0.5000 median] | ~$1.00 [~$0.5000 median] | — | —",
      ],
    ],
    [
      "[<arrow-up> Up a level] [Total] / [ship] / [Child runs] / [Depth 1] / triage",
      "Total ~$2.00 ~$1.00 median per execution",
      ["[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]", "sort | ~$2.00 [~$1.00 median] | ~$2.00 [~$1.00 median] | — | —"],
    ],
    ["[<arrow-up> Up a level] [Total] / [ship] / [Child runs] / Depth 1", 3],
    ["[<arrow-up> Up a level] [Total] / [ship] / Child runs", 5],
    ["[<arrow-up> Up a level] [Total] / ship", 7],
    "[<arrow-up> Up a level] [Total] / [ship] / [Child runs] / [Depth 1] / triage",
    [
      "[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]",
      "[<chevron-right> Expand Parent run] [Parent run this run's own nodes] | ~$7.60† [~$1.02† median] | ~$6.10 [~$1.02 median] | ~$1.50† [~$0.5000† median] | — [— median]",
    ],
    ["[<arrow-up> Up a level] [Total] / [Shop] / [ship] / Child runs", "true"],
    "[<arrow-up> Up a level] [Total] / [Shop] / ship",
    ["[off <arrow-up> Up a level] <layers> Total [completed runs only]", "Cohort: runs started in the period", "cost?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day"],
    ["[off <arrow-up> Up a level] <layers> Total [completed runs only] [on <check>roll up child runs] <info>", "cost?from=2026-11-02T00:00:00.000Z&to=2026-12-02T00:00:00.000Z&bucket=day&roll_up_children=true"],
  ]);
  expect(listed).toEqual(["[Name] | [Total <arrow-down>] | [claude] | [pi] | [opencode]", "[ship <git-fork>3] | ~$12.60 [~$0.9250 median] | ~$11.10 [~$0.9250 median] | ~$1.50 [~$0.5000 median] | —"]);
});

it("a Pipeline that launched one Run alone opens down to its node; one that launched none has no mark", async () => {
  const { by_pipeline: [root, other], ...rest } = rolledUp();
  const roll_up = root.roll_up!;
  const [first] = roll_up.depths;
  const alone = { ...roll_up, levels: 1, children: { ...roll_up.children, runs: 1 }, depths: [{ ...first, runs: 1, pipelines: first.pipelines.slice(0, 1) }] };
  await open({ cost: { ...rest, by_pipeline: [{ ...root, roll_up: alone }, { ...other, roll_up: undefined }] } as never });
  await toggle("roll up child runs");
  const marks = ranking();
  expect(within(screen.getByRole("listbox")).getByTestId("stats-roll-up-badge")).toHaveAccessibleName("Orchestrated 1 child run");
  await rank("ship");
  fireEvent.click(screen.getByRole("button", { name: "Expand triage" }));
  await settled();
  expect([marks, table().slice(1).map((l) => l.split(" | ")[0])]).toEqual([
    ["on Total", "ship <git-fork>1 ~$12.60", "triage ~$2.00"],
    [
      "[<chevron-right> Expand Parent run] [Parent run this run's own nodes]",
      "[<chevron-down> Collapse Child runs] [Child runs 1 run · 1 level]",
      "[<chevron-down> Collapse Depth 1] [Depth 1 1 run]",
      "[<chevron-down> Collapse triage] [triage]",
      "sort",
    ],
  ]);
});
