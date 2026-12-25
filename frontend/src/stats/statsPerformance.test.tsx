import { cleanup, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { aroundEachStats, choose, crumbs, hint, key, openRow, openStats, page, PERFORMANCE, press, rank, ranking, reads, settled, spoken, spread, stats, table, tab, toggle, took } from "../test/statsWindow";

/** The Performance tab: how much context, time and steering each node took, as distributions, medians first. */
aroundEachStats();

const open = async (held: Parameters<typeof openStats>[0] = {}) => (await openStats(held), tab("Performance"));
const radio = async (name: string) => (fireEvent.click(screen.getByRole("radio", { name })), settled());
const headline = () => page().filter((l) => / median (peak|active|duration|waiting)|^\S+( \/ \S+)* (waiting|steered)$/.test(l) || l.endsWith("steered")).slice(0, 3);
/** The plots of a row: what each draws, in percent of its axis. */
const plots = (row = 1) =>
  [...[...document.querySelectorAll(".sx-table tr")][row].querySelectorAll<HTMLElement>("[data-testid$=-boxplot]")].map((plot) => {
    const at = (el: HTMLElement) => `${Math.round(parseFloat(el.style.left))}${el.style.width ? `+${Math.round(parseFloat(el.style.width) * 10) / 10}` : ""}`;
    const name = (el: HTMLElement) => el.dataset.testid?.replace("performance-", "").replace(/^(context|duration|steering)-/, "") ?? (el.style.width ? "box" : "median");
    return `${plot.dataset.testid!.split("-")[1]} of ${Math.round(Number(plot.dataset.scaleMax))}: ${[...plot.children].map((el) => (el.textContent ? el.textContent : `${name(el as HTMLElement)} ${at(el as HTMLElement)}`)).join(", ")}`;
  });

it("reads the medians of the Runs that completed: context, active time, steering, by harness", async () => {
  await open();
  expect([page(true), spoken("stats-performance-filters"), spoken("stats-performance-card-claude"), spoken("stats-steered-card")]).toEqual([
    [
      "[off <arrow-up> Up a level] <layers> Total‹Total› [on <check>completed runs only]‹Count only the runs that completed›",
      "[Total] [on Active] [Waiting]",
      "<info> [on <check>interactive1] [on <check>orchestrator1] [on <check>standard2]",
      "[on <icon> Full] [<icon> Fenced] [<icon> Box]",
      "[on Independent scales]",
      "60k / 30k median peak context‹median peak context›",
      "6m00s / 3m00s median active duration‹median active duration›",
      "75 % / 0 % steered‹steered›",
      "claude",
      "60k median context",
      "6m00s median active duration <info>",
      "1 median steering",
      "pi",
      "30k median context",
      "3m00s median active duration <info>",
      "0 median steering",
      "Steered executions <info>",
      "claude 75 % · 3/4",
      "pi 0 % · 0/4",
      "share of successful executions with ≥ 1 steering message · steered / readable",
      "Cohort: runs started in the period · completed runs only (failed, stopped and running runs left out)",
      "Ranked by context (median)",
      "{Performance grouping: (By pipeline) | By model} {Performance sort: (By context) | By active duration | By steering}",
      "[on Total]‹Total›",
      "[‹Select ship› ship 80k]‹ship›",
      "[‹Select ship› ship 70k]‹ship›",
      "[Infrastructure 25k]‹Infrastructure›",
      "[‹Select triage› triage 15k]‹triage›",
      "By pipeline 4 Distributions per node · each row on its own axis claude pi",
      "Name [Context (peak tokens)‹Context (peak tokens)› <arrow-down>] [Active‹Active›] <info> [Steering (messages / execution)‹Steering (messages / execution)›] <info>",
      "ship‹ship›",
      "[80k median · n=4 · ⤒ 320k]",
      "[30k median · n=4 · ⤒ 320k]",
      "[6m00s median · n=4 −3m00s wait · ⤒ 24m00s]",
      "[3m00s median · n=4 · ⤒ 24m00s]",
      "[1 median · n=4 · 75 % steered · ⤒ 4]",
      "[0 median · n=4 · 0 % steered · ⤒ 4]",
      "ship‹ship›",
      "[70k median · n=4 · ⤒ 280k]",
      "[— never ran on pi]",
      "[12m00s median · n=4 · ⤒ 48m00s]",
      "[— never ran on pi]",
      "[0 median · n=4 · 0 % steered · ⤒ 1]",
      "[— never ran on pi]",
      "Infrastructure‹Infrastructure›",
      "[25k median · n=4 · ⤒ 100k]",
      "[— never ran on pi]",
      "[30m00s median · n=4 · ⤒ 120m00s]",
      "[— never ran on pi]",
      "[0 median · n=4 · 0 % steered · ⤒ 1]",
      "[— never ran on pi]",
      "triage‹triage›",
      "[15k median · n=4 · ⤒ 60k]",
      "[— never ran on pi]",
      "[2m00s median · n=4 · ⤒ 8m00s]",
      "[— never ran on pi]",
      "[0 median · n=4 · 0 % steered · ⤒ 1]",
      "[— never ran on pi]",
    ],
    [
      "Total: Level",
      "TotalActiveWaiting: Duration mode",
      "(mark): 2 executions of 14 declared at least one wait — for the others, Active = Total and Waiting = 0. A declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
    ],
    ["(mark): a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet"],
    ["(mark): derived from harness transcripts, launch prompt and runtime messages excluded"],
  ]);
  expect([plots(1), plots(3), spoken([...document.querySelectorAll(".sx-table tr")][1])]).toEqual([
    [
      "context of 320000: whisker 13+87.5, box 20+17.5, median 25",
      "context of 320000: whisker 5+32.8, box 8+6.6, median 9",
      "duration of 1440000: wallclock-ghost 30+26.3, whisker 13+87.5, box 20+17.5, median 25",
      "duration of 1440000: whisker 6+43.8, box 10+8.8, median 13",
      "steering of 4: whisker 13+87.5, box 20+17.5, median 25",
      "steering of 4: whisker 0+0, box 0+0.5, median 0",
    ],
    ["context of 100000: whisker 13+87.5, box 20+17.5, median 25", "duration of 7200000: whisker 13+87.5, box 20+17.5, median 25", "steering of 1: whisker 0+0, box 0+0.5, median 0"],
    [
      "80k median · n=4 · ⤒ 320k: ship · claude · Context. Max 320k · Q3 120k · Mean 88k · Median 80k · Q1 64k · Min 40k. 4 measured of 4 successful executions.",
      "30k median · n=4 · ⤒ 320k: ship · pi · Context. Max 120k · Q3 45k · Mean 33k · Median 30k · Q1 24k · Min 15k. 4 measured of 4 successful executions.",
      "6m00s median · n=4 −3m00s wait · ⤒ 24m00s: ship · claude · Active. Max 24m00s · Q3 9m00s · Mean 6m36s · Median 6m00s · Q1 4m48s · Min 3m00s. 4 measured of 4 successful executions. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
      "3m00s median · n=4 · ⤒ 24m00s: ship · pi · Active. Max 12m00s · Q3 4m30s · Mean 3m18s · Median 3m00s · Q1 2m24s · Min 1m30s. 4 measured of 4 successful executions. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
      "1 median · n=4 · 75 % steered · ⤒ 4: ship · claude · Steering. Max 4 · Q3 1.5 · Mean 1.1 · Median 1 · Q1 0.8 · Min 0.5. 4 measured of 4 successful executions. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
      "0 median · n=4 · 0 % steered · ⤒ 4: ship · pi · Steering. Max 0 · Q3 0 · Mean 0 · Median 0 · Q1 0 · Min 0. 4 measured of 4 successful executions. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
    ],
  ]);
});

it("a harness whose steering nobody could read shows a dash, never a zero", async () => {
  const unread = took("claude", [60_000, 6]);
  unread.steered = { ...unread.steered, readable: 0, steered: 0 } as never;
  await open({ performance: { ...PERFORMANCE, total: { harnesses: [unread, ...PERFORMANCE.total.harnesses.slice(1)] } } });
  expect(page().find((line) => line.endsWith(" steered"))).toBe("— / 0 % steered");
});

it("a Pipeline opens on its nodes, a node on its models and on its subagents", async () => {
  await open();
  await rank("ship");
  const steps: unknown[] = [[crumbs(), headline(), table()]];
  await press("Expand build models");
  await press("Expand build subagents");
  steps.push([table().map((l) => l.split(" | ")[0]), plots(4), plots(2), spoken(screen.getAllByTestId("stats-performance-model-effort-row")[0])]);
  const said = [];
  for (const el of screen.getAllByTestId(/^stats-(model|effort)-name$/)) said.push([el.textContent, await hint(el)]);
  said.push(await hint(screen.getByText("not set")));
  // A figure tells how it was measured, at its hover too.
  const [figure] = screen.getAllByRole("button", { name: /^build · claude · Context/ });
  expect(await hint(figure)).toEqual([figure.getAttribute("aria-label")]);
  steps.push(said);
  await press("Collapse build models");
  await press("Collapse build subagents");
  steps.push(table().map((l) => l.split(" | ")[0]));
  await rank("Infrastructure");
  steps.push([crumbs(), headline(), table()]);
  await press("Up a level");
  steps.push([crumbs(), table().length]);
  expect(steps).toEqual([
    [
      "[<arrow-up> Up a level] [Total] / ship",
      ["80k / 30k median peak context", "6m00s / 3m00s median active duration", "75 % / 0 % steered"],
      [
        "Name | [Context (peak tokens) <arrow-down>] | [Active] <info> | [Steering (messages / execution)] <info>",
        "[<chevron-right> Expand build models] [<chevron-right> Expand build subagents] build interactive | [90k median · n=4 · ⤒ 360k] [— never ran on pi] | [6m00s median · n=4 −4m00s wait · ⤒ 24m00s] [— never ran on pi] | [2 median · n=4 · 75 % steered · ⤒ 8] [— never ran on pi]",
        "review orchestrator | [— never ran on claude] [30k median · n=4 · ⤒ 120k] | [— never ran on claude] [3m00s median · n=4 · ⤒ 12m00s] | [— never ran on claude] [0 median · n=4 · 0 % steered · ⤒ 1]",
      ],
    ],
    [
      ["Name", "[<chevron-down> Collapse build models] [<chevron-down> Collapse build subagents] build interactive", "claude-opus-5 · high ?", "claude-opus-5 · not set", "verify", "explore", "review orchestrator"],
      ["context of 360000: whisker 6+38.9, box 9+7.8, median 11", "duration of 1440000: whisker 2+14.6, box 3+2.9, median 4", "steering of 8: whisker 0+0, box 0+0.5, median 0"],
      ["context of 360000: whisker 13+87.5, box 20+17.5, median 25", "duration of 1440000: wallclock-ghost 33+29.2, whisker 13+87.5, box 20+17.5, median 25", "steering of 8: whisker 13+87.5, box 20+17.5, median 25"],
      [
        "?: requested at node startup, not observed in transcripts",
        "90k median · n=4 · ⤒ 360k: claude-opus-5 · high · claude · Context. Max 360k · Q3 135k · Mean 99k · Median 90k · Q1 72k · Min 45k. 4 measured of 4 successful executions.",
        "— never ran on pi: claude-opus-5 · high · pi · Context. 0 measured of 0 successful executions. Missing: never ran on pi.",
        "6m00s median · n=4 −4m00s wait · ⤒ 24m00s: claude-opus-5 · high · claude · Active. Max 24m00s · Q3 9m00s · Mean 6m36s · Median 6m00s · Q1 4m48s · Min 3m00s. 4 measured of 4 successful executions. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
        "— never ran on pi: claude-opus-5 · high · pi · Active. 0 measured of 0 successful executions. Missing: never ran on pi. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
        "2 median · n=4 · 75 % steered · ⤒ 8: claude-opus-5 · high · claude · Steering. Max 8 · Q3 3 · Mean 2.2 · Median 2 · Q1 1.6 · Min 1. 4 measured of 4 successful executions. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
        "— never ran on pi: claude-opus-5 · high · pi · Steering. 0 measured of 0 successful executions. Missing: never ran on pi. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
      ],
    ],
    [
      ["claude-opus-5", ["observed — the harness's source named the value"]],
      ["high", ["requested at node startup, not observed in transcripts"]],
      ["claude-opus-5", ["observed — the harness's source named the value"]],
      ["no effort requested at node startup nor observed in transcripts"],
    ],
    ["Name", "[<chevron-right> Expand build models] [<chevron-right> Expand build subagents] build interactive", "review orchestrator"],
    [
      "[<arrow-up> Up a level] [Total] / Infrastructure",
      ["25k median peak context", "30m00s median active duration", "0 % steered"],
      [
        "Name | [Context (peak tokens) <arrow-down>] | [Active] <info> | [Steering (messages / execution)] <info>",
        "manager | [25k median · n=4 · ⤒ 100k] [— never ran on pi] | [30m00s median · n=4 · ⤒ 120m00s] [— never ran on pi] | [0 median · n=4 · 0 % steered · ⤒ 1] [— never ran on pi]",
        "merge-resolver | [— never ran on claude] [— never ran on pi] | [— never ran on claude] [— never ran on pi] | [— never ran on claude] [— never ran on pi]",
      ],
    ],
    ["[off <arrow-up> Up a level] Total", 5],
  ]);
});

it("a model that was asked for, not observed, has its mark in the couples of a node", async () => {
  const by_pipeline = PERFORMANCE.by_pipeline.map((p) => ({ ...p, nodes: p.nodes.map((n) => ({ ...n, models: n.models?.map((m) => ({ ...m, model_provenance: "requested" as const })) })) }));
  await open({ performance: { ...PERFORMANCE, by_pipeline } });
  await rank("ship");
  await press("Expand build models");
  expect(screen.getAllByTestId("stats-performance-model-effort-row").map((el) => el.querySelector(".sx-name")!.textContent)).toEqual(["claude-opus-5?·high?", "claude-opus-5?·not set"]);
});

it("one execution that waited is counted as one", async () => {
  await open({ performance: { ...PERFORMANCE, waited_executions: 1 } });
  expect(screen.getByTestId("stats-wait-coverage").getAttribute("aria-label")).toMatch(/^1 execution of 14 declared at least one wait — /);
});

it("a node with one model and one subagent opens on them just as well", async () => {
  const by_pipeline = PERFORMANCE.by_pipeline.map((p) => ({ ...p, nodes: p.nodes.map((n) => ({ ...n, models: n.models?.slice(0, 1), subagents: n.subagents.slice(0, 1) })) }));
  await open({ performance: { ...PERFORMANCE, by_pipeline } });
  await rank("ship");
  await press("Expand build models");
  await press("Expand build subagents");
  expect(table().slice(1).map((l) => l.split(" | ")[0])).toEqual([
    "[<chevron-down> Collapse build models] [<chevron-down> Collapse build subagents] build interactive",
    "claude-opus-5 · high ?",
    "explore",
    "review orchestrator",
  ]);
});

it("by model: its efforts, their Pipelines, their nodes", async () => {
  await open();
  await choose("Performance grouping", "By model");
  const steps: unknown[] = [[crumbs(), headline(), ranking(), table().map((l) => l.split(" | ")[0]), spoken(document.querySelector(".sx-aside")!)]];
  for (const el of screen.getAllByTestId("stats-model-name")) steps.push([el.textContent, await hint(el)]);
  await openRow("claude-opus-5");
  steps.push([crumbs(), headline(), table().map((l) => l.split(" | ")[0]), await hint(screen.getByTestId("stats-effort-name")), await hint(screen.getByText("not set"))]);
  await openRow("high");
  steps.push([crumbs(), headline(), table().map((l) => l.split(" | ")[0])]);
  await openRow("ship");
  steps.push([crumbs(), headline(), table().map((l) => l.split(" | ")[0])]);
  for (const back of ["Back to high", "Back to claude-opus-5", "Back to Total"]) {
    await press(back);
    steps.push([crumbs(), table().length]);
  }
  await rank("gpt-5.2");
  steps.push([crumbs(), headline()]);
  await choose("Performance grouping", "By pipeline");
  steps.push([crumbs(), ranking()]);
  // Each axis opens on its total, whatever was open on it before.
  await rank("ship");
  await choose("Performance grouping", "By model");
  const there = crumbs();
  await choose("Performance grouping", "By pipeline");
  expect([there, crumbs()]).toEqual(["[off <arrow-up> Up a level] Total", "[off <arrow-up> Up a level] Total"]);
  expect(steps).toEqual([
    [
      "[off <arrow-up> Up a level] Total",
      ["60k / 30k median peak context", "6m00s / 3m00s median active duration", "75 % / 0 % steered"],
      ["on Total", "claude-opus-5 60k", "gpt-5.2 30k"],
      ["Name", "[claude-opus-5]", "[gpt-5.2 ?]"],
      [
        "(mark): Model ids verbatim, one row per id — the same id run through two harnesses is one row, one column per harness. Hover a model or an effort for where the value was read.",
        "By pipelineBy model: Performance grouping",
        "By contextBy active durationBy steering: Performance sort",
        "Totalclaude-opus-560kgpt-5.230k: Performance groups",
      ],
    ],
    ["claude-opus-5", ["observed — the harness's source named the value"]],
    ["gpt-5.2", ["requested at node startup, not observed in transcripts"]],
    [
      "[<arrow-up> Up a level] [Total] / claude-opus-5",
      ["60k median peak context", "6m00s median active duration", "75 % steered"],
      ["Name", "[high ?]", "[not set]"],
      ["partly requested at node startup, not observed in every transcript"],
      ["no effort requested at node startup nor observed in transcripts"],
    ],
    ["[<arrow-up> Up a level] [Total] / [claude-opus-5] / high", ["90k median peak context", "6m00s median active duration", "75 % steered"], ["Name", "[ship]"]],
    ["[<arrow-up> Up a level] [Total] / [claude-opus-5] / [high] / ship", ["90k median peak context", "6m00s median active duration", "75 % steered"], ["Name", "build interactive"]],
    ["[<arrow-up> Up a level] [Total] / [claude-opus-5] / high", 2],
    ["[<arrow-up> Up a level] [Total] / claude-opus-5", 3],
    ["[off <arrow-up> Up a level] Total", 3],
    ["[<arrow-up> Up a level] [Total] / gpt-5.2", ["30k median peak context", "3m00s median active duration", "0 % steered"]],
    ["[off <arrow-up> Up a level] Total", ["on Total", "ship 80k", "ship 70k", "Infrastructure 25k", "triage 15k"]],
  ]);
});

it("the time is read three ways, without asking again: all of it, without the declared waits, or the waits alone", async () => {
  await open();
  const read = reads().length;
  const [steps, waits]: [Record<string, unknown>, unknown[]] = [{}, []];
  for (const mode of ["Total", "Waiting", "Active"]) {
    await radio(mode);
    waits.push(page().slice(2, 3));
    steps[mode] = [headline(), page().find((l) => l.startsWith("Ranked by")), table()[0], table()[1], plots(1)[2], spoken("stats-performance-filters").slice(0, 2), spoken("stats-performance-card-claude"), spoken([...document.querySelectorAll(".sx-table tr")][1])[2]];
  }
  expect(steps).toEqual({
    "Total": [
      ["60k / 30k median peak context", "8m00s / 3m00s median duration", "75 % / 0 % steered"],
      "Ranked by context (median)",
      "Name | [Context (peak tokens) <arrow-down>] | [Duration] | [Steering (messages / execution)] <info>",
      "ship | [80k median · n=4 · ⤒ 320k] [30k median · n=4 · ⤒ 320k] | [9m00s median · n=4 · ⤒ 36m00s] [3m00s median · n=4 · ⤒ 36m00s] | [1 median · n=4 · 75 % steered · ⤒ 4] [0 median · n=4 · 0 % steered · ⤒ 4]",
      "duration of 2160000: whisker 13+87.5, box 20+17.5, median 25",
      ["Total: Level", "TotalActiveWaiting: Duration mode"],
      [],
      "9m00s median · n=4 · ⤒ 36m00s: ship · claude · Duration. Max 36m00s · Q3 13m30s · Mean 9m54s · Median 9m00s · Q1 7m12s · Min 4m30s. 4 measured of 4 successful executions.",
    ],
    "Waiting": [
      ["60k / 30k median peak context", "2m00s / 0s median waiting", "75 % / 0 % steered"],
      "Ranked by context (median)",
      "Name | [Context (peak tokens) <arrow-down>] | [Waiting] <info> | [Steering (messages / execution)] <info>",
      "ship | [80k median · n=4 · ⤒ 320k] [30k median · n=4 · ⤒ 320k] | [3m00s median · n=4 · ⤒ 12m00s] [0s median · n=4 · ⤒ 12m00s] | [1 median · n=4 · 75 % steered · ⤒ 4] [0 median · n=4 · 0 % steered · ⤒ 4]",
      "duration of 720000: whisker 13+87.5, box 20+17.5, median 25",
      ["Total: Level", "TotalActiveWaiting: Duration mode"],
      ["(mark): a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet"],
      "3m00s median · n=4 · ⤒ 12m00s: ship · claude · Waiting. Max 12m00s · Q3 4m30s · Mean 3m18s · Median 3m00s · Q1 2m24s · Min 1m30s. 4 measured of 4 successful executions. Waiting: the declared waits alone — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
    ],
    "Active": [
      ["60k / 30k median peak context", "6m00s / 3m00s median active duration", "75 % / 0 % steered"],
      "Ranked by context (median)",
      "Name | [Context (peak tokens) <arrow-down>] | [Active] <info> | [Steering (messages / execution)] <info>",
      "ship | [80k median · n=4 · ⤒ 320k] [30k median · n=4 · ⤒ 320k] | [6m00s median · n=4 −3m00s wait · ⤒ 24m00s] [3m00s median · n=4 · ⤒ 24m00s] | [1 median · n=4 · 75 % steered · ⤒ 4] [0 median · n=4 · 0 % steered · ⤒ 4]",
      "duration of 1440000: wallclock-ghost 30+26.3, whisker 13+87.5, box 20+17.5, median 25",
      ["Total: Level", "TotalActiveWaiting: Duration mode"],
      ["(mark): a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet"],
      "6m00s median · n=4 −3m00s wait · ⤒ 24m00s: ship · claude · Active. Max 24m00s · Q3 9m00s · Mean 6m36s · Median 6m00s · Q1 4m48s · Min 3m00s. 4 measured of 4 successful executions. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
    ],
  });
  expect(waits).toEqual([
    ["[on <check>interactive1] [on <check>orchestrator1] [on <check>standard2]"],
    ["<info> [on <check>interactive1] [on <check>orchestrator1] [on <check>standard2]"],
    ["<info> [on <check>interactive1] [on <check>orchestrator1] [on <check>standard2]"],
  ]);
  expect(reads().length).toBe(read);
  // The arrows go round the three, the focus with them.
  const group = screen.getByRole("radiogroup", { name: "Duration mode" });
  const walk = [];
  for (const k of ["ArrowRight", "ArrowRight", "ArrowLeft", "ArrowLeft", "x"]) {
    await key({ key: k }, group);
    await settled();
    walk.push([k, within(group).getAllByRole("radio").map((el) => `${el.textContent}${el.getAttribute("aria-checked") === "true" ? " on" : ""}${el.tabIndex === 0 ? " 0" : ""}`).join(), document.activeElement?.textContent]);
  }
  expect(walk).toEqual([
    ["ArrowRight", "Total,Active,Waiting on 0", "Waiting"],
    ["ArrowRight", "Total on 0,Active,Waiting", "Total"],
    ["ArrowLeft", "Total,Active,Waiting on 0", "Waiting"],
    ["ArrowLeft", "Total,Active on 0,Waiting", "Active"],
    ["x", "Total,Active on 0,Waiting", "Active"],
  ]);
});

it("the ranking and the table sort by the median of what is chosen, on either side", async () => {
  await open();
  const names = () => [page().find((l) => l.startsWith("Ranked by")), ranking(), table().slice(1).map((l) => l.split(" | ")[0]), [...document.querySelectorAll("th")].findIndex((th) => th.getAttribute("aria-sort") === "descending")];
  const steps: unknown[] = [];
  await choose("Performance sort", "By active duration");
  steps.push(names());
  await radio("Total");
  steps.push(names());
  await choose("Performance sort", "By steering");
  steps.push(names());
  for (const column of [/^Context/, "Duration", /^Steering/]) {
    fireEvent.click(within(screen.getByRole("table")).getByRole("button", { name: column }));
    await settled();
    steps.push(names());
  }
  expect(steps).toEqual([
    ["Ranked by active duration (median)", ["on Total", "Infrastructure 30m00s", "ship 12m00s", "ship 6m00s", "triage 2m00s"], ["Infrastructure", "ship", "ship", "triage"], 2],
    ["Ranked by duration (median)", ["on Total", "Infrastructure 30m00s", "ship 12m00s", "ship 9m00s", "triage 2m00s"], ["Infrastructure", "ship", "ship", "triage"], 2],
    ["Ranked by steering (median)", ["on Total", "ship 1", "Infrastructure 0", "ship 0", "triage 0"], ["ship", "Infrastructure", "ship", "triage"], 3],
    ["Ranked by context (median)", ["on Total", "ship 80k", "ship 70k", "Infrastructure 25k", "triage 15k"], ["ship", "ship", "Infrastructure", "triage"], 1],
    ["Ranked by duration (median)", ["on Total", "Infrastructure 30m00s", "ship 12m00s", "ship 9m00s", "triage 2m00s"], ["Infrastructure", "ship", "ship", "triage"], 2],
    ["Ranked by steering (median)", ["on Total", "ship 1", "Infrastructure 0", "ship 0", "triage 0"], ["ship", "Infrastructure", "ship", "triage"], 3],
  ]);
});

it("one very long Run does not move its Pipeline up: the mean only parts two equal medians", async () => {
  const context = (median: number, mean: number) => {
    const read = spread([1, median / 2, median, median * 2, 900_000]);
    return { harnesses: [took("claude", [median, 1], { context: { ...read, stats: { ...read.stats!, mean } } })] };
  };
  const rows: [string, number, number][] = [["even", 20_000, 21_000], ["one long", 10_000, 300_000], ["heavier", 20_000, 40_000], ["a small one", 5_000, 6_000]];
  await open({ performance: { ...PERFORMANCE, infrastructure: [], infrastructure_total: { harnesses: [] }, by_pipeline: rows.map(([id, median, mean]) => ({ ...PERFORMANCE.by_pipeline[2], id, name: id, ...context(median, mean) })) } });
  expect(ranking()).toEqual(["on Total", "heavier 20k", "even 20k", "one long 10k", "a small one 5k", "Infrastructure —"]);
});

it("the plots zoom from the whole range to the box, on an axis of their own or a shared one", async () => {
  await open();
  const steps: Record<string, unknown> = {};
  const caption = () => screen.getByTestId("stats-performance-toolbar").textContent;
  for (const axis of ["independent", "shared"]) {
    for (const zoom of ["Full", "Fenced", "Box"]) {
      await radio(zoom);
      steps[`${axis}, ${zoom}`] = [caption(), plots(1), plots(4)[0], table()[4], spoken([...document.querySelectorAll(".sx-table tr")][1])[0]];
    }
    fireEvent.click(screen.getByRole("switch", { name: "Independent scales" }));
    await settled();
  }
  expect(steps).toEqual({
    "independent, Full": [
      "Distributions per node · each row on its own axis",
      [
        "context of 320000: whisker 13+87.5, box 20+17.5, median 25",
        "context of 320000: whisker 5+32.8, box 8+6.6, median 9",
        "duration of 1440000: wallclock-ghost 30+26.3, whisker 13+87.5, box 20+17.5, median 25",
        "duration of 1440000: whisker 6+43.8, box 10+8.8, median 13",
        "steering of 4: whisker 13+87.5, box 20+17.5, median 25",
        "steering of 4: whisker 0+0, box 0+0.5, median 0",
      ],
      "context of 60000: whisker 13+87.5, box 20+17.5, median 25",
      "triage | [15k median · n=4 · ⤒ 60k] [— never ran on pi] | [2m00s median · n=4 · ⤒ 8m00s] [— never ran on pi] | [0 median · n=4 · 0 % steered · ⤒ 1] [— never ran on pi]",
      "80k median · n=4 · ⤒ 320k: ship · claude · Context. Max 320k · Q3 120k · Mean 88k · Median 80k · Q1 64k · Min 40k. 4 measured of 4 successful executions.",
    ],
    "independent, Fenced": [
      "Distributions per node · each row on its own axis",
      [
        "context of 220000: whisker 24+76.4, box 29+25.5, median 36, ‹, ›",
        "context of 220000: whisker 9+28.6, box 11+9.5, median 14, ‹, ›",
        "duration of 990000: wallclock-ghost 44+38.2, whisker 24+76.4, box 29+25.5, median 36, ‹, ›",
        "duration of 990000: whisker 12+38.2, box 15+12.7, median 18, ‹, ›",
        "steering of 3: whisker 24+76.4, box 29+25.5, median 36, ‹, ›",
        "steering of 3: whisker 0+0, box 0+0.5, median 0",
      ],
      "context of 41250: whisker 24+76.4, box 29+25.5, median 36, ‹, ›",
      "triage | ‹ › [15k median · n=4 · ⤒ 41k] [— never ran on pi] | ‹ › [2m00s median · n=4 · ⤒ 5m30s] [— never ran on pi] | [0 median · n=4 · 0 % steered · ⤒ 1] [— never ran on pi]",
      "80k median · n=4 · ⤒ 220k: ship · claude · Context. Max 320k · Q3 120k · Mean 88k · Median 80k · Q1 64k · Min 40k · Fence high 220k · Fence low 52k. 4 measured of 4 successful executions.",
    ],
    "independent, Box": [
      "Distributions per node · each row on its own axis",
      [
        "context of 120000: box 53+46.7, median 67, ›",
        "context of 120000: box 20+17.5, median 25, ›",
        "duration of 540000: wallclock-ghost 80+20, box 53+46.7, median 67, ›",
        "duration of 540000: box 27+23.3, median 33, ›",
        "steering of 2: box 53+46.7, median 67, ›",
        "steering of 2: box 0+0.5, median 0",
      ],
      "context of 22500: box 53+46.7, median 67, ›",
      "triage | › [15k median · n=4 · ⤒ 23k] [— never ran on pi] | › [2m00s median · n=4 · ⤒ 3m00s] [— never ran on pi] | [0 median · n=4 · 0 % steered · ⤒ 1] [— never ran on pi]",
      "80k median · n=4 · ⤒ 120k: ship · claude · Context. Max 320k · Q3 120k · Mean 88k · Median 80k · Q1 64k · Min 40k. 4 measured of 4 successful executions.",
    ],
    "shared, Full": [
      "Distributions per node · shared axis per metric, capped at max",
      [
        "context of 320000: whisker 13+87.5, box 20+17.5, median 25",
        "context of 320000: whisker 5+32.8, box 8+6.6, median 9",
        "duration of 7200000: wallclock-ghost 6+5.3, whisker 3+17.5, box 4+3.5, median 5",
        "duration of 7200000: whisker 1+8.8, box 2+1.8, median 3",
        "steering of 4: whisker 13+87.5, box 20+17.5, median 25",
        "steering of 4: whisker 0+0, box 0+0.5, median 0",
      ],
      "context of 320000: whisker 2+16.4, box 4+3.3, median 5",
      "triage | [15k median · n=4] [— never ran on pi] | [2m00s median · n=4] [— never ran on pi] | [0 median · n=4 · 0 % steered] [— never ran on pi]",
      "80k median · n=4: ship · claude · Context. Max 320k · Q3 120k · Mean 88k · Median 80k · Q1 64k · Min 40k. 4 measured of 4 successful executions.",
    ],
    "shared, Fenced": [
      "Distributions per node · shared axis per metric, capped at fence high",
      [
        "context of 220000: whisker 24+76.4, box 29+25.5, median 36, ‹, ›",
        "context of 220000: whisker 9+28.6, box 11+9.5, median 14, ‹, ›",
        "duration of 4950000: wallclock-ghost 9+7.6, whisker 5+15.3, box 6+5.1, median 7, ‹, ›",
        "duration of 4950000: whisker 2+7.6, box 3+2.5, median 4, ‹, ›",
        "steering of 3: whisker 24+76.4, box 29+25.5, median 36, ‹, ›",
        "steering of 3: whisker 0+0, box 0+0.5, median 0",
      ],
      "context of 220000: whisker 4+14.3, box 5+4.8, median 7, ‹, ›",
      "triage | ‹ › [15k median · n=4] [— never ran on pi] | ‹ › [2m00s median · n=4] [— never ran on pi] | [0 median · n=4 · 0 % steered] [— never ran on pi]",
      "80k median · n=4: ship · claude · Context. Max 320k · Q3 120k · Mean 88k · Median 80k · Q1 64k · Min 40k · Fence high 220k · Fence low 52k. 4 measured of 4 successful executions.",
    ],
    "shared, Box": [
      "Distributions per node · shared axis per metric, capped at Q3",
      [
        "context of 120000: box 53+46.7, median 67, ›",
        "context of 120000: box 20+17.5, median 25, ›",
        "duration of 2700000: wallclock-ghost 16+14, box 11+9.3, median 13, ›",
        "duration of 2700000: box 5+4.7, median 7, ›",
        "steering of 2: box 53+46.7, median 67, ›",
        "steering of 2: box 0+0.5, median 0",
      ],
      "context of 120000: box 10+8.8, median 13, ›",
      "triage | › [15k median · n=4] [— never ran on pi] | › [2m00s median · n=4] [— never ran on pi] | [0 median · n=4 · 0 % steered] [— never ran on pi]",
      "80k median · n=4: ship · claude · Context. Max 320k · Q3 120k · Mean 88k · Median 80k · Q1 64k · Min 40k. 4 measured of 4 successful executions.",
    ],
  });
  expect(await hint(screen.getByRole("radio", { name: "Fenced" }))).toEqual(["Fenced"]);
  const zooms = () => screen.getAllByRole("radio", { name: /Full|Fenced|Box/ }).findIndex((el) => el.getAttribute("aria-checked") === "true");
  const walk = [zooms()];
  for (const k of ["ArrowRight", "ArrowRight", "ArrowLeft", "x", "ArrowLeft", "ArrowLeft"]) {
    await key({ key: k }, screen.getByRole("radiogroup", { name: "Box-plot zoom" }));
    await settled();
    walk.push(zooms());
  }
  expect(walk).toEqual([2, 0, 1, 0, 0, 2, 1]);
  const chosen = [screen.getByRole("radio", { name: "Fenced" }).getAttribute("aria-checked"), document.activeElement?.getAttribute("aria-label")];
  await rank("ship");
  expect([chosen, screen.getByRole("radio", { name: "Fenced" }).getAttribute("aria-checked")]).toEqual([["true", "Fenced"], "true"]);
  // Always the same figure, which is then the end of its axis: the thin box that is left stays in its frame.
  cleanup();
  const same = took("claude", [1, 1], { context: spread([320_000, 320_000, 320_000, 320_000, 320_000]) });
  await open({ performance: { ...PERFORMANCE, infrastructure: [], infrastructure_total: { harnesses: [] }, by_pipeline: [{ ...PERFORMANCE.by_pipeline[2], harnesses: [same] }] } });
  await radio("Full");
  const drawn = [...document.querySelectorAll<HTMLElement>("[data-testid=performance-context-boxplot] > [style*=width]")].map((el) => [parseFloat(el.style.left), parseFloat(el.style.width)]);
  expect(drawn).toEqual([[100, 0], [99.5, 0.5]]);
});

it("the kinds of nodes filter the rows; a total some of whose nodes are hidden says « filtered »", async () => {
  await open();
  const chip = async (name: RegExp) => (fireEvent.click(screen.getByRole("button", { name })), settled());
  const state = () => [headline(), page().filter((l) => /^claude |^pi /.test(l)), ranking(), table().map((l) => l.replace(/ \[.*?\]/g, "")), screen.queryByRole("button", { name: "Reset filters" }) !== null];
  const steps: Record<string, unknown> = {};
  await chip(/^standard/);
  steps["no standard"] = [state(), await hint(screen.getAllByText("filtered")[0] ?? document.body)];
  await chip(/^orchestrator/);
  steps["interactive alone"] = state();
  await rank("ship");
  steps["interactive alone, in ship"] = state();
  await rank("Infrastructure");
  steps["interactive alone, the infrastructure"] = state();
  await choose("Performance grouping", "By model");
  steps["interactive alone, by model"] = state();
  await rank("claude-opus-5");
  await openRow("not set");
  await openRow("triage");
  steps["a level left empty"] = [crumbs(), page().slice(-3)];
  await press("show all kinds");
  steps["all shown again"] = [crumbs(), table().map((l) => l.split(" | ")[0])];
  await chip(/^interactive/);
  await chip(/^orchestrator/);
  await chip(/^standard/);
  steps["none"] = page();
  await press("show all kinds");
  steps["all again"] = [page().length > 20, screen.queryByRole("button", { name: "Reset filters" }) !== null];
  expect(steps).toEqual({
    "no standard": [
      [
        ["filtered median peak context", "filtered median active duration", "filtered steered"],
        ["claude filtered", "pi filtered"],
        ["on Total", "ship 80k", "Infrastructure 25k"],
        ["Name | | <info> | <info>", "ship | | |", "Infrastructure | | |"],
        true,
      ],
      ["Filtered by node kind: totals are not recomputed from the visible nodes' six stats"],
    ],
    "interactive alone": [
      ["filtered median peak context", "filtered median active duration", "filtered steered"],
      ["claude filtered", "pi filtered"],
      ["on Total", "ship filtered", "Infrastructure 25k"],
      ["Name | | <info> | <info>", "ship | filtered | filtered | filtered", "Infrastructure | | |"],
      true,
    ],
    "interactive alone, in ship": [
      ["filtered median peak context", "filtered median active duration", "filtered steered"],
      ["claude filtered", "pi filtered"],
      ["Total", "on ship filtered", "Infrastructure 25k"],
      ["Name | | <info> | <info>", "[<chevron-right> Expand build models] build interactive | | |"],
      true,
    ],
    "interactive alone, the infrastructure": [
      ["25k median peak context", "30m00s median active duration", "0 % steered"],
      ["claude 0 % · 0/4"],
      ["Total", "ship filtered", "on Infrastructure 25k"],
      ["Name | | <info> | <info>", "manager | | |", "merge-resolver | | |"],
      true,
    ],
    "interactive alone, by model": [
      ["filtered median peak context", "filtered median active duration", "filtered steered"],
      ["claude filtered", "pi filtered"],
      ["on Total", "claude-opus-5 filtered", "gpt-5.2 filtered"],
      ["Name | | <info> | <info>", "[claude-opus-5] | filtered | filtered | filtered", "[gpt-5.2 ?] | filtered | filtered | filtered"],
      true,
    ],
    "a level left empty": [
      "[<arrow-up> Up a level] [Total] / [claude-opus-5] / [not set] / triage",
      ["[gpt-5.2 filtered]", "triage 0 Distributions per node · each row on its own axis claude pi", "No node of the selected kinds at this level. [show all kinds]"],
    ],
    "all shown again": ["[<arrow-up> Up a level] [Total] / [claude-opus-5] / [not set] / triage", ["Name", "sort"]],
    "none": [
      "[on <check>completed runs only]",
      "[Total] [on Active] [Waiting]",
      "<info> [interactive1] [orchestrator1] [standard2]",
      "[on <icon> Full] [<icon> Fenced] [<icon> Box]",
      "[on Independent scales] [<x> Reset filters]",
      "No node of the selected kinds in this period. [show all kinds]",
    ],
    "all again": [true, false],
  });
});

it("« Reset filters » is there once something is changed, and gives the tab back as it opens", async () => {
  await open();
  const reset = () => screen.queryByRole("button", { name: "Reset filters" });
  const bar = () => page().slice(0, 5);
  const first = bar();
  expect(reset()).toBeNull();
  const steps: unknown[] = [];
  for (const change of [() => toggle("completed runs only"), () => radio("Total"), () => radio("Box"), async () => (fireEvent.click(screen.getByRole("switch", { name: "Independent scales" })), settled()), async () => (fireEvent.click(screen.getByRole("button", { name: /^standard/ })), settled())]) {
    await change();
    steps.push(reset() !== null);
    await press("Reset filters");
    expect([bar(), reset()]).toEqual([first, null]);
  }
  expect(steps).toEqual([true, true, true, true, true]);
  // Neither the grouping nor the sort is a filter.
  await choose("Performance grouping", "By model");
  await choose("Performance sort", "By steering");
  expect(reset()).toBeNull();
});

it("says what is missing: nothing in the period, no model, a figure no harness gives", async () => {
  const none = { ...PERFORMANCE, by_pipeline: [], infrastructure: [], by_model: [] };
  await open({ performance: none });
  const said: Record<string, unknown> = { nothing: page() };
  stats.state.performance = { ...none, by_model: PERFORMANCE.by_model };
  await press("Refresh");
  said["models alone"] = page().slice(5, 9);
  stats.state.performance = { ...PERFORMANCE, infrastructure: [], by_model: [] };
  await press("Refresh");
  said["Pipelines alone"] = ranking();
  stats.state.performance = { ...PERFORMANCE, by_model: [] };
  await press("Refresh");
  await choose("Performance grouping", "By model");
  said["no model"] = page().slice(-1);
  const missing = took("claude", [0, 1], { context: spread("harness has no context source", 0, 3), steering: { ...spread([0, 0, 1.25, 2, 3], 2, 3, ["one transcript is gone"]) }, steered: { steered: 1, readable: 2 }, active_duration: spread([0, 0, 0, 0, 0]) });
  stats.state.performance = { ...PERFORMANCE, total: { harnesses: [missing] }, by_pipeline: [{ ...PERFORMANCE.by_pipeline[2], harnesses: [missing], nodes: [] }], infrastructure: [], infrastructure_total: { harnesses: [] }, waited_executions: 0, executions: 1 };
  await openStats({ performance: stats.state.performance });
  await tab("Performance");
  const unread = took("claude", [1, 1], { steering: spread("the transcript is gone", 0, 3), steered: { steered: 0, readable: 0 } });
  said["figures missing"] = [page().slice(5), spoken(screen.getByRole("table")), spoken("stats-performance-filters")[0], plots(1)];
  expect(said).toEqual({
    "nothing": [
      "[on <check>completed runs only]",
      "[Total] [on Active] [Waiting]",
      "<info> [on <check>interactive0] [on <check>orchestrator0] [on <check>standard0]",
      "[on <icon> Full] [<icon> Fenced] [<icon> Box]",
      "[on Independent scales]",
      "No successful executions in this period.",
    ],
    "models alone": ["60k / 30k median peak context", "6m00s / 3m00s median active duration", "75 % / 0 % steered", "claude"],
    "Pipelines alone": ["on Total", "ship 80k", "ship 70k", "Infrastructure 25k", "triage 15k"],
    "no model": ["No model observed in this period."],
    "figures missing": [
      [
        "— median peak context",
        "0s median active duration",
        "50 % steered",
        "claude",
        "— median context",
        "0s median active duration <info>",
        "1.3 median steering",
        "Steered executions <info>",
        "claude 50 % · 1/2",
        "share of successful executions with ≥ 1 steering message · steered / readable",
        "Cohort: runs started in the period · completed runs only (failed, stopped and running runs left out)",
        "Ranked by context (median)",
        "{Performance grouping: (By pipeline) | By model} {Performance sort: (By context) | By active duration | By steering}",
        "[on Total]",
        "[Infrastructure —]",
        "[triage —]",
        "By pipeline 2 Distributions per node · each row on its own axis claude pi",
        "Name [Context (peak tokens) <arrow-down>] [Active] <info> [Steering (messages / execution)] <info>",
        "Infrastructure",
        "[— never ran on claude]",
        "[— never ran on pi]",
        "[— never ran on claude]",
        "[— never ran on pi]",
        "[— never ran on claude]",
        "[— never ran on pi]",
        "triage",
        "[— harness has no context source]",
        "[— never ran on pi]",
        "[0s median · n=4 −1m00s wait · ⤒ 0s]",
        "[— never ran on pi]",
        "[1.3 median · n=2 ⚠ · 50 % steered · ⤒ 3]",
        "[— never ran on pi]",
      ],
      [
        "(mark): a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet",
        "(mark): derived from harness transcripts, launch prompt and runtime messages excluded",
        "— never ran on claude: Infrastructure · claude · Context. 0 measured of 0 successful executions. Missing: never ran on claude.",
        "— never ran on pi: Infrastructure · pi · Context. 0 measured of 0 successful executions. Missing: never ran on pi.",
        "— never ran on claude: Infrastructure · claude · Active. 0 measured of 0 successful executions. Missing: never ran on claude. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
        "— never ran on pi: Infrastructure · pi · Active. 0 measured of 0 successful executions. Missing: never ran on pi. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
        "— never ran on claude: Infrastructure · claude · Steering. 0 measured of 0 successful executions. Missing: never ran on claude. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
        "— never ran on pi: Infrastructure · pi · Steering. 0 measured of 0 successful executions. Missing: never ran on pi. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
        "— harness has no context source: triage · claude · Context. 0 measured of 3 successful executions. Missing: harness has no context source.",
        "— never ran on pi: triage · pi · Context. 0 measured of 0 successful executions. Missing: never ran on pi.",
        "0s median · n=4 −1m00s wait · ⤒ 0s: triage · claude · Active. Max 0s · Q3 0s · Mean 0s · Median 0s · Q1 0s · Min 0s. 4 measured of 4 successful executions. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
        "— never ran on pi: triage · pi · Active. 0 measured of 0 successful executions. Missing: never ran on pi. Active: wall-clock minus the declared waits — a declared wait is a node waiting for you (pdo wait-user) or a completion you have not released yet.",
        "1.3 median · n=2 ⚠ · 50 % steered · ⤒ 3: triage · claude · Steering. Max 3 · Q3 2 · Mean 1.4 · Median 1.3 · Q1 0 · Min 0. 2 measured of 3 successful executions. Missing: one transcript is gone. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
        "— never ran on pi: triage · pi · Steering. 0 measured of 0 successful executions. Missing: never ran on pi. Steering derived from harness transcripts, launch prompt and runtime messages excluded.",
      ],
      "Total: Level",
      [],
    ],
  });
  // No execution could be read for its steering: it says why, never « 0 % ».
  await openStats({ performance: { ...PERFORMANCE, total: { harnesses: [unread] } } });
  await tab("Performance");
  expect(page().filter((l) => /steer|transcript/i.test(l)).slice(0, 6)).toEqual([
    "— steered",
    "— median steering",
    "Steered executions <info>",
    "claude — the transcript is gone",
    "share of successful executions with ≥ 1 steering message · steered / readable",
    "{Performance grouping: (By pipeline) | By model} {Performance sort: (By context) | By active duration | By steering}",
  ]);
});
