import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { resetAppearance, updateAppearance } from "../hooks/useAppearance";
import { ELEMENTS_STORAGE_KEY, ELEMENT_DEFAULTS, withElement } from "../lib/appearance";
import { RUN_INFO } from "../pipeline/model/runInfoElements";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../session/model/terminalFocusIntent";
import type { RunState } from "../shared/generated/RunState";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import { daemon, effect, openEditor, pane, startEditor, stopEditor, store } from "../test/editor";
import { flow, node } from "../test/pipelineDoc";
import { clock, runOf, step as ran } from "../test/runs";
import { fakeObservers } from "../test/observers";
import { at, click, control, look, moved, press, settle, shown, why } from "../test/steps";
import { refuse } from "../test/workspaceDaemon";

/** The panel of a Run nothing is selected on: what it is, what it cost, where it comes from, its manager. */

/** The manager's terminal and the Diff have their own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session, title, status }: { session: string; title?: string; status?: string }) => `terminal ${session}, « ${title} », ${status}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);
const Diff = vi.hoisted(() => ({ default: ({ collapsed, onCollapsedChange }: { collapsed: Set<string> | null; onCollapsedChange: (next: Set<string>) => void }) => <button onClick={() => onCollapsedChange(new Set(["a.ts"]))}>{`the diff, folded: ${collapsed ? [...collapsed].join() : "as it opens"}`}</button> }));
vi.mock("../review/components/DiffTab", () => Diff);

beforeEach(() => (startEditor(), resetTerminalFocusIntent(), void (seen.length = 0)));
afterEach(() => (resetAppearance(), stopEditor()));

const seen: unknown[] = [];
const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
const doc = () => flow([node("a"), node("b")], ["a.out>b.in"], { variables: { n: { type: "int", default: 1 }, l: { type: "list", default: ["a"] }, s: { type: "string", default: "x" } }, grid_size: "L" } as object);
type Before = NonNullable<NonNullable<Parameters<typeof openEditor>[1]>["before"]>;
const drift = (over = {}) => ({ state: "available", source_branch: "main", fork: "a1b2c3d", ahead: 1, behind: 3, last_fetch_at: clock("08:00"), ...over });
const usd = (amount: number, over = {}) => ({ usd: amount, partial: false, unpriced_models: [], uncosted_harnesses: [], by_harness: [], ...over });
/** The elements of a Run's Info the reader chose, over the defaults. */
const choose = (elements: Record<string, boolean>) => (localStorage.setItem(ELEMENTS_STORAGE_KEY, JSON.stringify(elements)), resetAppearance());
async function open(run: RunState, before?: Before) {
  const page = await openEditor({}, { runs: { r1: { pipeline: doc(), prompts: {}, run: {} } }, run, before: (d) => (d.on("GET /runs/r1/source-drift", drift()), before?.(d)) });
  await settle(200);
  effect();
  return page;
}
const only = (what: RegExp) => pane()!.filter((l) => what.test(l));

it("says what a Run is: where it ran, when, on what and from where", async () => {
  const run = (over: Partial<RunState> = {}) => runOf({ a: ran("completed") }, {
    name: "Nicer greeting", harness: "claude", target_repo: "/code/shop", sandbox: "full", source_branch: "main", triggered_by: "nightly", sessions_spawned: 1200, variables: { n: 7, l: ["a"] },
    loc: { insertions: 1482, deletions: 37, files_changed: 1 }, cost: usd(1.234), ...over,
  } as Partial<RunState>);
  const page = await open(run(), (d) => d.on("GET /triggers/nightly", { id: "nightly", name: "Nightly audit" }));
  seen.push(pane(), at("stat-loc-open-diff").textContent);
  await settle(2000);
  seen.push(["two seconds later", ...effect()]);
  await page.run(run({ status: "completed", completed_at: clock("09:59") }));
  seen.push(["completed", ...effect()]);
  await page.run(run({ status: "completed", completed_at: clock("09:59"), loc: { insertions: 1, deletions: 0, files_changed: 1200 } }));
  seen.push(["more files", only(/Changes/)]);
  effect();
  await page.run(run({ status: "archived", completed_at: clock("09:59"), no_repo: true, target_repo: undefined, sandbox: "off", harness: undefined, triggered_by: undefined, loc: undefined, cost: undefined }));
  seen.push(["archived, with little to say", ...effect()]);
  expect(seen).toEqual([
    [
      "(Pipeline info) [on <info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
      "[<x> Close pipeline info]",
      "<loader-circle: Running> flow‹flow› r1‹r1›",
      "[open <chevron-down> Run]",
      "Harness‹Harness› claude‹claude›",
      "Repo‹Repo› /code/shop‹/code/shop›",
      "Sandbox‹Sandbox› full‹Docker sandbox (full)›",
      "Started‹Started› 15 min ago",
      "Last activity‹Last activity› 2 min ago",
      "Trigger‹Trigger› Nightly audit‹nightly›",
      "Source‹Source› main 1↑ 3↓‹1↑ commit on pdo/run-r1 since the fork⏎3↓ arrived on the source: main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.›‹main›",
      "Fork‹Fork› a1b2c3d fetched 2 h ago [<refresh-cw> Fetch all remotes]‹a1b2c3d›",
      "[open <chevron-down> Stats]",
      "<clock> 15m 0s‹Duration› <git-compare> [+1,482 −37]‹Changes · 1 file› <coins> ~$1.23‹~$1.23⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
      "[open <chevron-down> Pipeline]",
      "Name‹Name› flow‹flow›",
      "Prompt‹Prompt› Yes‹Prompt required›",
      "Wait started‹Wait started› No‹Wait for started nodes›",
      "Wiring grid‹Wiring grid› L",
      "[open <chevron-down> Variables 3]",
      "n‹n› int = 7‹int = 7 · default 1›",
      "l‹l› list = [a]‹list = [a]›",
      `s‹s› string = "x"‹string = "x"›`,
    ],
    "+1,482−37· 1 file",
    [
      "two seconds later",
      "in the pane",
      "- <clock> 15m 0s‹Duration› <git-compare> [+1,482 −37]‹Changes · 1 file› <coins> ~$1.23‹~$1.23⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
      "+ <clock> 15m 2s‹Duration› <git-compare> [+1,482 −37]‹Changes · 1 file› <coins> ~$1.23‹~$1.23⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
    ],
    [
      "completed",
      "in the pane",
      "- <loader-circle: Running> flow‹flow› r1‹r1›",
      "- Last activity‹Last activity› 2 min ago",
      "- <clock> 15m 2s‹Duration› <git-compare> [+1,482 −37]‹Changes · 1 file› <coins> ~$1.23‹~$1.23⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
      "+ <circle-check: Completed> flow‹flow› r1‹r1›",
      "+ Last activity‹Last activity› 1 min ago",
      "+ Ended‹Ended› 1 min ago",
      "+ <clock> 14m 0s‹Duration› <git-compare> [+1,482 −37]‹Changes · 1 file› <coins> ~$1.23‹~$1.23⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
    ],
    ["more files", [
      "<clock> 14m 0s‹Duration› <git-compare> [+1 −0]‹Changes · 1,200 files› <coins> ~$1.23‹~$1.23⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
    ]],
    [
      "archived, with little to say",
      "in the pane",
      "- (Pipeline info) [on <info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
      "- <circle-check: Completed> flow‹flow› r1‹r1›",
      "- Harness‹Harness› claude‹claude›",
      "- Repo‹Repo› /code/shop‹/code/shop›",
      "- Sandbox‹Sandbox› full‹Docker sandbox (full)›",
      "- Trigger‹Trigger› Nightly audit‹nightly›",
      "- Source‹Source› main 1↑ 3↓‹1↑ commit on pdo/run-r1 since the fork⏎3↓ arrived on the source: main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.›‹main›",
      "- Fork‹Fork› a1b2c3d fetched 2 h ago [<refresh-cw> Fetch all remotes]‹a1b2c3d›",
      "- <clock> 14m 0s‹Duration› <git-compare> [+1 −0]‹Changes · 1,200 files› <coins> ~$1.23‹~$1.23⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
      "+ (Pipeline info) [on <info>Info]‹Info› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
      "+ <archive: Archived> flow‹flow› r1‹r1›",
      "+ Repo‹Repo› no repository‹No repository: its nodes work in a scratch folder›",
      "+ <clock> 14m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
    ],
  ]);
});

it("names the Runner it was given, and dates apart what waited for one", async () => {
  const wants = /Runner|cloned|Created|Started|Duration|Last act/;
  /** Whether its duration runs under the eyes: not while nothing of it started. */
  const ticking: boolean[] = [];
  const runs: Partial<RunState>[] = [
    { runner: "gpu-1" },
    { runner: "gpu-1", runner_name: "The big one", runner_workspace: "/w/r1", runner_reference: "/ref/shop", runner_prepared_in_ms: 1234 },
    { status: "waiting_for_runner", queue_rank: 1 },
    { left_queue_at: clock("09:47").replace("00Z", "53Z"), status: "completed", completed_at: clock("09:50").replace("00Z", "43.599Z") },
    { status: "halted", never_had_a_runner: true, completed_at: clock("09:50") },
    { status: "preparing" },
    { sandbox_prep: "pending" },
    { sandbox_prep: "ready" },
    { sandbox_prep: "failed", status: "failed", completed_at: clock("09:59") },
  ];
  for (const over of runs) {
    await open(runOf({}, over));
    seen.push([Object.keys(over).join(" "), only(new RegExp(`${wants.source}|sandbox|Preparing|Waiting`))]);
    ticking.push(document.querySelector(".pi-stats__cell[data-live]") !== null && shown("stat-duration-live"));
    await stopEditor();
    startEditor();
  }
  expect(ticking).toEqual([true, true, false, false, false, true, true, true, false]);
  expect(seen).toEqual([
    [
      "runner",
      [
        "Runner‹Runner› gpu-1‹gpu-1›",
        "Started‹Started› 15 min ago",
        "Last activity‹Last activity› 15 min ago",
        "<clock> 15m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      ],
    ],
    [
      "runner runner_name runner_workspace runner_reference runner_prepared_in_ms",
      [
        "Runner‹Runner› The big one cloned in 1.23 s‹The big one · gpu-1 · /w/r1 · reference repository /ref/shop›",
        "Started‹Started› 15 min ago",
        "Last activity‹Last activity› 15 min ago",
        "<clock> 15m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      ],
    ],
    [
      "status queue_rank",
      [
        "<hourglass: Waiting for a Runner> flow‹flow› r1‹r1› Waiting for a Runner",
        "status! <hourglass> Waiting for a Runner · 1st in line Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place. [<square>Stop]‹Ends the Run without starting anything›",
        "Created‹Created› 15 min ago",
        "Last activity‹Last activity› 15 min ago",
        "<clock> —‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      ],
    ],
    [
      "left_queue_at status completed_at",
      [
        "Started‹Started› 12 min ago waited 2m 53s for a Runner",
        "Last activity‹Last activity› 9 min ago",
        "<clock> 2m 51s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      ],
    ],
    [
      "status never_had_a_runner completed_at",
      ["Created‹Created› 15 min ago", "Last activity‹Last activity› 10 min ago", "<clock> —‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›"],
    ],
    [
      "status",
      [
        "<loader-circle: Preparing> flow‹flow› r1‹r1› Preparing",
        "status! <loader-circle> Preparing Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing. [<square>Stop]‹Ends the Run without starting anything› (Preparing)",
        "Created‹Created› 15 min ago",
        "Last activity‹Last activity› 15 min ago",
        "<clock> —‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      ],
    ],
    [
      "sandbox_prep",
      [
        "status! <loader-circle> Preparing the sandbox pulling or building the image‹pulling or building the image›",
        "Started‹Started› 15 min ago",
        "Last activity‹Last activity› 15 min ago",
        "<clock> 15m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      ],
    ],
    [
      "sandbox_prep",
      ["Started‹Started› 15 min ago", "Last activity‹Last activity› 15 min ago", "<clock> 15m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›"],
    ],
    // Its preparation failed: nothing is being prepared any more.
    [
      "sandbox_prep status completed_at",
      ["Started‹Started› 15 min ago", "Last activity‹Last activity› 1 min ago", "<clock> 14m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›"],
    ],
  ]);
});

it("says first why a Run stopped or waits", async () => {
  // Longer than a line of the panel.
  const FAILED = "node `a` exited 1: its session ended within 18 s of its start; check that its harness is logged in and knows the model of the node";
  const PARKED = "no space left on the disk of the daemon: free some, or delete the worktrees of the Runs that are over, then start the node again";
  const runs: Partial<RunState>[] = [
    { status: "failed", failure_reason: FAILED, completed_at: clock("09:59") },
    { status: "awaiting_user", awaiting_reason: "Which colour?" },
    { status: "awaiting_user", awaiting_reason: PARKED, awaiting_reason_code: "node_incident" as never },
    { waiting_for_started_nodes: 2 },
    { source_fetch_error: { kind: "network", message: "fatal: could not resolve host" } as never, source_branch: "main" },
    { source_fetch_error: { kind: "no_remote", message: "no remote" } as never },
    { source_fetch_error: { kind: "network", message: "fatal" } as never, status: "waiting_for_runner" },
    { source_fetch_error: { kind: "no_remote", message: "none" } as never, status: "halted", never_had_a_runner: true },
  ];
  choose(Object.fromEntries(Object.values(RUN_INFO).map((id) => [id, false])));
  /** What is written whole under a banner, over as many lines as it takes: the rest is cut at the end of its line. */
  const whole: string[] = [];
  for (const over of runs) {
    await open(runOf({}, over));
    const all = pane()!;
    whole.push(...[...document.querySelectorAll(".d-banner[data-detail] > .d-banner__detail")].map((el) => el.textContent!));
    seen.push(all.slice(2, all.findIndex((l) => l.includes("Pipeline]"))));
    await stopEditor();
    startEditor();
    choose(Object.fromEntries(Object.values(RUN_INFO).map((id) => [id, false])));
  }
  expect(whole).toEqual([FAILED, "Which colour?", PARKED]);
  expect(seen).toEqual([
    ["<circle-x: Failed> flow‹flow› r1‹r1›", `alert! <circle-x> Failed ${FAILED}‹${FAILED}›`],
    ["<circle-question-mark: Awaiting you> flow‹flow› r1‹r1›", "status! <circle-question-mark> Awaiting you Which colour?‹Which colour?›"],
    ["<circle-question-mark: Awaiting you> flow‹flow› r1‹r1›", `status! <circle-question-mark> Interrupted · awaiting you ${PARKED}‹${PARKED}›`],
    ["<loader-circle: Running> flow‹flow› r1‹r1›", "status! <circle-question-mark> Reached End waiting for 2 started nodes‹waiting for 2 started nodes›"],
    [
      "<loader-circle: Running> flow‹flow› r1‹r1›",
      "status! <circle-arrow-right> Started on local state · fetch failed main‹main›",
      "fatal: could not resolve host‹fatal: could not resolve host›",
    ],
    [
      "<loader-circle: Running> flow‹flow› r1‹r1›",
      "status! <circle-arrow-right> Started on the local HEAD · no remote source ref‹source ref›",
      "no remote‹no remote›",
    ],
    [
      "<hourglass: Waiting for a Runner> flow‹flow› r1‹r1› Waiting for a Runner",
      "status! <hourglass> Waiting for a Runner Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place. [<square>Stop]‹Ends the Run without starting anything›",
      "status! <circle-arrow-right> Cut from local state · fetch failed source ref‹source ref›",
      "fatal‹fatal›",
    ],
    ["<circle-stop: Halted> flow‹flow› r1‹r1›", "status! <circle-arrow-right> Cut from the local HEAD · no remote source ref‹source ref›", "none‹none›"],
  ]);
});

it("shows the version a Run launched, and leads to the newer one", async () => {
  const run = runOf({}, { pipeline_version: { number: 2, title: "Add a loop" }, pipeline_id: "flow" } as never);
  const page = await openEditor({ flow: { pipeline: doc(), prompts: {}, versions: [3, 2].map((number) => ({ number, title: `v${number}`, pipeline: doc(), prompts: {}, saved_at: "2026-12-01T10:00:00Z" })) as never } }, { runs: { r1: { pipeline: doc(), prompts: {}, run: {} } }, run });
  await act(() => store().loadPipelines());
  await settle(100);
  seen.push(only(/v2|v3/), look("version-line-launched"));
  await click("newer-version");
  await settle(300);
  seen.push(store().activeTabId);
  // Launched by the pipeline's name, it carries no id.
  await act(() => store().openRunPipeline("r1"));
  await page.run({ ...run, pipeline_id: undefined, pipeline_name: "flow" } as never);
  await settle(100);
  seen.push(only(/is out/));
  await click(control("button", "Open pipeline"));
  await settle(300);
  seen.push(store().activeTabId);
  await act(() => store().openRunPipeline("r1"));
  await page.run({ ...run, pipeline_version: { number: 3, title: "v3" } } as never);
  await settle(100);
  seen.push(["the last one", ...only(/v3/)]);
  expect(seen).toEqual([
    [
      "<history> launched v2 · Add a loop‹launched v2 · Add a loop› [<history>v3 is out]‹Launched v2; the pipeline is at v3 now›",
      "Version‹Version› v2 · Add a loop‹v2 · Add a loop›",
    ],
    ["<history> Launched v2 · Add a loop‹v2 · Add a loop› v3 is out [Open pipeline]"],
    "flow",
    ["<history> launched v2 · Add a loop‹launched v2 · Add a loop› [<history>v3 is out]‹Launched v2; the pipeline is at v3 now›"],
    "flow",
    ["the last one", "<history> launched v3‹launched v3›", "Version‹Version› v3‹v3›"],
  ]);
});

it("says what a Run cost, as far as it is known", async () => {
  const slice = (harness: string, amount: number, over = {}) => ({ harness, usd: amount, form: "derived", reported_in_usd: false, partial: false, unpriced_models: [], ...over });
  const mixed = [slice("claude", 0.342386), slice("copilot", 0.1005058, { form: "reported" }), slice("pi", 0.25, { form: "reported", reported_in_usd: true })];
  const tree = { total: usd(4.2), parent: usd(1.2345), children: usd(2.9655), descendants: 4, by_depth: [{ depth: 1, runs: 3, cost: usd(2.1) }, { depth: 2, runs: 1, cost: usd(0.8655) }], unavailable_runs: 0 };
  /** What is a lower bound says so in amber. */
  const daggers: unknown[] = [];
  const dagger = () => [...at("stat-cost").querySelectorAll("span")].filter((el) => el.textContent === "†").map((el) => el.className);
  const page = await open(runOf({}, { cost: usd(0.0525) } as never));
  // Too long for its line, the amount is cut, its tooltip whole.
  expect(at("stat-cost-value")).toHaveClass("pi-stats__value");
  for (const [what, over] of [
    ["under a dollar", { cost: usd(0.0525) }],
    ["a model without a price", { cost: usd(2.5, { partial: true, unpriced_models: ["mystery"] }) }],
    ["a harness that says nothing", { cost: usd(0, { uncosted_harnesses: ["opencode"] }) }],
    ["its share known", { cost: usd(0, { uncosted_harnesses: ["opencode"], by_harness: mixed.slice(0, 1) }) }],
    ["one harness", { cost: usd(0.34, { by_harness: mixed.slice(0, 1) }) }],
    ["three harnesses", { cost: usd(0.69, { by_harness: mixed }) }],
    ["with its child runs", { cost: usd(1.2345), tree_cost: tree }],
    ["one of them unknown", { tree_cost: { ...tree, total: null, children: null, unavailable_runs: 1 } }],
    ["a tree without all its prices", { tree_cost: { ...tree, total: usd(4.2, { partial: true, unpriced_models: ["mystery"] }) } }],
  ] as [string, object][]) {
    await page.run(runOf({}, over));
    seen.push([what, look("stat-cost", { sr: true })]);
    daggers.push(...dagger());
  }
  expect(daggers).toEqual(["ei-warn", "ei-warn"]);
  expect(seen).toEqual([
    [
      "under a dollar",
      [
        "<coins> Est. cost ~$0.0525‹~$0.0525⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
      ],
    ],
    [
      "a model without a price",
      [
        "<coins> Est. cost ~$2.50†‹~$2.50†⏎Estimate from local Claude Code token usage × public list prices — not an invoice. Lower bound: unpriced model excluded: mystery.›‹Estimate from local Claude Code token usage × public list prices — not an invoice. Lower bound: unpriced model excluded: mystery.›",
      ],
    ],
    [
      "a harness that says nothing",
      [
        "<coins> Est. cost —‹—⏎Estimate from local Claude Code token usage × public list prices — not an invoice. Cost unavailable: harness opencode has no cost source, so this Run's cost cannot be estimated.›‹Estimate from local Claude Code token usage × public list prices — not an invoice. Cost unavailable: harness opencode has no cost source, so this Run's cost cannot be estimated.›",
      ],
    ],
    [
      "its share known",
      [
        "<coins> Est. cost — · ~$0.3424 via claude‹— · ~$0.3424 via claude⏎Cost unavailable: harness opencode has no cost source, so this Run's cost cannot be estimated. ~$0.3424 via `claude` (derived). Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Cost unavailable: harness opencode has no cost source, so this Run's cost cannot be estimated. ~$0.3424 via `claude` (derived). Estimate from local Claude Code token usage × public list prices — not an invoice.›",
      ],
    ],
    [
      "one harness",
      [
        "<coins> Est. cost ~$0.3400‹~$0.3400⏎~$0.3424 via `claude` (derived). Estimate from local Claude Code token usage × public list prices — not an invoice.›‹~$0.3424 via `claude` (derived). Estimate from local Claude Code token usage × public list prices — not an invoice.›",
      ],
    ],
    [
      "three harnesses",
      [
        "<coins> Est. cost ~$0.6900 · ~$0.3424 via claude · ~$0.1005 via copilot · $0.2500 via pi‹~$0.6900 · ~$0.3424 via claude · ~$0.1005 via copilot · $0.2500 via pi⏎~$0.3424 via `claude` (derived). Estimate from local Claude Code token usage × public list prices — not an invoice. ~$0.1005 via `copilot` (reported). Reported by the harness in its own billing unit, converted by a published constant — not re-derived from tokens. $0.2500 via `pi` (reported). Reported by the harness in dollars per message (conversion constant 1.0) — not an estimate, not re-derived from tokens.›‹~$0.3424 via `claude` (derived). Estimate from local Claude Code token usage × public list prices — not an invoice. ~$0.1005 via `copilot` (reported). Reported by the harness in its own billing unit, converted by a published constant — not re-derived from tokens. $0.2500 via `pi` (reported). Reported by the harness in dollars per message (conversion constant 1.0) — not an estimate, not re-derived from tokens.›",
      ],
    ],
    [
      "with its child runs",
      [
        "<coins> Est. cost: Est. cost · tree ~$4.20 Parent run ~$1.23 Child runs (4) ~$2.97 Depth 1 ~$2.10 · Depth 2 ~$0.8655 Includes this run and its 4 child runs. ~$4.20 <git-fork>4",
      ],
    ],
    [
      "one of them unknown",
      [
        "<coins> Est. cost: Cost unavailable The cost of 1 run in this tree cannot be computed. Parent run ~$1.23 Child runs (4) — Depth 1 ~$2.10 · Depth 2 ~$0.8655 —",
      ],
    ],
    [
      "a tree without all its prices",
      [
        "<coins> Est. cost: Est. cost · tree ~$4.20† Parent run ~$1.23 Child runs (4) ~$2.97 Depth 1 ~$2.10 · Depth 2 ~$0.8655 Lower bound: unpriced model excluded: mystery. Includes this run and its 4 child runs. ~$4.20† <git-fork>4",
      ],
    ],
  ]);
});

it("reads how far the source went, and fetches only when asked", async () => {
  await open(runOf({}, { target_repo: "/code/shop", source_branch: "main" }));
  const source = () => look("run-source-block");
  seen.push([source(), daemon.sent(/repos|drift/)]);
  daemon.on("GET /runs/r1/source-drift", drift({ behind: 5, last_fetch_at: clock("10:00") }));
  await click("run-source-fetch");
  await settle(200);
  seen.push([source(), daemon.sent(/repos|drift/)]);
  daemon.on("POST /repos/fetch", { branches: [], last_fetch_at: null, fetch_error: { kind: "network", message: "could not resolve host" } });
  await click("run-source-fetch");
  await settle(200);
  seen.push(source());
  await stopEditor();
  startEditor();
  await open(runOf({}, { target_repo: "/code/shop", status: "archived" }), (d) => d.on("GET /runs/r1/source-drift", { state: "unavailable", reason: "branch deleted" }));
  seen.push(source());
  await stopEditor();
  startEditor();
  await open(runOf(), (d) => d.on("GET /runs/r1/source-drift", refuse("no", 500)));
  seen.push(source());
  expect(seen).toEqual([
    [
      [
        "Source‹Source› main 1↑ 3↓‹1↑ commit on pdo/run-r1 since the fork⏎3↓ arrived on the source: main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.›‹main›",
        "Fork‹Fork› a1b2c3d fetched 2 h ago [<refresh-cw> Fetch all remotes]‹a1b2c3d›",
      ],
      [],
    ],
    [
      [
        "Source‹Source› main 1↑ 5↓‹1↑ commit on pdo/run-r1 since the fork⏎5↓ arrived on the source: main +5⏎Fork a1b2c3d · local refs, remote as of fetch just now⏎Merging back will need a merge or rebase.›‹main›",
        "Fork‹Fork› a1b2c3d fetched just now [<refresh-cw> Fetch all remotes]‹a1b2c3d›",
      ],
      [`POST /repos/fetch {"path":"/code/shop"}`, "GET /runs/r1/source-drift"],
    ],
    [
      "Source‹Source› main 1↑ ?‹1↑ commit on pdo/run-r1 since the fork⏎↓ unknown — the last fetch failed: could not resolve host⏎Fork a1b2c3d · local refs, remote as of fetch just now›‹main›",
      "Fork‹Fork› a1b2c3d fetched just now [<refresh-cw> Fetch all remotes]‹a1b2c3d›",
    ],
    ["Source‹Source› — unavailable‹branch deleted›‹—›", "Fork‹Fork› —‹branch deleted›‹branch deleted›"],
    null,
  ]);
});

it("leads back to what created it, when the page can follow the link", async () => {
  const provenance = (link: string) => ({ provenance: { label: "Demo", link, extension: "test" } }) as Partial<RunState>;
  const page = await open(runOf({}, provenance("#/runs/r9")));
  const row = () => look("run-external-source-info");
  seen.push([row(), at("run-external-source-info").querySelector("a")!.getAttribute("href")]);
  await click(control("link", /Demo/));
  seen.push(window.location.hash);
  await page.run(runOf({}, provenance("https://elsewhere.example")));
  seen.push([row(), at("run-external-source-info").querySelector("a")]);
  window.history.replaceState(null, "", "/");
  expect(seen).toEqual([[["Demo<external-link> test"], "#/runs/r9"], "#/runs/r9", [["Demo test"], null]]);
});

it("shows or hides each of its elements as the reader chose, and a section with nothing left goes", async () => {
  const run = runOf({ a: ran("completed") }, { sessions_spawned: 1234, harness: "claude", target_repo: "/code/shop", runner: "gpu-1", sandbox: "full", triggered_by: "nightly", status: "failed", failure_reason: "It broke.", completed_at: clock("09:59"), provenance: { label: "Demo", link: "#/runs/r9", extension: "test" } } as Partial<RunState>);
  const ids = Object.values(RUN_INFO);
  choose(Object.fromEntries(ids.map((id) => [id, true])));
  const page = await open(run);
  const all = pane();
  seen.push(all);
  const show = (id: string, on: boolean) => act(async () => updateAppearance((current) => withElement(current, id, on, ELEMENT_DEFAULTS)));
  for (const id of ids) {
    await show(id, false);
    seen.push([id, ...moved(all, pane())]);
    await show(id, true);
  }
  for (const id of ids) await show(id, false);
  seen.push(pane());
  await show(RUN_INFO.note, true);
  await page.run({ ...run, status: "archived" });
  seen.push(only(/read-only/));
  expect(seen).toEqual([
    [
      "(Pipeline info) [on <info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
      "[<x> Close pipeline info]",
      "<circle-x: Failed> flow‹flow› r1‹r1› <lock> read only‹Canvas edits apply to this run only · run settings are read-only›",
      "alert! <circle-x> Failed It broke.‹It broke.›",
      "[open <chevron-down> Run]",
      "Status‹Status› <circle-x: Failed>failed‹failed›",
      "External source‹External source› Demo<external-link> test‹Demo (test) · #/runs/r9›",
      "Harness‹Harness› claude‹claude›",
      "Repo‹Repo› /code/shop‹/code/shop›",
      "Sandbox‹Sandbox› full‹Docker sandbox (full)›",
      "Runner‹Runner› gpu-1‹gpu-1›",
      "Started‹Started› 15 min ago",
      "Last activity‹Last activity› 1 min ago",
      "Ended‹Ended› 1 min ago",
      "Trigger‹Trigger› nightly‹nightly›",
      "Source‹Source› main 1↑ 3↓‹1↑ commit on pdo/run-r1 since the fork⏎3↓ arrived on the source: main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.›‹main›",
      "Fork‹Fork› a1b2c3d fetched 2 h ago [<refresh-cw> Fetch all remotes]‹a1b2c3d›",
      "[open <chevron-down> Stats]",
      "<clock> 14m 0s‹Duration› <layers> 1,234‹Node sessions started› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      "[open <chevron-down> Pipeline]",
      "Name‹Name› flow‹flow›",
      "Prompt‹Prompt› Yes‹Prompt required›",
      "Wait started‹Wait started› No‹Wait for started nodes›",
      "Wiring grid‹Wiring grid› L",
      "Nodes‹Nodes› 2",
      "Edges‹Edges› 1",
      "[open <chevron-down> Variables 3]",
      "n‹n› int = 1‹int = 1›",
      "l‹l› list = [a]‹list = [a]›",
      `s‹s› string = "x"‹string = "x"›`,
    ],
    [
      "run.info.note",
      "- <circle-x: Failed> flow‹flow› r1‹r1› <lock> read only‹Canvas edits apply to this run only · run settings are read-only›",
      "+ <circle-x: Failed> flow‹flow› r1‹r1›",
    ],
    ["run.info.status", "- Status‹Status› <circle-x: Failed>failed‹failed›"],
    ["run.info.harness", "- Harness‹Harness› claude‹claude›"],
    ["run.info.repo", "- Repo‹Repo› /code/shop‹/code/shop›"],
    ["run.info.sandbox", "- Sandbox‹Sandbox› full‹Docker sandbox (full)›"],
    ["run.info.runner", "- Runner‹Runner› gpu-1‹gpu-1›"],
    ["run.info.external-source", "- External source‹External source› Demo<external-link> test‹Demo (test) · #/runs/r9›"],
    ["run.info.started", "- Started‹Started› 15 min ago"],
    ["run.info.last-activity", "- Last activity‹Last activity› 1 min ago"],
    ["run.info.ended", "- Ended‹Ended› 1 min ago"],
    ["run.info.trigger", "- Trigger‹Trigger› nightly‹nightly›"],
    [
      "run.info.source",
      "- Source‹Source› main 1↑ 3↓‹1↑ commit on pdo/run-r1 since the fork⏎3↓ arrived on the source: main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.›‹main›",
      "- Fork‹Fork› a1b2c3d fetched 2 h ago [<refresh-cw> Fetch all remotes]‹a1b2c3d›",
    ],
    [
      "run.info.duration",
      "- <clock> 14m 0s‹Duration› <layers> 1,234‹Node sessions started› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      "+ <layers> 1,234‹Node sessions started› <git-compare> —‹Changes› <coins> —‹Est. cost›",
    ],
    [
      "run.info.sessions",
      "- <clock> 14m 0s‹Duration› <layers> 1,234‹Node sessions started› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      "+ <clock> 14m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
    ],
    [
      "run.info.changes",
      "- <clock> 14m 0s‹Duration› <layers> 1,234‹Node sessions started› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      "+ <clock> 14m 0s‹Duration› <layers> 1,234‹Node sessions started› <coins> —‹Est. cost›",
    ],
    [
      "run.info.cost",
      "- <clock> 14m 0s‹Duration› <layers> 1,234‹Node sessions started› <git-compare> —‹Changes› <coins> —‹Est. cost›",
      "+ <clock> 14m 0s‹Duration› <layers> 1,234‹Node sessions started› <git-compare> —‹Changes›",
    ],
    ["run.info.graph", "- Nodes‹Nodes› 2", "- Edges‹Edges› 1"],
    [
      "(Pipeline info) [on <info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
      "[<x> Close pipeline info]",
      "<circle-x: Failed> flow‹flow› r1‹r1›",
      "alert! <circle-x> Failed It broke.‹It broke.›",
      "[open <chevron-down> Pipeline]",
      "Name‹Name› flow‹flow›",
      "Prompt‹Prompt› Yes‹Prompt required›",
      "Wait started‹Wait started› No‹Wait for started nodes›",
      "Wiring grid‹Wiring grid› L",
      "[open <chevron-down> Variables 3]",
      "n‹n› int = 1‹int = 1›",
      "l‹l› list = [a]‹list = [a]›",
      `s‹s› string = "x"‹string = "x"›`,
    ],
    ["<archive: Archived> flow‹flow› r1‹r1› <archive> archived‹Archived run · read-only · outputs preserved›"],
  ]);


});

it("starts a manager on demand, shows it, and stops it once confirmed", async () => {
  const page = await open(runOf({}, { name: "Menu" }));
  daemon.on("POST /runs/r1/manager/start", refuse("no agent", 500));
  await click("info-tab-manager");
  seen.push(pane());
  effect();
  await click("manager-start");
  await settle(100);
  seen.push(["refused", ...effect(), page.asks()]);
  let started = () => {};
  daemon.on("POST /runs/r1/manager/start", () => new Promise((done) => (started = () => done({ ok: true }))));
  daemon.sent();
  await click("manager-retry");
  seen.push(["again", ...effect(), daemon.sent()]);
  await act(async () => started());
  await settle(100);
  seen.push(["started", ...effect(), page.asks()]);
  await page.run(runOf({}, { name: "Menu", has_manager: true }));
  seen.push(["there", ...effect()]);
  await step("stop?", click("manager-stop"));
  await step("no", click("manager-stop-cancel"));
  await click("manager-stop");
  daemon.on("POST /runs/r1/manager/stop", { ok: true });
  await click("manager-stop-confirm");
  await settle(100);
  await page.run(runOf({}, { has_manager: false }));
  seen.push(["stopped", ...effect(), daemon.sent(), page.asks()]);
  await click("manager-enable-settings");
  seen.push(page.asks());
  await page.run(runOf({}, { has_manager: true }));
  effect();
  await click("manager-stop");
  daemon.on("POST /runs/r1/manager/stop", refuse("it holds on", 500));
  await click("manager-stop-confirm");
  await settle(100);
  seen.push(["it does not stop", ...effect(), only(/terminal/)]);
  expect(seen).toEqual([
    [
      "(Pipeline info) [<info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [on <bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
      "[<x> Close pipeline info]",
      "status! <bot> No manager [<play>Start manager]‹A conversational agent that drives this run: retries nodes, resolves merges, unblocks it› [<settings> Start with every run]",
    ],
    [
      "refused",
      "in the pane",
      "- status! <bot> No manager [<play>Start manager]‹A conversational agent that drives this run: retries nodes, resolves merges, unblocks it› [<settings> Start with every run]",
      "+ status! <circle-x> alert! Failed to start the manager: no agent‹no agent› [Retry]",
      [],
    ],
    [
      "again",
      "in the pane",
      "- status! <circle-x> alert! Failed to start the manager: no agent‹no agent› [Retry]",
      "+ status! <loader> Starting the manager",
      ["POST /runs/r1/manager/start"],
    ],
    ["started", ["read the run again"]],
    [
      "there",
      "in the pane",
      "- status! <loader> Starting the manager",
      "+ <bot> Manager [<square> Stop manager]",
      "+ terminal pdo-mgr-r1, « Menu › Manager », running",
    ],
    ["stop?", "in the pane", "- <bot> Manager [<square> Stop manager]", "+ <bot> Manager Stop the manager? [Stop] [Cancel]"],
    ["no", "in the pane", "- <bot> Manager Stop the manager? [Stop] [Cancel]", "+ <bot> Manager [<square> Stop manager]"],
    [
      "stopped",
      "in the pane",
      "- <bot> Manager [<square> Stop manager]",
      "- terminal pdo-mgr-r1, « Menu › Manager », running",
      "+ status! <bot> No manager [<play>Start manager]‹A conversational agent that drives this run: retries nodes, resolves merges, unblocks it› [<settings> Start with every run]",
      ["POST /runs/r1/manager/stop"],
      ["read the run again"],
    ],
    [`open settings {"category":"agents","section":"pipeline-manager"}`],
    [
      "it does not stop",
      "in the pane",
      "- <bot> Manager [<square> Stop manager]",
      "+ <bot> Manager Stop the manager? [Stop] [Cancel]",
      "+ alert! <circle-x> Manager it holds on‹it holds on›",
      ["terminal pdo-mgr-r1, « Manager », running"],
    ],
  ]);
});

it("greys the manager for who may not start or stop it", async () => {
  const page = await open(runOf(), (d) => ["start_manager", "stop_manager"].forEach((verb) => (d.state.denied[`run ${verb} r1`] = `You may not ${verb}.`)));
  await click("info-tab-manager");
  seen.push(await why("manager-start"));
  await page.run(runOf({}, { has_manager: true }));
  seen.push(await why("manager-stop"));
  expect(seen).toEqual(["You may not start_manager.", "Stop managerYou may not stop_manager."]);
});

it("calls to its tabs: a delivery, an answer in the review, a Run that waits with no manager", async () => {
  const delivered = (sha: string) => ({ a: ran("completed", { delivery: { before: "aaa", after: sha } } as never) });
  const page = await open(runOf({ a: ran("running") }));
  const tabs = () => screen.getAllByRole("tab").filter((t) => t.dataset.infoTab !== undefined).map((t) => `${t.textContent}${t.getAttribute("aria-selected") === "true" ? "*" : ""}${t.querySelector(".pi-tab__dot") ? ` dot ${(t.querySelector(".pi-tab__dot") as HTMLElement).style.getPropertyValue("--st")}` : ""}${t.querySelector(".pi-tab__n") ? ` (${t.querySelector(".pi-tab__n")!.getAttribute("title")})` : ""}`);
  seen.push(tabs());
  await page.run(runOf(delivered("bbb")));
  seen.push(["delivered", tabs()]);
  await click("info-tab-diff");
  seen.push([tabs(), pane()!.at(-1)]);
  await click(control("button", /the diff/));
  await click("info-tab-info");
  seen.push(["seen", tabs()]);
  await click("info-tab-diff");
  seen.push(["folded as it was left", pane()!.at(-1)]);
  await click("info-tab-info");
  const comment = { id: "rc-1", path: "a.ts", side: "new", line: 1, from_ref: "fork", to_ref: "tip", text: "t", excerpt: "", author: "user", sent_at: clock("09:00"), status: "sent", replies: [{ author: "manager", text: "done", at: clock("09:05") }] };
  const answered = runOf(delivered("ccc"), { review_comments: [comment, { ...comment, id: "rc-2", status: "resolved" }] } as never);
  await page.run(answered);
  seen.push(["answered", tabs()]);
  localStorage.setItem("pdo.review.seen.r1", JSON.stringify({ "rc-1": 1, "rc-2": 1 }));
  await act(async () => void window.dispatchEvent(new StorageEvent("storage", { key: "pdo.review.seen.r1" })));
  seen.push(["read in the review", tabs()]);
  await page.run(runOf({}, { status: "awaiting_user" }));
  seen.push(["waits", tabs()]);
  await page.run(runOf({}, { status: "awaiting_user", has_manager: true }));
  seen.push(["with its manager", tabs()]);
  // Its Diff left open: the next Run has none to show.
  await click("info-tab-diff");
  await page.run(runOf({}, { no_repo: true }));
  seen.push(["without repository", tabs()]);
  await page.run(runOf({}, { loc: { insertions: 1, deletions: 0, files_changed: 1 } } as never));
  await click("info-tab-info");
  await click("stat-loc-open-diff");
  seen.push(["from its changes", tabs()]);
  expect(seen).toEqual([
    ["Info*", "Diff", "Repos", "Manager", "YAML"],
    ["delivered", ["Info*", "Diff dot var(--color-st-running)", "Repos", "Manager", "YAML"]],
    [["Info", "Diff*", "Repos", "Manager", "YAML"], "[the diff, folded: as it opens]"],
    ["seen", ["Info*", "Diff", "Repos", "Manager", "YAML"]],
    ["folded as it was left", "[the diff, folded: a.ts]"],
    ["answered", ["Info*", "Diff1 (1 review comment with an unread reply)", "Repos", "Manager", "YAML"]],
    ["read in the review", ["Info*", "Diff dot var(--color-st-running)", "Repos", "Manager", "YAML"]],
    ["waits", ["Info*", "Diff", "Repos", "Manager dot var(--color-st-await)", "YAML"]],
    ["with its manager", ["Info*", "Diff", "Repos", "Manager", "YAML"]],
    ["without repository", ["Info*", "Repos", "Manager", "YAML"]],
    ["from its changes", ["Info", "Diff*", "Repos", "Manager", "YAML"]],
  ]);
});

it("hides the tabs that do not fit behind a menu, and gives the keyboard to a terminal opened by the mouse", async () => {
  const { resized } = fakeObservers();
  let width = 360;
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    return DOMRect.fromRect({ width: this.matches("[data-testid=pipeline-info-tabs]") ? width : this.querySelector(".pi-tab__n") ? 110 : 80, height: 30 });
  });
  const page = await open(runOf());
  const strip = () => screen.getAllByRole("tab").filter((t) => t.dataset.infoTab !== undefined && !t.hidden).sort((a, b) => Number(a.style.order) - Number(b.style.order)).map((t) => t.textContent);
  seen.push(["one too many", ...strip(), look("info-tabs-more")]);
  await click("info-tab-manager", { detail: 1 });
  seen.push(["the Manager's own tab", consumeTerminalFocus()]);
  await click("info-tab-info");
  width = 60;
  resized(at("pipeline-info-tabs"));
  seen.push(["no room", ...strip()]);
  width = 250;
  resized(at("pipeline-info-tabs"));
  seen.push(strip(), look("info-tabs-more"));
  await click("info-tabs-more");
  seen.push(look(screen.getByRole("menu")));
  await click(control("menuitem", /Manager/), { detail: 1 });
  seen.push(strip(), pane()!.at(-1), consumeTerminalFocus());
  await click("info-tab-info", { detail: 0 });
  await click("info-tabs-more");
  await click(control("menuitem", /Manager/), { detail: 0 });
  seen.push(consumeTerminalFocus());
  await click("info-tab-info", { detail: 1 });
  seen.push(consumeTerminalFocus());
  await press("ArrowRight", {}, at("info-tab-info"));
  seen.push(strip(), consumeTerminalFocus());
  await click("info-tabs-more");
  await click(control("menuitem", /Manager/), { detail: 0 });
  await click("manager-start", { detail: 1 });
  seen.push(consumeTerminalFocus());
  // Room for the five, then a count beside one of them: they are measured again, nobody resized anything.
  width = 400;
  resized(at("pipeline-info-tabs"));
  seen.push(strip());
  await page.run(runOf({}, { review_comments: [{ id: "rc-1", path: "a.ts", side: "new", line: 1, from_ref: "fork", to_ref: "tip", text: "t", excerpt: "", author: "user", sent_at: clock("09:00"), status: "sent", replies: [{ author: "manager", text: "done", at: clock("09:05") }] }] } as never));
  seen.push(["with a count", ...strip()]);
  expect(seen).toEqual([
    ["one too many", "Info", "Diff", "Repos", "Manager", ["[<chevron-down> YAML]"]],
    ["the Manager's own tab", true],
    ["no room", "Info"],
    ["Info", "Diff"],
    ["[<chevron-down> Repos, Manager, YAML]"],
    ["[<folder-git2> Repositories]", "[<bot> Manager]", "[<file-code> YAML]"],
    ["Info", "Manager"],
    "status! <bot> No manager [<play>Start manager]‹A conversational agent that drives this run: retries nodes, resolves merges, unblocks it› [<settings> Start with every run]",
    true,
    false,
    false,
    ["Info", "Diff"],
    false,
    true,
    ["Info", "Diff", "Repos", "Manager", "YAML"],
    ["with a count", "Info", "Diff1", "Repos", "Manager"],
  ]);
});

it("lists the repositories of a Run, the ones added too, or says it has none", async () => {
  const lib = { repo: "/code/lib", alias: "lib", sha: "cafebabe1234", base_branch: "main", read_only: true };
  const page = await open(runOf({}, { target_repo: "/code/shop", target_repos: [lib] } as never));
  await click("info-tab-repositories");
  seen.push(look("repositories-tab"));
  await page.run(runOf({}, { status: "completed", target_repo: "/code/shop", target_repos: [lib] } as never));
  seen.push(look("repositories-tab"));
  await page.run(runOf());
  seen.push(look("repositories-tab"));
  expect(seen).toEqual([
    [
      "[<chevron-down> Primary]",
      "<folder-git2> /code/shop‹/code/shop› 1↑ 3↓‹1↑ commit on pdo/run-r1 since the fork⏎3↓ arrived on the source: main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.› PRIMARY",
      "<git-branch>HEAD",
      "[<chevron-down> Secondary 1] [<plus> Add repository]",
      "<folder-git2> /code/lib‹/code/lib› <git-branch>main · cafebabe READ-ONLY [<x> Remove secondary repository lib]",
    ],
    [
      "[<chevron-down> Primary]",
      "<folder-git2> /code/shop‹/code/shop› 1↑ 3↓‹1↑ commit on pdo/run-r1 since the fork⏎3↓ arrived on the source: main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.› PRIMARY",
      "<git-branch>HEAD",
      "[<chevron-down> Secondary 1]",
      "<folder-git2> /code/lib‹/code/lib› <git-branch>main · cafebabe READ-ONLY",
    ],
    ["<folder-git2> No target repository", "‹The Run works in the daemon's own checkout›"],
  ]);
});

it("shows the document of the pipeline that ran, and the sections and tabs of the extensions", async () => {
  setBundleLoader(async () => ({ Mark: ({ entity }: { entity?: { id: string } }) => <p>{`of ${entity?.id}`}</p>, Page: () => <p>the page</p> }));
  const at_ = (location: string, id: string, type: string, component: string) => ({ location, id, label: `Demo ${id}`, type, component });
  await open(runOf(), (d) => {
    d.on("GET /runs/r1/pipeline/document", () => new Response("# ran\n"));
    d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [at_("run/info", "info", "section", "Mark"), at_("run/detail", "tab", "tab", "Page"), at_("pipeline/config", "cfg", "section", "Mark")] } }]);
  });
  await settle(200);
  seen.push(only(/Demo|^of /));
  await click(control("tab", /Demo tab/));
  await settle(100);
  seen.push(pane());
  await click("info-tab-yaml");
  await settle(100);
  seen.push(pane(), shown("info-tab-versions"));
  expect(seen).toEqual([
    [
      "(Pipeline info) [on <info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML› [<puzzle>Demo tab]‹Demo tab›",
      "[open <chevron-down> Demo info] <puzzle>Demo‹Extension Demo›",
      "of r1",
    ],
    [
      "(Pipeline info) [<info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML› [on <puzzle>Demo tab]‹Demo tab›",
      "[<x> Close pipeline info]",
      "the page",
    ],
    [
      "(Pipeline info) [<info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [on <file-code>YAML]‹YAML› [<puzzle>Demo tab]‹Demo tab›",
      "[<x> Close pipeline info]",
      "Portable document · v1‹The document as Save writes it, portable to another instance› ran‹This is the pipeline that ran, not the Run: no runtime value› [<copy> Copy] [<download> Download] [<eye-off> Not included]",
      "# ran",
    ],
    false,
  ]);
});
