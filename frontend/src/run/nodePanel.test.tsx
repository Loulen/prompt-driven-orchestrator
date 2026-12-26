import { act, fireEvent, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import type { NodeState } from "../shared/generated/NodeState";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import { type Asked, later, settle, Status } from "../test/daemon";
import { banners, aroundEachPanel, at, click, hint, iteration, key, look, open, panel, part, press, sent, settled, copied } from "../test/nodePanel";
import { clickBackdrop } from "../test/clickBackdrop";
import { undoes } from "../test/runs";
import { useNodeLinkFocus } from "./store/nodeLinkFocus";

/** The node panel of a Run: the life of a node, its iterations, and the gestures on it. */
aroundEachPanel();

const header = (titles = false) => part("node-detail-header", titles);
const controls = () => part("node-controls")[0];
/** The window on screen, and the action that destroys something. */
const dialog = () => [...look(screen.getByRole("dialog")), `danger: ${screen.getByRole("dialog").querySelector(".d-btn--danger")?.textContent}`];
/** Answer the window: its action, its Cancel. */
const answer = async (name: string) => (fireEvent.click(screen.getAllByRole("button", { name }).at(-1)!), settled());
const terminals = () => panel.sockets.filter((s) => s.path.startsWith("/sessions/")).map((s) => `${s.path.split("/")[2]}${s.closedWith === null ? "" : ` closed ${s.closedWith}`}`);
const menu = async () => (fireEvent.click(screen.getByRole("button", { name: /^Iteration/ })), await settled(), look(screen.getByRole("menu")));
const link = async (iter: number | null, nodeId = "impl", runId = "r1") => (act(() => useNodeLinkFocus.getState().open(runId, nodeId, iter)), settled());

it("a node is started by hand, waits for a slot, runs and ends under the reader's eyes", async () => {
  const { node } = await open({ node: { status: "pending", iter: 0, started_at: null } });
  expect(look(document.body, true)).toEqual([
    "<circle: Pending> Pending",
    "Implement‹Implement · impl›",
    "[<copy> Copy node id]",
    "[<play> Start] [off <square> Stop]",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "<lock> no session",
    "Not started yet",
    "---",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<chevron-down> Properties]",
    "Status‹Status› <circle: Pending>Pending‹Pending›",
    "[<chevron-right> Prompt]",
  ]);
  panel.on("POST /runs/*/nodes/*/start", new Status(409, { error: "the Run is completed: resume the run first" }));
  await press("Start");
  expect(part("action-verdict", true)).toEqual([
    "<circle-x> Start refused — the Run is completed: resume the run first‹Start refused · the Run is completed: resume the run first›",
  ]);
  panel.on("POST /runs/*/nodes/*/start", { ok: true, iter: 1 });
  await press("Start");
  expect(part("action-verdict")).toEqual(["(no action-verdict)"]);
  expect(sent()).toEqual(["POST /runs/r1/nodes/impl/start", "POST /runs/r1/nodes/impl/start"]);
  expect(terminals()).toEqual([]);

  await node({ status: "waiting" });
  expect([...header(), ...part("pending-placeholder")]).toEqual([
    "<hourglass: Waiting> Waiting",
    "Implement",
    "[<copy> Copy node id]",
    "[off <square> Stop]",
    "<lock> no session",
    "Waiting for a free session slot",
  ]);
  expect(terminals()).toEqual([]);

  await node({ status: "running", iter: 1, started_at: at("09:59"), iterations: [iteration(1, { status: "running", started_at: at("09:59"), completed_at: null })] });
  expect(header(true)).toEqual([
    "<loader-circle: Running> Running",
    "Implement‹Implement · impl›",
    "<repeat> Iteration 1‹Iteration› [1m 0s total] [<copy> Copy node id]",
    "[<rotate-ccw> Retry] [<square> Stop]",
  ]);
  expect(terminals()).toEqual(["pdo-r1-impl-iter-1"]);
  await settle(61_000);
  expect(header()[2]).toEqual("<repeat> Iteration 1 [2m 1s total] [<copy> Copy node id]");

  await node({ status: "completed", completed_at: at("10:01:30"), iterations: [iteration(1, { started_at: at("09:59"), completed_at: at("10:01:30") })] });
  expect(look(document.body, true)).toEqual([
    "<circle-check: Completed> Completed",
    "Implement‹Implement · impl›",
    "<repeat> Iteration 1‹Iteration› [2m 30s total] [<copy> Copy node id]",
    "[<rotate-ccw> Retry] [off <square> Stop]",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "[off <file-up> This node has no live session: files can only be imported into a node that is running.] [off <copy> Copy selection] [<maximize2> Expand terminal] [<external-link> Detach to OS terminal]",
    "<circle-check: Completed> Add a cart › Implement <repeat> Iteration 1‹Iteration› [<terminal> tmux session: pdo-r1-impl-iter-1 (click to copy, for tmux attach -t)] connected",
    "---",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<chevron-down> Properties]",
    "Status‹Status› <circle-check: Completed>Completed‹Completed›",
    "Session‹Session› pdo-r1-impl-iter-1‹pdo-r1-impl-iter-1›",
    "Started‹Started› 2 min ago",
    "Ended‹Ended› just now",
    "[<chevron-right> Prompt]",
  ]);
  await settle(5000);
  expect(header()[2]).toEqual("<repeat> Iteration 1 [2m 30s total] [<copy> Copy node id]");
});

it("Stop asks first, says what is lost, and is sent once confirmed", async () => {
  await open();
  await press("Stop");
  expect(dialog()).toEqual([
    "Stop node Implement?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "Ends its agent session[<info> Ends this conversation]",
    "Implement",
    "[Cancel] [Stop]",
    "danger: Stop",
  ]);
  // The node named stands out from the sentence.
  expect(document.querySelector(".d-confirm__target")?.textContent).toBe("Implement");
  expect(document.activeElement).toHaveTextContent("Stop");
  expect(await hint(screen.getByRole("button", { name: "Ends this conversation" }))).toEqual([
    "Ends this conversationRetry starts a fresh agent. Depending on the harness, you can still resume this conversation by hand in the run's worktree (e.g. claude --resume) until the run is archived.",
  ]);
  // Escape closes the tooltip it says it in, then the window.
  const info = screen.getByRole("button", { name: "Ends this conversation" });
  act(() => info.focus());
  await settle(300);
  expect(screen.queryAllByRole("tooltip")).toHaveLength(1);
  await key({ key: "Escape" }, info);
  await settled();
  expect([screen.queryAllByRole("tooltip"), screen.queryAllByRole("dialog").length]).toEqual([[], 1]);
  for (const leave of [() => answer("Cancel"), () => key({ key: "Escape" }), async () => clickBackdrop(screen.getByRole("dialog"))]) {
    if (!screen.queryByRole("dialog")) await press("Stop");
    await leave();
    await settled();
    expect(screen.queryByRole("dialog")).toBeNull();
  }
  expect(sent()).toEqual([]);
  await press("Stop");
  await answer("Stop");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(sent()).toEqual(["POST /runs/r1/nodes/impl/stop"]);
  // A Stop that fails says why, in a toast.
  panel.on("POST /runs/*/nodes/*/stop", new Status(403, { error: "operation_refused", reason: "policy", sentence: "Only an owner stops a node" }));
  await press("Stop");
  await answer("Stop");
  const toasts = () => look(document.body).filter((line) => /Dismiss/.test(line));
  expect(toasts()).toEqual(["<circle-alert> Stopping node failed: Only an owner stops a node [<x> Dismiss]"]);
  await press("Dismiss");
  panel.on("POST /runs/*/nodes/*/stop", new Status(500, { message: "tmux is gone" }));
  await press("Stop");
  await answer("Stop");
  expect([toasts(), ...part("action-verdict")]).toEqual([
    ["<circle-alert> Stopping node failed: tmux is gone [<x> Dismiss]"],
    "(no action-verdict)",
  ]);
  await press("Dismiss");
  panel.down = true;
  await press("Stop");
  await answer("Stop");
  expect(toasts()).toEqual(["<circle-alert> Stopping node failed: could not reach localhost:3000 (Failed to fetch). [<x> Dismiss]"]);
  panel.down = false;
});

it("Restart clean is there for an isolated node at work, asks first, and says its refusal", async () => {
  const { node } = await open({ node: { iter: 2, isolated_worktree: true, iterations: [iteration(1), iteration(2, { status: "running", completed_at: null })] } });
  expect(controls()).toEqual("<icon> [<rotate-ccw> Retry] [<refresh-cw> Restart clean] [<square> Stop]");
  expect(screen.getByTestId("node-review-shortcut").getAttribute("href")).toEqual("/runs/r1/review?from=tip&to=live%3Aimpl");
  await press("Restart clean");
  expect(dialog()).toEqual([
    "Restart node Implement?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "Ends its session, restarts clean",
    "Implement",
    "[Cancel] [Restart]",
    "danger: Restart",
  ]);
  await answer("Cancel");
  expect(sent()).toEqual([]);
  panel.on("POST /runs/*/commands", new Status(409, { message: "The iteration is over" }));
  await press("Restart clean");
  await answer("Restart");
  expect(sent()).toEqual(['POST /runs/r1/commands {"kind":"restart_node","node_id":"impl","iter":2}']);
  expect(part("action-verdict")).toEqual(["<circle-x> Restart refused — The iteration is over"]);
  await node({ status: "awaiting_user" });
  expect(controls()).toEqual("<icon> [off <square> Stop]");
  await node({ isolated_worktree: false, status: "running" });
  expect(controls()).toEqual("[<rotate-ccw> Retry] [<square> Stop]");
});

it("Retry asks when it ends a session or resets nodes downstream, else it goes at once", async () => {
  const resets = (...undone: Parameters<typeof undoes>) => panel.on("GET /runs/*/nodes/*/retry/preview", undoes(...undone));
  /** What the window says a Retry undoes, closed again. */
  const lost = async (...undone: Parameters<typeof undoes>) => {
    resets(...undone);
    await press("Retry");
    const lines = dialog().slice(2, -3);
    await answer("Cancel");
    return lines;
  };
  const { node } = await open();
  await press("Retry");
  expect(dialog()).toEqual([
    "Retry node Implement?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "Ends its live session",
    "Implement",
    "[Cancel] [Retry]",
    "danger: Retry",
  ]);
  expect(panel.asked(/preview/)).toEqual(["GET /runs/r1/nodes/impl/retry/preview"]);
  await answer("Cancel");
  // The daemon counts the sessions it ends: the node's own, then those after it, whether they wrote something or not (CORE-715).
  expect([await lost(1), await lost(0, "impl 1"), await lost(0, "impl 1", "test 1")]).toEqual([
    ["Ends its live session", "Resets 1 downstream node"],
    ["Ends its live session"],
    ["Ends its live session", "Ends 1 downstream session"],
  ]);
  await node({ status: "completed", completed_at: at("10:00") });
  expect([await lost(0, "test 1"), await lost(1, "test 1", "impl 2", "test 3"), await lost(0, "impl 1", "impl 2", "impl 3")]).toEqual([
    ["Ends 1 downstream session"],
    ["Ends its live session", "Ends 2 downstream sessions", "Resets 1 downstream node"],
    ["Ends its 3 live sessions"],
  ]);
  resets(3);
  await press("Retry");
  expect(dialog().slice(2, 4)).toEqual(["Resets 3 downstream nodes", "Implement"]);
  await key({ key: "Escape" });
  await settled();
  expect(sent()).toEqual([]);
  await press("Retry");
  await answer("Retry");
  expect(sent()).toEqual(["POST /runs/r1/nodes/impl/retry"]);
  expect(screen.queryByRole("dialog")).toBeNull();

  resets(0);
  for (const status of ["completed", "failed", "stopped", "stale", "interrupted", "skipped"] as NodeStatus[]) {
    await node({ status });
    fireEvent.click(screen.getByTestId("play-retry-btn"));
    await settled();
    expect(screen.queryByRole("dialog"), status).toBeNull();
  }
  expect(sent()).toHaveLength(7);
});

it("a Retry refused says why at the gesture, until the next one goes through", async () => {
  await open({ node: { status: "failed", completed_at: at("09:55"), failure_reason: "boom" } });
  const verdicts: string[][] = [];
  const retry = async () => (await answer("Retry"), verdicts.push(part("action-verdict")));
  panel.on("GET /runs/*/nodes/*/retry/preview", new Status(500, { error: "no preview" }));
  await retry();
  panel.on("GET /runs/*/nodes/*/retry/preview", undoes());
  panel.on("POST /runs/*/nodes/*/retry", new Status(409, { message: "Resume the run first" }));
  await retry();
  panel.on("POST /runs/*/nodes/*/retry", { ok: true, iter: 2, invalidated: [] });
  await retry();
  expect(verdicts).toEqual([
    ["<circle-x> Retry refused — no preview"],
    ["<circle-x> Retry refused — Resume the run first"],
    ["(no action-verdict)"],
  ]);
  expect(sent()).toEqual(["POST /runs/r1/nodes/impl/retry", "POST /runs/r1/nodes/impl/retry"]);
});

it("the node of a lost Runner is relaunched, and the page says when its conversation was not resumed (CORE-528)", async () => {
  await open({ node: { status: "interrupted", completed_at: at("09:55"), failure_reason: "runner_lost: Runner aws-1 stopped answering", iterations: [iteration(1, { status: "interrupted", started_at: at("09:50"), completed_at: at("09:55") })] } });
  expect(controls()).toEqual("[<rotate-ccw> Relaunch] [off <square> Stop]");
  expect(part("interrupted-banner", true)).toEqual([
    "<circle-question-mark> Runner lost — work after the last turn end lost‹Runner lost · the work after the node's last turn end is lost · Relaunch resumes the node from there, on the Runner its provider gives the Run› [<rotate-ccw>Relaunch]",
    "Runner aws-1 stopped answering",
  ]);
  panel.on("GET /runs/*/nodes/*/retry/preview", undoes(2));
  panel.on("POST /runs/*/nodes/*/retry", { ok: true, iter: 2, invalidated: [], mechanism: "restart_with_artifacts", reason: "no session file: the harness wrote none: claude 2.1" });
  await answer("Relaunch");
  expect(dialog()).toEqual([
    "Relaunch node Implement?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "Resets 2 downstream nodes",
    "Implement",
    "[Cancel] [Relaunch]",
    "danger: Relaunch",
  ]);
  await answer("Relaunch");
  expect(look(document.querySelector("[data-testid='toaster']") ?? document.body, true).slice(-4)).toEqual([
    "Started‹Started› 10 min ago",
    "Ended‹Ended› 5 min ago",
    "[<chevron-right> Prompt]",
    "<info> Conversation not resumed: no session file‹Conversation not resumed: no session file: the harness wrote none: claude 2.1› [<x> Dismiss]‹Dismiss›",
  ]);
});

it("a conversation not resumed for a plain reason says it whole, one that was says nothing", async () => {
  await open({ node: { status: "failed", completed_at: at("09:55") } });
  const toasts = () => look(document.body).filter((line) => line.includes("Dismiss"));
  const again = async (reason?: string) => {
    panel.on("POST /runs/*/nodes/*/retry", { ok: true, iter: 2, invalidated: [], reason });
    await answer("Retry");
    return toasts();
  };
  expect([await again(), await again("the harness has no resume")]).toEqual([[], ["<info> Conversation not resumed: the harness has no resume [<x> Dismiss]"]]);
});

it("the iterations: the last one first, each with its duration, in the mode the reader chose", async () => {
  const { node, reopen } = await open({
    node: {
      iter: 3, status: "awaiting_user", awaiting: { cause: "declared", since: at("09:58") }, harness: "claude",
      cost: { usd: 1.5, partial: false, form: "derived", reported_in_usd: false, executions: 2, readable_executions: 2, unavailable_reasons: [] },
      iterations: [iteration(1, { waited_ms: 65_000 }), iteration(3, { status: "awaiting_user", started_at: null, completed_at: null, waited_ms: 60_400, open_wait_since: at("09:58") })],
    },
  });
  expect(header(true)).toEqual([
    "<circle-question-mark: Awaiting you> Awaiting you",
    "Implement‹Implement · impl›",
    "<icon>‹claude · frozen at spawn› [<repeat> Iteration 3/3 <chevron-down>]‹Iteration› [10m 0s total] · ~$1.50‹Estimate from local Claude Code token usage × public list prices — not an invoice. Covers 2 executions of this node.› [<copy> Copy node id]",
    "[off <square> Stop]",
  ]);
  expect(screen.getByRole("button", { name: "Iteration 3 of 3" })).toBeEnabled();
  const duration = () => screen.getByTestId("iteration-duration");
  expect(await hint(duration())).toEqual([
    "Started09:50:00Ended—›Total10m 0sActive7m 0sWaiting3m 0sActive paused: waiting for youClick to show active time",
  ]);
  // A steady dot while the node waits, a pulsing one while it runs, none once it is over.
  const dots = [screen.getByTestId("iteration-duration-dot").dataset.st];
  await click("iteration-duration");
  await settle(3000);
  expect(header()[2]).toEqual("<icon> [<repeat> Iteration 3/3 <chevron-down>] [7m 0s active] · ~$1.50 [<copy> Copy node id]");
  expect(await hint(duration())).toEqual([
    "Started09:50:00Ended—Total10m 3s›Active7m 0sWaiting3m 3sActive paused: waiting for youClick to show total time",
  ]);
  expect(await menu()).toEqual([
    "[<circle-question-mark: Awaiting you> <repeat> Iteration 3/3 7m 0s active]",
    "[<circle-check: Completed> <repeat> Iteration 1/3 1m 0s active]",
  ]);
  fireEvent.click(screen.getByTestId("iter-option-1"));
  await settled();
  expect(look(document.body, true)).toEqual([
    "<circle-question-mark: Awaiting you> Awaiting you",
    "Implement‹Implement · impl›",
    "<icon>‹claude · frozen at spawn› [<repeat> Iteration 1/3 <chevron-down>]‹Iteration› [1m 0s active] · ~$1.50‹Estimate from local Claude Code token usage × public list prices — not an invoice. Covers 2 executions of this node.› [<copy> Copy node id]",
    "[off <square> Stop]",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "[off <file-up> Only the current iteration (iter 3) has a live session: switch to it to import files.] [off <copy> Copy selection] [<maximize2> Expand terminal]",
    "<circle-question-mark: Awaiting you> Add a cart › Implement <repeat> Iteration 1‹Iteration› [<terminal> tmux session: pdo-r1-impl-iter-1 (click to copy, for tmux attach -t)] no pane kept",
    "---",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<chevron-down> Properties]",
    "Status‹Status› <circle-check: Completed>Completed‹Completed›",
    "Agent‹Agent› claude‹claude›",
    "Session‹Session› pdo-r1-impl-iter-1‹pdo-r1-impl-iter-1›",
    "Started‹Started› 9 h ago",
    "Ended‹Ended› 8 h ago",
    "Cost‹Cost› ~$1.50 · 2×‹Estimate from local Claude Code token usage × public list prices — not an invoice. Covers 2 executions of this node.›",
    "[<chevron-right> Prompt]",
  ]);
  expect(await hint(duration())).toEqual(["Started01:00:00Ended01:02:05Total2m 5s›Active1m 0sWaiting1m 5sClick to show total time"]);
  expect(terminals()).toEqual(["pdo-r1-impl-iter-3 closed 1000"]);
  expect(panel.asked(/iter-?=?1$/)).toEqual([
    "GET /runs/r1/nodes/impl/pane?iter=1",
    "GET /runs/r1/nodes/impl/prompt?iter=1",
    "GET /runs/r1/nodes/impl/io?iter=1",
  ]);

  // The choice of the reader stays, whatever the node does next, and the mode is the device's.
  await node({ iter: 4, status: "running", awaiting: undefined, iterations: [iteration(1), iteration(3), iteration(4, { status: "running", completed_at: null })] });
  expect(header()[2]).toEqual("<icon> [<repeat> Iteration 1/4 <chevron-down>] [2m 5s active] · ~$1.50 [<copy> Copy node id]");
  dots.push(screen.queryByTestId("iteration-duration-dot")?.dataset.st);
  await reopen();
  dots.push(screen.getByTestId("iteration-duration-dot").dataset.st);
  expect(dots).toEqual(["awaiting", undefined, "running"]);
  expect((await hint(duration()))[0]).toContain("Endedrunning");
  expect(header()[2]).toEqual("<icon> [<repeat> Iteration 4/4 <chevron-down>] [6h 0m active] · ~$1.50 [<copy> Copy node id]");
  expect(localStorage.getItem("pdo.ui.nodeDurationMode")).toBe('"active"');
  await click("iteration-duration");
  expect(header()[2]).toContain(" total] ");
});

it("a link to an iteration shows it, a link to none follows the node, and so does a Retry (CORE-203, CORE-400)", async () => {
  const ran = [iteration(1), iteration(2, { status: "failed" })];
  const { node, props } = await open({ node: { iter: 2, status: "failed", iterations: ran } });
  const shown: string[] = [];
  const now = () => shown.push(header()[2].split("]")[0]);
  now();
  await link(1);
  now();
  await link(7);
  now();
  await link(2, "test");
  await link(2, "impl", "r2");
  now();
  await answer("Retry");
  now();
  await node({ iter: 3, status: "running", iterations: [...ran, iteration(3, { status: "running", completed_at: null })] });
  now();
  await link(1);
  await link(null);
  now();
  expect(shown).toEqual([
    "[<repeat> Iteration 2/2 <chevron-down>",
    "[<repeat> Iteration 1/2 <chevron-down>",
    "[<repeat> Iteration 1/2 <chevron-down>",
    "[<repeat> Iteration 1/2 <chevron-down>",
    "[<repeat> Iteration 2/2 <chevron-down>",
    "[<repeat> Iteration 3/3 <chevron-down>",
    "[<repeat> Iteration 3/3 <chevron-down>",
  ]);
  // Followed once: the reader's own choice stays, whatever the node does next.
  await link(1);
  await menu();
  fireEvent.click(screen.getByTestId("iter-option-2"));
  await settled();
  // Each read of the Run is a list of its own.
  await node({ sessions: 2, iterations: [...ran, iteration(3, { status: "running", completed_at: null })] } as never);
  expect(header()[2]).toContain("Iteration 2/3");
  // The link came before the panel: it opens on it.
  await props({ selectedNodeId: null });
  await link(1);
  await props({ selectedNodeId: "impl" });
  expect(header()[2]).toContain("Iteration 1/3");
  // An older iteration has no session to import into, nor a completion to give.
  await link(2);
  expect(look(document.body).slice(3, 12)).toEqual([
    "[<rotate-ccw> Retry] [<square> Stop]",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "[off <file-up> Only the current iteration (iter 3) has a live session: switch to it to import files.] [off <copy> Copy selection] [<maximize2> Expand terminal]",
    "<loader-circle: Running> Add a cart › Implement <repeat> Iteration 2 [<terminal> tmux session: pdo-r1-impl-iter-2 (click to copy, for tmux attach -t)] no pane kept",
    "---",
    "[on <arrow-left-right> I/O] [<message-square> Transcript]",
    "[<chevron-down> Properties]",
    "Status <circle-x: Failed>Failed",
    "Session pdo-r1-impl-iter-2",
  ]);
});

it("a node that runs once per item of a list has the Retry of the item on screen, and stays on it (CORE-644)", async () => {
  const items = (status: NodeStatus, ...laps: NodeStatus[]) => ({ status, iter: laps.length, completed_at: null, iterations: laps.map((lap, i) => iteration(i + 1, { status: lap, ...(lap === "running" ? { completed_at: null } : {}) })) });
  const fan = { collection_states: { fan: { region_id: "fan", total_items: 3, done: false, entry: "impl", members: ["impl"] } } } as never;
  const { node } = await open({ run: fan, node: items("running", "completed", "running", "running") });
  const now = () => header()[2].split("]")[0];
  const asked = () => panel.asked(/\/retry/).splice(seen);
  let seen = 0;
  const pick = async (iter: number) => (await menu(), fireEvent.click(screen.getByTestId(`iter-option-${iter}`)), settled());
  // The item on screen is over: nothing of it is lost, though others are at work.
  await pick(1);
  await press("Retry");
  expect([screen.queryByRole("dialog"), asked(), now()]).toEqual([
    null,
    ["GET /runs/r1/nodes/impl/retry/preview?iter=1", 'POST /runs/r1/nodes/impl/retry {"iter":1}'],
    "[<repeat> Iteration 1/3 <chevron-down>",
  ]);
  // It runs again behind the last one, the node's own status standing still: what it reads and writes is read again.
  const reads = () => panel.asked(/io\?iter=1$/).length;
  const before = reads();
  await node(items("running", "running", "running", "running"));
  expect(reads()).toBeGreaterThan(before);
  // The item asked about is the one replayed, even when another one came on screen meanwhile.
  seen = panel.asked(/\/retry/).length;
  await press("Retry");
  expect(dialog().slice(0, 4)).toEqual(["Retry node Implement?", "[100%] [<maximize2> Expand] [<x> Close]", "Ends its live session", "Implement"]);
  await link(2);
  await answer("Retry");
  expect([asked().at(-1), now()]).toEqual(['POST /runs/r1/nodes/impl/retry {"iter":1}', "[<repeat> Iteration 1/3 <chevron-down>"]);
  // The banner of a dead item stays when a live one is on screen: its Reopen is the dead one's.
  await node(items("interrupted", "completed", "interrupted", "completed"));
  await pick(3);
  seen = panel.asked(/\/retry/).length;
  await click("interrupted-reopen-btn");
  expect([asked(), now()]).toEqual([
    ["GET /runs/r1/nodes/impl/retry/preview?iter=2", 'POST /runs/r1/nodes/impl/retry {"iter":2}'],
    "[<repeat> Iteration 2/3 <chevron-down>",
  ]);
});

it("a lap whose launch failed is on screen with nothing of the lap before, and the panel follows it once it starts (CORE-684)", async () => {
  const lost: Partial<NodeState> = { iter: 2, status: "interrupted", started_at: at("01:00"), completed_at: at("01:02:05"), failure_reason: "no Runner took it", iterations: [iteration(1)] };
  const report = (iter: number) => ({ outputs: [{ port: "report", repeated: false, port_type: "markdown" as const, files: [{ path: `impl/iter-${iter}/report/output.md`, exists: true, size: 12, frontmatter: null }], missing: false }] });
  const { node, reopen } = await open({ node: lost, io: report });
  panel.on("GET /runs/*/artifact", ({ query }: Asked) => `Read ${query.path}`);
  // Neither the dates nor the length of the lap before.
  expect(look(document.body, true).filter((line) => !/report/.test(line))).toEqual([
    "<circle-slash: Interrupted> Interrupted",
    "Implement‹Implement · impl›",
    "[<repeat> Iteration 2/2 <chevron-down>]‹Iteration› [<copy> Copy node id]",
    "[<rotate-ccw> Retry] [off <square> Stop]",
    "<circle-question-mark> Session died‹Session died› [<rotate-ccw>Reopen]",
    "no Runner took it",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "[<lock> Add a cart › Implement‹pdo-r1-impl-iter-2› ended <chevron-down>]‹Show the terminal›",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<chevron-down> Outputs 1]",
    "[<chevron-down> Properties]",
    "Status‹Status› <circle-slash: Interrupted>Interrupted‹Interrupted›",
    "Session‹Session› pdo-r1-impl-iter-2‹pdo-r1-impl-iter-2›",
    "[<chevron-right> Prompt]",
  ]);
  expect(await menu()).toEqual(["[<circle-slash: Interrupted> <repeat> Iteration 2/2]", "[<circle-check: Completed> <repeat> Iteration 1/2 2m 5s total]"]);
  await key({ key: "Escape" });
  // The reader goes through its laps, this one included.
  await click("port-row-open");
  expect(look(screen.getByRole("dialog"))[0]).toContain("iter 2 of 2");
  await press(/^Close/);
  // Started again from a terminal or another browser: the folded bar no longer says « ended ».
  const folded = () => part("term-restore")[0] !== "(no term-restore)";
  const running: Partial<NodeState> = { status: "running", failure_reason: null, started_at: at("09:59"), completed_at: null, iterations: [iteration(1), iteration(2, { status: "running", started_at: at("09:59"), completed_at: null })] };
  const states = [folded()];
  await node(running);
  states.push(folded());
  expect(terminals()).toEqual(["pdo-r1-impl-iter-2"]);
  await node({ status: "completed", completed_at: at("10:00"), iterations: [iteration(1), iteration(2, { started_at: at("09:59"), completed_at: at("10:00") })] });
  states.push(folded());
  // The reader stands on the lap before, whose session did end: its terminal stays folded.
  await reopen(lost);
  await menu();
  fireEvent.click(screen.getByTestId("iter-option-1"));
  await settled();
  await node(running);
  states.push(folded());
  expect(states).toEqual([true, false, false, true]);
});

it("a gesture the caller may not make stays, greyed, with the sentence of the refusal (CORE-205)", async () => {
  const denied = Object.fromEntries(["stop", "retry", "start", "mark_node_done", "release_completion", "kill_node", "restart_node"].map((g) => [g, `No ${g} for you`]));
  const { node } = await open({ denied, io: { outputs: [{ port: "out", repeated: false, files: [], missing: true }] }, node: { isolated_worktree: true, iterations: [iteration(1, { status: "running", completed_at: null, interactive: true })] } });
  expect(panel.asked(/authorize/)).toHaveLength(1);
  const said = async () => {
    const all: string[] = [];
    for (const b of document.querySelectorAll<HTMLElement>('[aria-disabled="true"]')) {
      const [why] = await hint(b);
      if (why) all.push(why);
      fireEvent.click(b);
    }
    return all;
  };
  expect(await said()).toEqual([
    "RetryNo retry for you",
    "Restart cleanNo restart_node for you",
    "StopNo stop for you",
    "No mark_node_done for you",
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Approve options" }));
  await settled();
  expect(look(screen.getByRole("menu"), true)).toEqual(["[off <lock-open> Auto-approve when ready]"]);
  await key({ key: "Escape" });
  await node({ status: "stale" });
  expect(await said()).toEqual(["RetryNo retry for you", "StopNo stop for you", "No kill_node for you", "No restart_node for you"]);
  await node({ status: "pending", iter: 0 });
  expect(await said()).toEqual(["StartNo start for you", "StopNo stop for you"]);
  await node({ status: "failed", iter: 1 });
  expect(await said()).toEqual(["RetryNo retry for you", "StopNo stop for you", "No retry for you", "No mark_node_done for you"]);
  await node({ status: "interrupted" });
  expect(await said()).toEqual(["RetryNo retry for you", "StopNo stop for you", "No retry for you"]);
  await settled();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(sent()).toEqual([]);

  // Back on the page, the rights are asked again: a failure keeps the last answer, a late answer does not win over a newer one.
  await node({ status: "running" });
  const back = async () => (act(() => void window.dispatchEvent(new Event("focus"))), settled());
  const stop = () => screen.getByTestId("stop-btn").getAttribute("aria-disabled");
  panel.down = true;
  await back();
  expect([stop(), panel.asked(/authorize/).length]).toEqual(["true", 2]);
  panel.down = false;
  panel.state.denied = {};
  await back();
  expect(stop()).toBeNull();
  const all = (decision: object) => ({ body }: Asked) => ({ decisions: (body as { operations: unknown[] }).operations.map(() => decision) });
  let release = () => {};
  panel.on("POST /authorize", (asked: Asked) => new Promise((resolve) => (release = () => resolve(all({ decision: "deny", reason: "policy", sentence: "Late" })(asked)))));
  await back();
  panel.on("POST /authorize", all({ decision: "allow" }));
  await back();
  release();
  await settled();
  expect(stop()).toBeNull();
});

it("a stale node of an old Run is stopped or restarted from its banner", async () => {
  await open({ node: { status: "stale", iter: 2, iterations: [iteration(1), iteration(2, { status: "stale", completed_at: null })] } });
  expect(look(document.body, true)).toEqual([
    "<clock: Stale> Stale",
    "Implement‹Implement · impl›",
    "[<repeat> Iteration 2/2 <chevron-down>]‹Iteration› [<copy> Copy node id]",
    "[<rotate-ccw> Retry] [off <square> Stop]",
    "<circle-arrow-right> Idle 2m+ — outputs incomplete‹Idle 2m+ · outputs incomplete› [<square>Stop] [<rotate-ccw>Retry]",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "[off <file-up> This node has no live session: files can only be imported into a node that is running.] [off <copy> Copy selection] [<maximize2> Expand terminal]",
    "<clock: Stale> Add a cart › Implement <repeat> Iteration 2‹Iteration› [<terminal> tmux session: pdo-r1-impl-iter-2 (click to copy, for tmux attach -t)] no pane kept",
    "---",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<chevron-down> Properties]",
    "Status‹Status› <clock: Stale>Stale‹Stale›",
    "Session‹Session› pdo-r1-impl-iter-2‹pdo-r1-impl-iter-2›",
    "Started‹Started› 8 h ago",
    "[<chevron-right> Prompt]",
  ]);
  const inBanner = (name: string) => fireEvent.click(screen.getByTestId(name));
  inBanner("stale-stop-btn");
  expect(dialog()).toEqual([
    "Stop stale node Implement?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "Marks it failed",
    "Implement",
    "[Cancel] [Stop]",
    "danger: Stop",
  ]);
  await answer("Cancel");
  inBanner("stale-stop-btn");
  await answer("Stop");
  inBanner("stale-retry-btn");
  expect(dialog().slice(0, 4)).toEqual([
    "Restart node Implement?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "Ends its session, restarts clean",
    "Implement",
  ]);
  await answer("Restart");
  expect(sent()).toEqual([
    "POST /runs/r1/commands {\"kind\":\"kill_node\",\"node_id\":\"impl\",\"iter\":2}",
    "POST /runs/r1/commands {\"kind\":\"restart_node\",\"node_id\":\"impl\",\"iter\":2}",
  ]);
  // The gesture is the iteration's on screen.
  await link(1);
  inBanner("stale-stop-btn");
  await answer("Stop");
  expect(sent().at(-1)).toBe('POST /runs/r1/commands {"kind":"kill_node","node_id":"impl","iter":1}');
});

it("an ended node opens on its outputs, its terminal folded; the bar and a Retry bring it back", async () => {
  const opened: Record<string, unknown> = {};
  const { node, reopen } = await open();
  for (const status of ["pending", "waiting", "running", "awaiting_user", "stale", "completed", "skipped", "failed", "stopped", "interrupted"] as NodeStatus[]) {
    panel.sockets.length = 0;
    await reopen({ status, completed_at: at("09:58") });
    opened[status] = [...part("term-restore"), ...part("pending-placeholder"), ...part("term-bar"), ...terminals()];
  }
  expect(opened).toEqual({
    "pending": ["(no term-restore)", "<lock> no session", "Not started yet", "(no term-bar)"],
    "waiting": ["(no term-restore)", "<lock> no session", "Waiting for a free session slot", "(no term-bar)"],
    "running": ["(no term-restore)", "(no pending-placeholder)", "(no term-bar)", "pdo-r1-impl-iter-1"],
    "awaiting_user": ["(no term-restore)", "(no pending-placeholder)", "(no term-bar)", "pdo-r1-impl-iter-1"],
    "stale": ["(no term-restore)", "(no pending-placeholder)", "(no term-bar)"],
    "completed": ["[<lock> Add a cart › Implement ended <chevron-down>]", "(no pending-placeholder)", "(no term-bar)"],
    "skipped": ["[<lock> Add a cart › Implement ended <chevron-down>]", "(no pending-placeholder)", "(no term-bar)"],
    "failed": ["[<lock> Add a cart › Implement ended <chevron-down>]", "(no pending-placeholder)", "(no term-bar)"],
    "stopped": ["[<lock> Add a cart › Implement ended <chevron-down>]", "(no pending-placeholder)", "(no term-bar)"],
    "interrupted": ["[<lock> Add a cart › Implement ended <chevron-down>]", "(no pending-placeholder)", "(no term-bar)"],
  });
  await reopen({ status: "completed" });
  expect(look(document.body, true)).toEqual([
    "<circle-check: Completed> Completed",
    "Implement‹Implement · impl›",
    "<repeat> Iteration 1‹Iteration› [8m 0s total] [<copy> Copy node id]",
    "[<rotate-ccw> Retry] [off <square> Stop]",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "[<lock> Add a cart › Implement‹pdo-r1-impl-iter-1› ended <chevron-down>]‹Show the terminal›",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<chevron-down> Properties]",
    "Status‹Status› <circle-check: Completed>Completed‹Completed›",
    "Session‹Session› pdo-r1-impl-iter-1‹pdo-r1-impl-iter-1›",
    "Started‹Started› 10 min ago",
    "Ended‹Ended› 2 min ago",
    "[<chevron-right> Prompt]",
  ]);
  await click("term-restore");
  expect([...part("term-restore"), ...terminals()]).toEqual(["(no term-restore)"]);

  await reopen();
  const { answer: preview, release } = later(undoes(1));
  panel.on("GET /runs/*/nodes/*/retry/preview", preview);
  await press("Retry");
  release();
  await settled();
  expect(part("term-restore")).not.toEqual(["(no term-restore)"]);
  await answer("Retry");
  await node({ status: "running", iter: 2, completed_at: null });
  expect([...part("term-restore"), ...terminals()]).toEqual(["(no term-restore)", "pdo-r1-impl-iter-2"]);
});

it("another Run's node of the same name has its own terminal", async () => {
  const { run } = await open({ node: { status: "completed", completed_at: at("09:58") } });
  expect(part("term-restore")).not.toEqual(["(no term-restore)"]);
  await run({ run_id: "r2", nodes: { ...panel.state.run.nodes, impl: { ...panel.state.run.nodes.impl!, status: "awaiting_user", completed_at: null } } });
  expect([...part("term-restore"), ...terminals()]).toEqual(["(no term-restore)", "pdo-r2-impl-iter-1"]);
});

it("an archived Run is only read", async () => {
  const { reopen } = await open({ run: { status: "archived" }, node: { status: "awaiting_user", isolated_worktree: true, delivery: { before: "a", after: "b" }, awaiting: { cause: "declared", since: at("09:58") }, iterations: [iteration(1, { status: "awaiting_user", completed_at: null, interactive: true })] } });
  expect(look(document.body, true)).toEqual([
    "<circle-question-mark: Awaiting you> Awaiting you",
    "Implement‹Implement · impl›",
    "<repeat> Iteration 1‹Iteration› [9h 0m total] [<copy> Copy node id]",
    "<circle-question-mark> Awaiting you‹Awaiting you · Reply in the terminal and press Enter to resume.› waiting 2 min",
    "Reply in the terminal and press Enter to resume.",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "[<lock> Add a cart › Implement‹pdo-r1-impl-iter-1› ended <chevron-down>]‹Show the terminal›",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<chevron-down> Properties]",
    "Status‹Status› <circle-question-mark: Awaiting you>Awaiting you‹Awaiting you›",
    "Worktree‹Worktree› isolated‹isolated›",
    "Session‹Session› pdo-r1-impl-iter-1‹pdo-r1-impl-iter-1›",
    "Started‹Started› 9 h ago",
    "[<chevron-right> Prompt]",
  ]);
  await press("Prompt");
  expect(part("prompt-section")).toEqual(["[<chevron-down> Prompt]", "Not preserved"]);
  expect(panel.asked(/prompt|io\?/)).toEqual(["GET /runs/r1/nodes/impl/io?iter=1"]);
  const reads: Record<string, number> = {};
  for (const status of ["pending", "completed"] as const) {
    const before = panel.asked(/io\?/).length;
    await reopen({ status });
    await settle(60_000);
    reads[status] = panel.asked(/io\?/).length - before;
  }
  expect(reads).toEqual({ pending: 1, completed: 3 });
});

it("what the header says of a node: its harness, its on-demand wait, its cost, its Review, its id to copy", async () => {
  const { node, run } = await open({ def: { on_demand: true, name: undefined }, node: { status: "pending", iter: 0, started_at: null } });
  expect(header(true)).toEqual([
    "<circle: On demand> On demand",
    "impl‹impl · impl›",
    "[<copy> Copy node id]",
    "[<play> Start] [off <square> Stop]",
  ]);
  await node({ status: "completed", iter: 2, started_at: at("09:00"), completed_at: at("09:01"), harness: "codex", delivery: { before: "a", after: "b" }, cost: { usd: null, partial: false, form: null, reported_in_usd: false, executions: 1, readable_executions: 0, unavailable_reasons: ["missing reading"] } });
  expect(header(true)).toEqual([
    "<circle-check: Completed> Completed",
    "impl‹impl · impl›",
    "C‹codex · frozen at spawn› <repeat> Iteration 2‹Iteration› [1m 0s total] · —‹Cost projected from attributed harness contributions. Cost unavailable: missing reading.› [<copy> Copy node id]",
    "<icon> [<rotate-ccw> Retry] [off <square> Stop]",
  ]);
  expect(screen.getByTestId("node-review-shortcut").getAttribute("aria-label")).toBe("Review this node's delivery");
  expect([screen.getByTestId("node-review-shortcut").getAttribute("href"), ...(await hint(screen.getByTestId("node-review-shortcut")))]).toEqual([
    "/runs/r1/review?from=node%3Aimpl%3A2%3Abefore&to=node%3Aimpl%3A2%3Aafter",
    "Review this node's delivery",
  ]);
  await click("copy-node-id");
  expect(copied).toEqual(["impl"]);
  expect(look(document.body).slice(-2)).toEqual(["[<chevron-right> Prompt]", "<circle-check> Copied [<x> Dismiss]"]);
  await press("Retry");
  expect(screen.queryByRole("dialog")).toBeNull();
  panel.on("GET /runs/*/nodes/*/retry/preview", undoes(1));
  await press("Retry");
  expect(dialog()).toEqual(["Retry node impl?", "[100%] [<maximize2> Expand] [<x> Close]", "Resets 1 downstream node", "impl", "[Cancel] [Retry]", "danger: Retry"]);
  await answer("Cancel");
  await run({ no_repo: true });
  expect(controls()).toEqual("[<rotate-ccw> Retry] [off <square> Stop]");
});

it("a node of an archived Run says how it ended, and offers no way to take it up again", async () => {
  const { node, run } = await open({ node: { status: "stale" } });
  const said: Record<string, unknown> = {};
  for (const status of ["stale", "interrupted", "failed"] as NodeStatus[]) {
    await run({ status: "running" });
    await node({ status, failure_reason: status === "failed" ? "boom" : null });
    const live = banners();
    await run({ status: "archived" });
    said[status] = [live, banners()];
  }
  expect(said).toEqual({
    "stale": [
      ["<circle-arrow-right> Idle 2m+ — outputs incomplete [<square>Stop] [<rotate-ccw>Retry]"],
      ["<circle-arrow-right> Idle 2m+ — outputs incomplete"],
    ],
    "interrupted": [["<circle-question-mark> Session died [<rotate-ccw>Reopen]"], ["<circle-question-mark> Session died"]],
    "failed": [["<circle-x> Failed — boom [<rotate-ccw>Retry]"], ["<circle-x> Failed — boom"]],
  });
});
