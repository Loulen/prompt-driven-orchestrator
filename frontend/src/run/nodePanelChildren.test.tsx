import { act, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { refused, settle } from "../test/daemon";
import type { TreeCost } from "../shared/generated/TreeCost";
import { aroundEachPanel, at, click, event, hint, look, onOpenChildRun, open, panel, part, settled, tab } from "../test/nodePanel";
import type { RunChildEntry } from "./model/orchestration";
import { useOrchestrationFocus } from "./store/orchestrationFocus";
import { subscribe } from "./store/useDaemonSocket";

/** The Orchestration tab of a node: the runs its agent created, what they cost, which one waits for someone (#723). */
aroundEachPanel();

const usd = (amount: number, over = {}) => ({ usd: amount, partial: false, unpriced_models: [], uncosted_harnesses: [], by_harness: [], ...over });
const child = (run_id: string, status: string, over: Partial<RunChildEntry> = {}) => ({ run_id, pipeline_name: "pay", status, ...over }) as RunChildEntry;
const tree = (over: Partial<TreeCost> = {}) => ({ total: usd(2.3), parent: usd(1.3), children: usd(1), descendants: 1, by_depth: [{ depth: 1, runs: 1, cost: usd(1) }], unavailable_runs: 0, ...over }) as TreeCost;
const rows = () => screen.getAllByTestId("orchestration-child").map((row) => `${look(row, true).join(" / ")}${row.dataset.awaiting ? " *" : ""}`);
const foot = () => look(document.querySelector(".ri-orch")!, true).slice(-2);
const head = () => part("detail-tabs-bar", true)[0];
const reads = () => panel.asked(/children/).length;

it("the runs a node created are listed with their time and cost, the one waiting for someone first to see (#588, #783)", async () => {
  const { run } = await open();
  expect(head()).not.toContain("Orchestration");
  panel.state.children = [
    child("20261201-run-1", "completed", { started_at: at("09:51"), completed_at: at("09:53:50").replace("000Z", "599Z"), cost: usd(1.1) }),
    child("r-running", "running", { name: "Pay the bill", started_at: at("09:58"), cost: usd(0.02) }),
    child("r-waits", "awaiting_user", { name: "Refund", started_at: at("09:59:30") }),
    child("r-stale", "running", { stalled: true }),
    child("r-paused", "paused"),
    child("r-failed", "failed", { cost: usd(0) }),
    child("r-halted", "halted", { cost: usd(3, { uncosted_harnesses: ["aider"] }) }),
    child("r-partial", "archived", { cost: usd(2, { partial: true, unpriced_models: ["m"] }) }),
    child("r-tree", "completed", { cost: usd(1.3), tree_cost: tree() }),
    child("r-tree-unknown", "skipped", { cost: usd(1.3), tree_cost: tree({ total: null, children: null, unavailable_runs: 1 }) }),
  ];
  await event("run_started", { run_id: "x", payload: { parent_run_id: "r1" } });
  await settle(1000);
  expect(head()).toEqual("[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript› [<network> Orchestration 5‹5 finished child runs› 1‹1 failed child run› 1‹1 stale child run› 3‹3 running child runs›]‹Child runs›");
  // Each count has its colour, and the whole is said in words.
  expect([...screen.getByTestId("tab-child-pills").children].map((pill) => `${(pill as HTMLElement).dataset.st} ${pill.textContent}`)).toEqual(["done 5", "failed 1", "blocked 1", "running 3"]);
  expect(screen.getByTestId("tab-child-pills")).toHaveAttribute("aria-label", "5 finished, 1 failed, 1 stale, 3 running child runs");
  await tab(/^Orchestration/);
  expect([rows(), foot()]).toEqual([
    [
      "<circle-check: Completed> / [20261201-run-1 <external-link>]‹Open 20261201-run-1› / pay · 09:51 · 2m 51s ~$1.10",
      "<loader-circle: Running> / [Pay the bill <external-link>]‹Open Pay the bill› / pay · 09:58 ~$0.0200",
      "<circle-question-mark: Awaiting you> / [Refund <external-link>]‹Open Refund› [awaiting you<arrow-right>] / pay · 09:59 — *",
      "<loader-circle: Running> / [r-stale <external-link>]‹Open r-stale› / pay —",
      "<circle-pause: Paused> / [r-paused <external-link>]‹Open r-paused› / pay —",
      "<circle-x: Failed> / [r-failed <external-link>]‹Open r-failed› / pay —",
      "<circle-stop: Halted> / [r-halted <external-link>]‹Open r-halted› / pay —",
      "<archive: Archived> / [r-partial <external-link>]‹Open r-partial› / pay ~$2.00",
      "<circle-check: Completed> / [r-tree <external-link>]‹Open r-tree› / pay <git-fork> 1 ~$2.30",
      "<circle-arrow-right: Skipped> / [r-tree-unknown <external-link>]‹Open r-tree-unknown› / pay <git-fork> 1 —",
    ],
    ["pay <git-fork> 1 —", "10 child runs Σ ~$5.42†‹Sum of the children's tree costs (grandchildren included)›"],
  ]);
  await settle(1000);
  expect(rows().slice(0, 3)).toEqual([
    "<circle-check: Completed> / [20261201-run-1 <external-link>]‹Open 20261201-run-1› / pay · 09:51 · 2m 51s ~$1.10",
    "<loader-circle: Running> / [Pay the bill <external-link>]‹Open Pay the bill› / pay · 09:58 · 2m 2s… ~$0.0200",
    "<circle-question-mark: Awaiting you> / [Refund <external-link>]‹Open Refund› [awaiting you<arrow-right>] / pay · 09:59 · 32s… — *",
  ]);
  // Tinted when it failed, or waits for someone.
  expect(screen.getAllByTestId("orchestration-child").map((el) => el.dataset.st)).toEqual(["completed", "running", "awaiting_user", "running", "paused", "failed", "halted", "archived", "completed", "skipped"]);
  expect(await hint(screen.getAllByTestId("orchestration-child-tree-badge")[1])).toEqual([
    "Parent run ~$1.30 · Child runs (1) —The cost of 1 run in this tree cannot be computed.Tree cost: this child run and its descendants.",
  ]);
  expect(screen.getAllByTestId("orchestration-child-tree-badge")[1].getAttribute("aria-label")).toBe("Parent run ~$1.30 · Child runs (1) — The cost of 1 run in this tree cannot be computed. Tree cost: this child run and its descendants.");
  screen.getAllByTestId("orchestration-child-title")[0].click();
  await click("orchestration-child-awaiting");
  expect(onOpenChildRun.mock.calls).toEqual([["20261201-run-1"], ["r-waits"]]);
  // The Run's own tree cost, under the children's sum.
  const totals: Record<string, unknown> = {};
  for (const [name, tree_cost] of Object.entries({
    known: tree({ total: usd(4.2), parent: usd(0.8), children: usd(3.4) }),
    "a lower bound": tree({ total: usd(4.2, { partial: true, unpriced_models: ["m"] }) }),
    unavailable: tree({ total: null, unavailable_runs: 2 }),
  })) {
    await run({ tree_cost } as never);
    const total = screen.getByTestId("orchestration-tree-cost-total");
    totals[name] = [part("orchestration-tree-cost"), ...(await hint(total)), total.tabIndex];
  }
  expect(totals).toEqual({
    "known": [["<git-fork> Tree cost · parent run ~$0.8000 + child runs ~$3.40 ~$4.20"], -1],
    "a lower bound": [["<git-fork> Tree cost · parent run ~$1.30 + child runs ~$1.00 ~$4.20†"], "Lower bound: unpriced model excluded: m.", 0],
    "unavailable": [["<git-fork> Tree cost · parent run ~$1.30 + child runs ~$1.00 —"], "The cost of 2 runs in this tree cannot be computed.", 0],
  });
  await run({ tree_cost: null } as never);
  panel.state.children = [child("one", "completed", { cost: usd(1.1) })];
  await event("run_completed", { run_id: "r-running" });
  await settle(1000);
  expect([part("orchestration-tab", true), head()]).toEqual([
    [
      "<circle-check: Completed>",
      "[one <external-link>]‹Open one›",
      "pay ~$1.10",
      "1 child run Σ ~$1.10‹Sum of the children's tree costs (grandchildren included)›",
    ],
    "[<arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript› [on <network> Orchestration 1‹1 finished child run›]‹Child runs›",
  ]);
  panel.state.children = [];
  await event("node_started");
  await settle(1000);
  expect(head()).toEqual("[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›");
});

it("the children are read again on what concerns them, and on a clock while the stream is down (ADR-0084)", async () => {
  await open();
  panel.state.children = [child("c1", "running")];
  const start = reads();
  const heard: Record<string, number> = {};
  const on = async (name: string, kind: string, over: object) => {
    const before = reads();
    await event(kind, over);
    await settle(1000);
    heard[name] = reads() - before;
  };
  await on("a stranger ends", "run_completed", { run_id: "c1" });
  await on("a stranger's child starts", "run_started", { run_id: "x", payload: { parent_run_id: "r9" } });
  await on("a run starts under this one", "run_started", { run_id: "c1", payload: { parent_run_id: "r1" } });
  await on("the child ends", "run_completed", { run_id: "c1" });
  await on("another stranger ends", "run_completed", { run_id: "x" });
  await on("someone waits, anywhere", "node_awaiting_user", { run_id: "x" });
  await on("the wait is over", "node_resumed", { run_id: "x" });
  await on("this run moves", "node_completed", {});
  // What the daemon says of something else than a Run is for the others who listen: they hear it.
  const before = reads();
  const others: string[] = [];
  const leave = subscribe((msg) => void others.push(msg.type));
  await panel.emit({ type: "trigger_fired" });
  await settle(1000);
  leave();
  heard["a trigger fires"] = reads() - before;
  expect([start, others, heard]).toEqual([
    1,
    ["trigger_fired"],
    {
      "a stranger ends": 0,
      "a stranger's child starts": 0,
      "a run starts under this one": 1,
      "the child ends": 1,
      "another stranger ends": 0,
      "someone waits, anywhere": 1,
      "the wait is over": 1,
      "this run moves": 1,
      "a trigger fires": 0,
    },
  ]);
  // Nothing said: one read every 30 s all the same.
  const quiet = reads();
  await settle(60_000);
  expect(reads()).toBe(quiet + 2);
  // A read that fails keeps what is on screen.
  panel.on("GET /runs/*/children", refused("no"));
  await on("refused", "run_completed", { run_id: "c1" });
  await tab(/^Orchestration/);
  expect(rows()).toHaveLength(1);
  panel.on("GET /runs/*/children", () => ({ run_id: "r1", nodes: [{ node_id: null, children: [child("s", "running")] }, { node_id: "test", children: [child("t", "running")] }, { node_id: "impl", children: panel.state.children }] }));
  // The stream down: every 3 s.
  panel.socket("/ws").end();
  panel.refuses = () => true;
  await settle(3000);
  const down = reads();
  await settle(9000);
  expect(reads() - down).toBe(3);
  expect(rows()).toHaveLength(1);
});

it("the « N runs » of the node's card opens its children, once, on this node of this Run alone", async () => {
  const ask = async (run: string, node: string) => (act(() => useOrchestrationFocus.getState().open(run, node)), settled());
  const { reopen, close } = await open();
  panel.state.children = [child("c1", "running")];
  await event("run_started", { run_id: "c1", payload: { parent_run_id: "r1" } });
  await settle(1000);
  const on = () => /\[on [^\]]*\]/.exec(head())![0];
  await ask("r1", "test");
  await ask("r2", "impl");
  expect(on()).toContain("I/O");
  await ask("r1", "impl");
  expect(on()).toContain("Orchestration");
  await tab(/^I\/O/);
  expect(on()).toContain("I/O");
  await ask("r1", "impl");
  expect(on()).toContain("Orchestration");
  await reopen();
  expect(on()).toEqual("[on <arrow-left-right> I/O]");
  // The card of a node not chosen yet: its panel opens there.
  await close();
  await ask("r1", "impl");
  await reopen();
  expect(on()).toContain("Orchestration");
});

it("a node made to orchestrate has the tab before its first child", async () => {
  const { node } = await open({ def: { orchestrator: true } });
  await tab(/^Orchestration/);
  expect([part("orchestration-empty", true), head()]).toEqual([
    ["<git-fork> No child run yet", "‹The agent creates them with pdo run create›"],
    "[<arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript› [on <network> Orchestration]‹Child runs›",
  ]);
  await node({ status: "completed", completed_at: at("10:00") });
  await tab(/^Orchestration/);
  expect(part("orchestration-empty", true)).toEqual(["<git-fork> No child run"]);
  // Its cost is not known yet: a dash, not nothing.
  panel.state.children = [child("c1", "running")];
  await event("run_started", { run_id: "c1", payload: { parent_run_id: "r1" } });
  await settle(1000);
  expect(foot()).toEqual(["pay —", "1 child run Σ —‹Sum of the children's tree costs (grandchildren included)›"]);
});

it("a node that created nothing has no such tab, though another of its Run did", async () => {
  await open();
  panel.on("GET /runs/*/children", () => ({ run_id: "r1", nodes: [{ node_id: "test", children: [child("t", "running")] }] }));
  await event("run_started", { run_id: "t", payload: { parent_run_id: "r1" } });
  await settle(1000);
  expect([reads(), head()]).toEqual([2, "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›"]);
});
