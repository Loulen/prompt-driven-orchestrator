import { fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import type { AwaitingInfo } from "../shared/generated/AwaitingInfo";
import type { NodeState } from "../shared/generated/NodeState";
import type { SetAside } from "../shared/generated/SetAside";
import { later, refused, settle, Status } from "../test/daemon";
import { aroundEachPanel, at, banners, click, event, hint, iteration, key, look, onOpenChildRun, open, panel, part, press, sent, settled } from "../test/nodePanel";

/** What the node panel says of a node that waits or stopped, and Approve, which completes it. */
aroundEachPanel();

const S = "pdo-r1-impl-iter-1";
const pty = () => panel.socket(`/sessions/${S}/pty`);
const waits = (awaiting: Partial<AwaitingInfo> = {}): Partial<NodeState> => ({ status: "awaiting_user", awaiting: { cause: "declared", since: at("09:58"), ...awaiting } });
const file = (path: string, over = {}) => ({ path, exists: true, size: 10, frontmatter: null, ...over });
const out = (port: string, missing = false) => ({ port, repeated: false, port_type: "markdown" as const, files: missing ? [] : [file(`impl/iter-1/${port}/output.md`)], missing });
const interactive = (over = {}) => ({ iterations: [iteration(1, { status: "running", completed_at: null, interactive: true, completion_released: false, ...over })] });
const approve = () => part("approve").join(" ");
const options = async () => (fireEvent.click(screen.getByRole("button", { name: "Approve options" })), await settled(), look(screen.getByRole("menu")));

it("each end of a node says its cause, what was lost, and offers its way back", async () => {
  const { node } = await open();
  const ends: Record<string, Partial<NodeState>> = {
    "running, its frontmatter sent back": { status: "running", frontmatter_retries: 1 },
    "running": { status: "running", frontmatter_retries: 0 },
    "stopped, with a reason": { status: "stopped", failure_reason: "stopped by hand" },
    "stopped": { status: "stopped" },
    "skipped, with a reason": { status: "skipped", skip_reason: "branch `fix` not taken" },
    "skipped": { status: "skipped" },
    "failed": { status: "failed", failure_reason: "the disk is full" },
    "failed without a reason": { status: "failed" },
    "failed on a harness's dialog": { status: "failed", failure_reason: "harness_dialog_exit: Claude Code asked to trust the folder: answer it, then Retry" },
    "failed on its outputs": { status: "failed", failure_reason: "output validation failed", frontmatter_violations: [{ port: "out", field: "verdict", reason: "missing" }, { port: "out", field: "score", reason: "not a number" }] },
    "a script failed on its outputs": { status: "failed", failure_reason: "script output validation failed", missing_outputs: ["report", "log"] },
    "failed on its outputs, without the detail": { status: "failed", failure_reason: "output validation failed" },
    "a conflict": { status: "interrupted", failure_reason: "merge_conflict: 2 files, src/cart.ts first" },
    "a lost Runner": { status: "interrupted", failure_reason: "runner_lost: aws-1 stopped answering" },
    "no harness": { status: "interrupted", failure_reason: "harness_binary_missing: `claude` is not on the PATH" },
    "a refused push": { status: "interrupted", failure_reason: "delivery_failed: push of the Run's branch to its remote failed: rejected (fetch first)" },
    "a failed delivery": { status: "interrupted", failure_reason: "delivery_failed: the index is locked" },
    "a script refused": { status: "interrupted", failure_reason: "script_validation_failed: report", missing_outputs: ["report"] },
    "an agent refused": { status: "interrupted", failure_reason: "frontmatter_retry_exhausted: out", frontmatter_violations: [{ port: "out", field: "verdict", reason: "missing" }] },
    "outputs refused, without the detail": { status: "interrupted", failure_reason: "frontmatter_retry_exhausted: the retry did not fix it" },
    "ended cleanly": { status: "interrupted", failure_reason: "the harness ended with exit code 0" },
    "ended in error": { status: "interrupted", failure_reason: "the harness ended with exit code 137\nlast line\nKilled" },
    "killed": { status: "interrupted", failure_reason: "the harness was killed by signal 9" },
    "gone": { status: "interrupted", failure_reason: "tmux session gone; check that its harness is logged in" },
    "interrupted without a reason": { status: "interrupted" },
  };
  const said: Record<string, string[]> = {};
  // Its colour, and whether its text is read whole rather than cut at the end of the line.
  const drawn: Record<string, string[]> = {};
  for (const [name, over] of Object.entries(ends)) {
    await node({ failure_reason: null, frontmatter_violations: undefined, missing_outputs: undefined, skip_reason: undefined, ...over });
    said[name] = banners(true);
    const banner = document.querySelector<HTMLElement>(".ri-banners .d-banner");
    if (banner) (drawn[`${banner.closest<HTMLElement>("[style]")?.style.getPropertyValue("--st")}${banner.dataset.wrap ? " whole" : ""}`] ??= []).push(name);
  }
  const those = (kind: RegExp) => Object.keys(ends).filter((name) => kind.test(name) && name !== "running" && !/dialog/.test(name));
  expect(drawn).toEqual({
    "var(--color-st-skipped)": those(/^(stopped|skipped)/),
    "var(--color-st-failed)": those(/^(failed|a script failed)/),
    "var(--color-st-failed) whole": ["failed on a harness's dialog"],
    "var(--color-st-await)": those(/^(?!stopped|skipped|failed|a script failed)/),
  });
  expect(said).toEqual({
    "running, its frontmatter sent back": [
      "<circle-question-mark> Frontmatter mismatch — corrective message sent, awaiting retry‹Frontmatter mismatch · corrective message sent, awaiting retry›",
    ],
    "running": [],
    "stopped, with a reason": ["<circle-arrow-right> Stopped — stopped by hand‹Stopped · stopped by hand›"],
    "stopped": ["<circle-arrow-right> Stopped‹Stopped›"],
    "skipped, with a reason": ["<circle-arrow-right> Skipped — branch `fix` not taken‹Skipped · branch `fix` not taken›"],
    "skipped": ["<circle-arrow-right> Skipped — branch not taken‹Skipped · branch not taken›"],
    "failed": ["<circle-x> Failed — the disk is full‹Failed · the disk is full› [<rotate-ccw>Retry]"],
    "failed without a reason": ["<circle-x> Failed‹Failed› [<rotate-ccw>Retry]"],
    "failed on a harness's dialog": [
      "<circle-x> Failed — Claude Code asked to trust the folder: answer it, then Retry‹Failed · Claude Code asked to trust the folder: answer it, then Retry› [<rotate-ccw>Retry]",
    ],
    "failed on its outputs": [
      "<circle-x> Failed — output validation failed‹Failed · output validation failed› [<rotate-ccw>Retry]",
      "out.verdict: missing",
      "out.score: not a number",
    ],
    "a script failed on its outputs": [
      "<circle-x> Failed — script output validation failed‹Failed · script output validation failed› [<rotate-ccw>Retry]",
      "Missing outputs: report",
      "Missing outputs: log",
    ],
    "failed on its outputs, without the detail": ["<circle-x> Failed — output validation failed‹Failed · output validation failed› [<rotate-ccw>Retry]"],
    "a conflict": [
      "<circle-question-mark> Merge-back conflict — 2 files, src/cart.ts first · work kept in the node's worktree‹Merge-back conflict · 2 files, src/cart.ts first · work kept in the node's worktree› [<rotate-ccw>Reopen]",
    ],
    "a lost Runner": [
      "<circle-question-mark> Runner lost — work after the last turn end lost‹Runner lost · the work after the node's last turn end is lost · Relaunch resumes the node from there, on the Runner its provider gives the Run› [<rotate-ccw>Relaunch]",
      "aws-1 stopped answering",
    ],
    "no harness": [
      "<circle-question-mark> Harness missing — install it, then Reopen‹Harness missing · no session ran · make its binary available on the Runner, then Reopen› [<rotate-ccw>Reopen]",
      "`claude` is not on the PATH",
    ],
    "a refused push": [
      "<circle-question-mark> Push to origin failed — work kept where the node left it‹Push to origin failed · work kept where the node left it› [<rotate-ccw>Reopen]",
      "push of the Run's branch to its remote failed: rejected (fetch first)",
    ],
    "a failed delivery": [
      "<circle-question-mark> Delivery failed — work kept where the node left it‹Delivery failed · work kept where the node left it› [<rotate-ccw>Reopen]",
      "the index is locked",
    ],
    "a script refused": [
      "<circle-question-mark> Outputs refused — fix them, then Reopen‹Outputs refused · fix them, then Reopen› [<rotate-ccw>Reopen]",
      "Missing outputs: report",
    ],
    "an agent refused": [
      "<circle-question-mark> Outputs refused — fix them, then Reopen‹Outputs refused · fix them, then Reopen› [<rotate-ccw>Reopen]",
      "out.verdict: missing",
    ],
    "outputs refused, without the detail": [
      "<circle-question-mark> Outputs refused — fix them, then Reopen‹Outputs refused · fix them, then Reopen› [<rotate-ccw>Reopen]",
      "frontmatter_retry_exhausted: the retry did not fix it",
    ],
    "ended cleanly": [
      "<circle-question-mark> Session died — work presumed intact‹Session died · work presumed intact› [<rotate-ccw>Reopen]",
      "the harness ended with exit code 0",
    ],
    "ended in error": [
      "<circle-question-mark> Session died — exit code 137‹Session died · exit code 137› [<rotate-ccw>Reopen]",
      "the harness ended with exit code 137",
      "last line",
      "Killed",
    ],
    "killed": [
      "<circle-question-mark> Session died — killed by signal 9‹Session died · killed by signal 9› [<rotate-ccw>Reopen]",
      "the harness was killed by signal 9",
    ],
    "gone": ["<circle-question-mark> Session died‹Session died› [<rotate-ccw>Reopen]", "tmux session gone; check that its harness is logged in"],
    "interrupted without a reason": ["<circle-question-mark> Session died‹Session died› [<rotate-ccw>Reopen]"],
  });
  // The last lines of a dead session open on the last one, as a terminal does.
  const height = Object.getOwnPropertyDescriptor(Element.prototype, "scrollHeight")!;
  Object.defineProperty(Element.prototype, "scrollHeight", { configurable: true, get: () => 640 });
  await node(ends["ended in error"]);
  expect([screen.getByTestId("interrupted-banner-lines").textContent, screen.getByTestId("interrupted-banner-lines").scrollTop]).toEqual(["last line\nKilled", 640]);
  Object.defineProperty(Element.prototype, "scrollHeight", height);
});

it("each wait says who waits for whom, for how long, and where to answer", async () => {
  const { node } = await open({ node: waits() });
  const causes: Record<string, Partial<AwaitingInfo>> = {
    "a question": { message: "Which currency?" },
    "no question": {},
    "a turn over": { cause: "turn_ended" },
    "done": { cause: "completion_not_released", message: "outputs are there" },
    "a dialog": { cause: "harness_dialog", message: "Trust this folder? 1 yes, 2 exit", dialog: { title: "Claude Code is asking you", hint: "2 exits Claude Code." } as never },
    "a dialog unnamed": { cause: "harness_dialog" },
    "a child waits": { cause: "child_awaiting", child_run_id: "20261201-abcdefg", message: "child run Pay is awaiting you" },
    "a child waits, unnamed": { cause: "child_awaiting" },
    "children at work": { cause: "children_pending" },
  };
  const all = async () => {
    const said: Record<string, string[]> = {};
    for (const [name, awaiting] of Object.entries(causes)) {
      await node(waits(awaiting));
      said[name] = [...banners(true), JSON.stringify(screen.getByTestId("awaiting-banner").dataset)];
    }
    return said;
  };
  expect(await all()).toEqual({
    "a question": [
      "<circle-question-mark> Question — Which currency?‹Question · Which currency? · Reply in the terminal and press Enter to resume.› waiting 2 min",
      "Reply in the terminal and press Enter to resume.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"declared\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "no question": [
      "<circle-question-mark> Awaiting you‹Awaiting you · Reply in the terminal and press Enter to resume.› waiting 2 min",
      "Reply in the terminal and press Enter to resume.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"declared\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "a turn over": [
      "<circle-question-mark> The agent finished its turn and waits for you‹The agent finished its turn and waits for you · Read its message above the reply box and answer there.› waiting 2 min",
      "Read its message above the reply box and answer there.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"turn_ended\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "done": [
      "<circle-question-mark> Done, awaiting approval — Approve below, or reply in the terminal‹Done, awaiting approval · Approve below, or reply in the terminal · Not done yet? Reply in the terminal and press Enter: the agent keeps working.› waiting 2 min [<chevron-down>Show Approve]",
      "Not done yet? Reply in the terminal and press Enter: the agent keeps working.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"completion_not_released\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "a dialog": [
      "<circle-question-mark> Claude Code is asking you — Trust this folder? 1 yes, 2 exit‹Claude Code is asking you · Trust this folder? 1 yes, 2 exit · 2 exits Claude Code.› waiting 2 min",
      "2 exits Claude Code.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"harness_dialog\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "a dialog unnamed": [
      "<circle-question-mark> Awaiting you‹Awaiting you · Answer in the terminal to resume.› waiting 2 min",
      "Answer in the terminal to resume.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"harness_dialog\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "a child waits": [
      "<circle-question-mark> A child run is waiting for you — child run Pay is awaiting you‹A child run is waiting for you · child run Pay is awaiting you · This node resumes on its own once the child run is answered.› waiting 2 min [Open abcdefg]‹Open 20261201-abcdefg›",
      "This node resumes on its own once the child run is answered.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"child_awaiting\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "a child waits, unnamed": [
      "<circle-question-mark> A child run is waiting for you — answer it there‹A child run is waiting for you · answer it there · This node resumes on its own once the child run is answered.› waiting 2 min",
      "This node resumes on its own once the child run is answered.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"child_awaiting\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
    "children at work": [
      "<loader-circle> Waiting on child runs — completes once every child run ends‹Waiting on child runs · completes once every child run ends› waiting 2 min",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"children_pending\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\"}",
    ],
  });
  // Each is a status to a screen reader; what a dialog asks is read whole, never cut.
  const shape = () => [screen.getByTestId("awaiting-banner").getAttribute("role"), !!document.querySelector(".d-banner[data-wrap=true]")];
  await node(waits(causes["a dialog"]));
  const dialog = shape();
  await node(waits(causes["a question"]));
  expect([dialog, shape()]).toEqual([["status", true], ["status", false]]);
  // Where to answer is in the hover for the eye, said aloud for the ear.
  expect(screen.getByTestId("awaiting-banner-hint").className).toBe("sr-only");
  // This browser only watches the terminal, then its socket is gone: Enter reaches nobody.
  const hints = async () => Object.fromEntries(Object.entries(await all()).filter(([name]) => ["a question", "done", "a dialog"].includes(name)).map(([name, said]) => [name, said.slice(1)]));
  pty().say({ type: "role", role: "spectator", pilot: { cols: 80, rows: 24 } });
  expect(await hints()).toEqual({
    "a question": [
      "Another browser has control of the terminal: take control to reply, then press Enter.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"declared\",\"terminalLive\":\"true\",\"terminalSpectating\":\"true\"}",
    ],
    "done": [
      "Another browser has control: take control to reply in the terminal.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"completion_not_released\",\"terminalLive\":\"true\",\"terminalSpectating\":\"true\"}",
    ],
    "a dialog": [
      "Another browser has control of the terminal: take control to reply, then press Enter.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"harness_dialog\",\"terminalLive\":\"true\",\"terminalSpectating\":\"true\"}",
    ],
  });
  pty().say({ type: "role", role: "pilot" });
  pty().end(1000);
  await settled();
  expect(await hints()).toEqual({
    "a question": [
      "This pane is a snapshot: reopen the session to reply.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"declared\",\"terminalLive\":\"false\",\"terminalSpectating\":\"false\"}",
    ],
    "done": [
      "This pane is a snapshot: reopen the session to keep talking, or approve below.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"completion_not_released\",\"terminalLive\":\"false\",\"terminalSpectating\":\"false\"}",
    ],
    "a dialog": [
      "This pane is a snapshot: reopen the session to reply.",
      "{\"testid\":\"awaiting-banner\",\"cause\":\"harness_dialog\",\"terminalLive\":\"false\",\"terminalSpectating\":\"false\"}",
    ],
  });
});

it("the wait's time grows, and an older iteration carries no question", async () => {
  const { node } = await open({ node: { ...waits({ since: at("09:59:01"), message: "Which currency?" }), iter: 2, iterations: [iteration(1, { status: "awaiting_user" }), iteration(2, { status: "running", completed_at: null })] } });
  const since = () => part("awaiting-banner-since")[0];
  const times = [since()];
  for (const ms of [30_000, 30_000, 60 * 60_000, 60 * 60_000]) {
    await settle(ms);
    times.push(since());
  }
  await node(waits({ since: "yesterday" }));
  times.push(since());
  await node(waits({ since: at("23:00") }));
  times.push(since());
  expect(times).toEqual([
    "waiting 59 s",
    "waiting 1 min",
    "waiting 1 min",
    "waiting 1 h 1 min",
    "waiting 2 h 1 min",
    "(no awaiting-banner-since)",
    "waiting 0 s",
  ]);
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  fireEvent.click(screen.getByTestId("iter-option-1"));
  await settled();
  expect(banners()).toEqual(["<circle-question-mark> Awaiting you", "Reply in the terminal and press Enter to resume."]);
});

it("Show Approve brings Approve to the screen and rings it until the wait is over", async () => {
  const { node } = await open({ node: waits({ cause: "completion_not_released" }) });
  const ring = () => screen.getByTestId("approve").dataset.ring;
  expect(ring()).toBeUndefined();
  await press("Expand terminal");
  expect(screen.getByTestId("terminal-fullsize")).toBeInTheDocument();
  const scrolled: unknown[] = [];
  Object.assign(Element.prototype, { scrollIntoView(this: Element, how: unknown) { scrolled.push([this.textContent, how]); } });
  await click("awaiting-banner-show-approve");
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
  expect(screen.queryByTestId("terminal-fullsize")).toBeNull();
  expect([ring(), document.activeElement?.textContent]).toEqual(["true", "Approve"]);
  expect(scrolled).toEqual([["Approve", { block: "nearest", inline: "nearest" }]]);
  await node(waits());
  expect(ring()).toBeUndefined();
  await node({ ...waits({ cause: "completion_not_released" }), iter: 2 });
  expect(ring()).toBeUndefined();
});

it("the waits on child runs lead to them (ADR-0064)", async () => {
  const child = (run_id: string, status: string) => ({ run_id, pipeline_name: "pay", status });
  const { node } = await open({ node: waits({ cause: "child_awaiting", child_run_id: "20261201-abcdefg" }) });
  await click("awaiting-open-child");
  await node(waits({ cause: "children_pending" }));
  expect(banners(true)).toEqual([
    "<loader-circle> Waiting on child runs — completes once every child run ends‹Waiting on child runs · completes once every child run ends› waiting 2 min",
  ]);
  panel.state.children = [child("c1", "running")];
  await event("run_started", { run_id: "c1", payload: { parent_run_id: "r1" } });
  await settle(1000);
  expect(banners(true)).toEqual([
    "<loader-circle> Waiting on child runs — completes once every child run ends‹Waiting on child runs · completes once every child run ends› waiting 2 min [<network>Open Orchestration]",
  ]);
  await click("awaiting-open-orchestration");
  expect(part("detail-tabs-bar")).toEqual([
    "[<arrow-left-right> I/O] [<message-square> Transcript] [on <network> Orchestration 1]",
    "[<check>Approve]",
  ]);
  panel.state.children = [child("c1", "running"), child("c2", "failed")];
  await event("run_failed", { run_id: "c1" });
  await settle(1000);
  expect([...banners(true), JSON.stringify(screen.getByTestId("awaiting-banner").dataset)]).toEqual([
    "<circle-x> 1 child run failed — the node waits for you · open the child to retry it, or Approve‹1 child run failed · the node waits for you · open the child to retry it, or Approve› waiting 2 min [Open]‹Open c2›",
    "{\"testid\":\"awaiting-banner\",\"cause\":\"children_pending\",\"terminalLive\":\"true\",\"terminalSpectating\":\"false\",\"failedChildren\":\"1\"}",
  ]);
  expect(screen.getByRole("alert")).toHaveTextContent("1 child run failed");
  await click("awaiting-open-failed-child");
  panel.state.children = [child("c2", "failed"), child("c3", "failed")];
  await event("run_failed", { run_id: "c2" });
  await settle(1000);
  expect(banners()).toEqual([
    "<circle-x> 2 child runs failed — the node waits for you · open the child to retry it, or Approve waiting 2 min [Open]",
  ]);
  expect(onOpenChildRun.mock.calls).toEqual([["20261201-abcdefg"], ["c2"]]);
});

it("a wait offers the newest page the node mounted, where the answer may be (CORE-628)", async () => {
  const page = (name: string, created_at: string, over = {}) => ({ name, run_id: "r1", node_id: "impl", created_at, guide: null, owner: null, project_id: null, directory: "/tmp", ...over });
  const { node } = await open({ node: { ...waits(), iter: 2, iterations: [iteration(1, { status: "awaiting_user" }), iteration(2, { status: "awaiting_user", completed_at: null })] } });
  panel.state.pages = [page("draft", at("09:51")), page("grilling", at("09:57")), page("other", at("09:59"), { node_id: "test" })];
  await event("command_issued", { payload: { command: "page_mount.create" } });
  await settle(1000);
  const offered: Record<string, string> = {};
  for (const cause of ["declared", "turn_ended", "completion_not_released", "harness_dialog", "child_awaiting", "children_pending"]) {
    await node(waits({ cause }));
    offered[cause] = banners()[0];
  }
  expect(offered).toEqual({
    "declared": "<circle-question-mark> Awaiting you waiting 2 min [<app-window> Open grilling]",
    "turn_ended": "<circle-question-mark> The agent finished its turn and waits for you waiting 2 min [<app-window> Open grilling]",
    "completion_not_released": "<circle-question-mark> Done, awaiting approval — Approve below, or reply in the terminal waiting 2 min [<chevron-down>Show Approve] [<app-window> Open grilling]",
    "harness_dialog": "<circle-question-mark> Awaiting you waiting 2 min",
    "child_awaiting": "<circle-question-mark> A child run is waiting for you — answer it there waiting 2 min",
    "children_pending": "<loader-circle> Waiting on child runs — completes once every child run ends waiting 2 min",
  });
  await node(waits());
  expect(part("node-pages-section")).toEqual([
    "[<chevron-down> Pages 2]",
    "<app-window> [grilling] mounted 3 min ago <external-link> [<arrow-right> Open grilling in PDO]",
    "<app-window> [draft] mounted 9 min ago <external-link> [<arrow-right> Open draft in PDO]",
  ]);
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  fireEvent.click(screen.getByTestId("iter-option-1"));
  await settled();
  expect(banners()).toEqual(["<circle-question-mark> Awaiting you", "Reply in the terminal and press Enter to resume."]);
});

it("Approve waits for the outputs, naming the missing ones, then completes the node", async () => {
  const { answer, release } = later({ inputs: [], outputs: [out("out", true), out("notes", true)], live: [] });
  const { node } = await open({ node: interactive() });
  panel.on("GET /runs/*/nodes/*/io", answer);
  await node({ iter: 2, iterations: [iteration(1), ...interactive({ iter: 2 }).iterations] });
  const now = async () => [approve(), screen.getByTestId("approve-btn").dataset.pending ?? "", ...(await hint(screen.getByTestId("approve-btn")))];
  expect(await now()).toEqual(["[off <check>Approve] [<chevron-down> Approve options]", "true", "Reading the outputs…"]);
  await click("approve-btn");
  release();
  await settled();
  expect(await now()).toEqual(["[off <check>Approve] [<chevron-down> Approve options]", "true", "Missing outputs: out, notes"]);
  await click("approve-btn");
  expect(sent()).toEqual([]);
  expect(await options()).toEqual(["[<lock-open> Auto-approve when ready]"]);
  await key({ key: "Escape" });

  panel.on("GET /runs/*/nodes/*/io", { inputs: [], outputs: [out("out"), out("notes", true)], live: [] });
  await settle(2000);
  expect(await now()).toEqual(["[off <check>Approve] [<chevron-down> Approve options]", "true", "Missing outputs: notes"]);
  panel.on("GET /runs/*/nodes/*/io", { inputs: [], outputs: [out("out"), out("notes")], live: [] });
  await settle(2000);
  expect(await now()).toEqual(["[<check>Approve] [<chevron-down> Approve options]", ""]);
  const slow = later({ ok: true });
  panel.on("POST /runs/*/commands", slow.answer);
  await click("approve-btn");
  expect([approve(), ...banners()]).toEqual(["[off <loader-circle>Approving…] [<chevron-down> Approve options]"]);
  await click("approve-btn");
  slow.release();
  await settled();
  expect([approve(), ...banners()]).toEqual(["[<check>Approve] [<chevron-down> Approve options]"]);
  expect(sent()).toEqual(['POST /runs/r1/commands {"kind":"mark_node_done","node_id":"impl","iter":2}']);
});

it("Approve is offered where the daemon completes a node, and « Auto-approve » where a session may still end it", async () => {
  const { node, run } = await open();
  const offered: Record<string, string> = {};
  for (const status of ["pending", "waiting", "running", "awaiting_user", "completed", "skipped", "failed", "stopped", "stale", "interrupted"] as const) {
    await node({ status, ...interactive({ status }) });
    const interactiveToo = approve();
    await node({ iterations: [iteration(1, { status })] });
    offered[status] = `${interactiveToo} | ${approve()}`;
  }
  expect(offered).toEqual({
    "pending": "(no approve) | (no approve)",
    "waiting": "[<check>Approve] | [<check>Approve]",
    "running": "[<check>Approve] [<chevron-down> Approve options] | [<check>Approve]",
    "awaiting_user": "[<check>Approve] [<chevron-down> Approve options] | [<check>Approve]",
    "completed": "(no approve) | (no approve)",
    "skipped": "(no approve) | (no approve)",
    "failed": "[<check>Approve] | [<check>Approve]",
    "stopped": "(no approve) | (no approve)",
    "stale": "(no approve) | (no approve)",
    "interrupted": "(no approve) | (no approve)",
  });
  await node({ status: "running", ...interactive() });
  const runs: Record<string, string> = {};
  for (const status of ["running", "awaiting_user", "paused", "completed", "failed", "halted"] as const) {
    await run({ status });
    runs[status] = approve();
  }
  expect(runs).toEqual({
    "running": "[<check>Approve] [<chevron-down> Approve options]",
    "awaiting_user": "[<check>Approve] [<chevron-down> Approve options]",
    "paused": "(no approve)",
    "completed": "[<check>Approve] [<chevron-down> Approve options]",
    "failed": "[<check>Approve] [<chevron-down> Approve options]",
    "halted": "[<check>Approve] [<chevron-down> Approve options]",
  });
});

it("an Approve that does not go through says why, for its iteration, until the next one", async () => {
  const { node } = await open({ node: { iter: 2, iterations: [iteration(1), iteration(2, { status: "running", completed_at: null })] } });
  const refusal = (body: object) => new Status(409, body);
  const answers: Record<string, unknown> = {
    "missing outputs": refusal({ error: "missing_outputs", message: "2 outputs are missing", recoverable: true, missing: ["out", "notes", 3] }),
    "a bad frontmatter": refusal({ error: "frontmatter_retry_exhausted", message: "the frontmatter is wrong", recoverable: false, violations: [{ port: "out", field: "verdict", reason: "missing" }, { port: "out" }] }),
    "a script, its detail nested": refusal({ error: "script_validation_failed", message: "refused", recoverable: true, detail: { missing: ["log"], violations: [{ port: "a", field: "b" }] } }),
    "the transition guard": refusal({ error: "resume the run first" }),
    "a slug unknown": refusal({ error: "new_slug", message: "for a reason of tomorrow", recoverable: null }),
    "no word": refusal({}),
    "done already": { noop: true, reason: "the iteration was completed at 09:58" },
    "done already, unsaid": { noop: true },
    "an old daemon": { status: "missing_outputs" },
    "a failed push": new Status(500, { error: "delivery_failed", message: "push of the Run's branch to its remote failed: rejected" }),
    "a failed delivery": new Status(500, { error: "delivery_failed", message: "the index is locked" }),
    "a daemon in error": new Status(500, { message: "boom" }),
    "not JSON": "ok",
  };
  const said: Record<string, unknown> = {};
  const verdict = () => {
    const el = screen.queryByTestId("mark-complete-verdict");
    return el ? [...look(el, true), JSON.stringify(el.dataset)] : [];
  };
  for (const [name, answer] of Object.entries(answers)) {
    panel.on("POST /runs/*/commands", answer);
    await click("approve-btn");
    said[name] = verdict();
  }
  // It goes with the wait: a node that is to start again, or over, says nothing of an approval.
  const spoken: string[] = [];
  panel.on("POST /runs/*/commands", refusal({}));
  await click("approve-btn");
  for (const status of ["pending", "running", "waiting", "completed", "running"] as const) {
    await node({ status, iter: 2, iterations: [iteration(1), iteration(2, { status, completed_at: null })] });
    spoken.push(`${status}: ${verdict().length > 0}`);
  }
  expect(spoken).toEqual(["pending: false", "running: true", "waiting: false", "completed: false", "running: true"]);
  expect(said).toEqual({
    "missing outputs": [
      "<circle-question-mark> Refused, still your turn — 2 outputs are missing‹Refused, still your turn · 2 outputs are missing · fix the above, then approve again›",
      "Missing outputs: out, notes",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"refused\",\"slug\":\"missing_outputs\",\"recoverable\":\"true\"}",
    ],
    "a bad frontmatter": [
      "<circle-x> Refused, the node is now failed — the frontmatter is wrong‹Refused, the node is now failed · the frontmatter is wrong · resume the run to try again›",
      "out.verdict: missing",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"refused\",\"slug\":\"frontmatter_retry_exhausted\",\"recoverable\":\"false\"}",
    ],
    "a script, its detail nested": [
      "<circle-question-mark> Refused, still your turn — refused‹Refused, still your turn · refused · fix the above, then approve again›",
      "Missing outputs: log",
      "a.b:",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"refused\",\"slug\":\"script_validation_failed\",\"recoverable\":\"true\"}",
    ],
    "the transition guard": [
      "<circle-arrow-right> Refused — resume the run first‹Refused · resume the run first›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"refused\",\"slug\":\"\",\"recoverable\":\"null\"}",
    ],
    "a slug unknown": [
      "<circle-arrow-right> Refused — for a reason of tomorrow‹Refused · for a reason of tomorrow›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"refused\",\"slug\":\"\",\"recoverable\":\"null\"}",
    ],
    "no word": [
      "<circle-arrow-right> Refused — mark_node_done refused: 409‹Refused · mark_node_done refused: 409›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"refused\",\"slug\":\"\",\"recoverable\":\"null\"}",
    ],
    "done already": [
      "<circle-arrow-right> Already complete — nothing to do (the iteration was completed at 09:58)‹Already complete · nothing to do (the iteration was completed at 09:58)›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"noop\",\"slug\":\"\",\"recoverable\":\"\"}",
    ],
    "done already, unsaid": [
      "<circle-arrow-right> Already complete — nothing to do (the node iteration was already terminal)‹Already complete · nothing to do (the node iteration was already terminal)›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"noop\",\"slug\":\"\",\"recoverable\":\"\"}",
    ],
    "an old daemon": [
      "<circle-arrow-right> Refused — missing_outputs‹Refused · missing_outputs›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"refused\",\"slug\":\"missing_outputs\",\"recoverable\":\"null\"}",
    ],
    "a failed push": [
      "<circle-x> Push to origin failed — push of the Run's branch to its remote failed: rejected‹Push to origin failed · push of the Run's branch to its remote failed: rejected›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"error\",\"slug\":\"\",\"recoverable\":\"\"}",
    ],
    "a failed delivery": [
      "<circle-x> Delivery failed — the index is locked‹Delivery failed · the index is locked›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"error\",\"slug\":\"\",\"recoverable\":\"\"}",
    ],
    "a daemon in error": [
      "<circle-x> Could not reach the daemon — boom‹Could not reach the daemon · boom›",
      "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"error\",\"slug\":\"\",\"recoverable\":\"\"}",
    ],
    "not JSON": [],
  });
  panel.down = true;
  await click("approve-btn");
  expect(verdict()).toEqual([
    "<circle-x> Could not reach the daemon — Approving node failed: could not reach localhost:3000 (Failed to fetch).‹Could not reach the daemon · Approving node failed: could not reach localhost:3000 (Failed to fetch).›",
    "{\"testid\":\"mark-complete-verdict\",\"verdict\":\"error\",\"slug\":\"\",\"recoverable\":\"\"}",
  ]);
  panel.down = false;

  // The verdict is the iteration's: not said of another one, nor of a node that no longer completes.
  panel.on("POST /runs/*/commands", answers["missing outputs"]);
  await click("approve-btn");
  const there = () => verdict().length > 0;
  const kept: Record<string, boolean> = {};
  for (const status of ["awaiting_user", "failed", "stale", "interrupted", "completed", "stopped"] as const) {
    await node({ status });
    kept[status] = there();
  }
  expect(kept).toEqual({ awaiting_user: true, failed: true, stale: true, interrupted: true, completed: false, stopped: false });
  await node({ status: "running" });
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  fireEvent.click(screen.getByTestId("iter-option-1"));
  await settled();
  expect(there()).toBe(false);
  await node({ iter: 3 });
  expect(there()).toBe(false);
});

it("« Auto-approve when ready » lets the agent complete the node itself (#764)", async () => {
  const { node } = await open({ node: { ...waits({ cause: "completion_not_released" }), ...interactive({ status: "awaiting_user" }) } });
  const steps: unknown[] = [];
  const step = async () => (steps.push([approve(), ...part("release-verdict", true), ...(await options())]), key({ key: "Escape" }));
  const arm = async () => (await options(), fireEvent.click(within(screen.getByRole("menu")).getByText(/Auto-approve/)), settled());
  const data = () => JSON.stringify(screen.getByTestId("release-verdict").dataset);
  // The first thing to do here, in its colour; no dot on the chevron.
  const chevron = () => screen.getByRole("button", { name: "Approve options" });
  expect([screen.getByTestId("approve-btn").className.includes("d-btn--primary"), chevron().dataset.indicator]).toEqual([true, undefined]);
  panel.on("POST /runs/*/nodes/*/release", new Status(409, { error: "session_gone", message: "the session is gone", recoverable: false }));
  await arm();
  expect(data()).toEqual("{\"testid\":\"release-verdict\",\"verdict\":\"refused\",\"slug\":\"session_gone\",\"recoverable\":\"false\"}");
  await step();
  panel.on("POST /runs/*/nodes/*/release", new Status(409, {}));
  await arm();
  expect(data()).toEqual("{\"testid\":\"release-verdict\",\"verdict\":\"refused\",\"slug\":\"\",\"recoverable\":\"null\"}");
  await step();
  panel.on("POST /runs/*/nodes/*/release", new Status(500, { message: "boom" }));
  await arm();
  await step();
  const slow = later({ ok: true });
  panel.on("POST /runs/*/nodes/*/release", slow.answer);
  await arm();
  await step();
  slow.release();
  await settled();
  await step();
  // Armed: the wait is over for the reader, the entry stays checked.
  await node(interactive({ status: "awaiting_user", completion_released: true }));
  expect(banners()).toEqual([]);
  await step();
  expect([await hint(chevron()), chevron().dataset.indicator]).toEqual([["Auto-approve armed"], "true"]);
  expect(steps).toEqual([
    [
      "[<check>Approve] [<chevron-down> Approve options]",
      "<circle-x> Auto-approve refused — the session is gone‹Auto-approve refused · the session is gone · Retry the node, then choose Auto-approve when ready again.›",
      "[<lock-open> Auto-approve when ready]",
    ],
    [
      "[<check>Approve] [<chevron-down> Approve options]",
      "<circle-x> Auto-approve refused — release refused: 409‹Auto-approve refused · release refused: 409 · Retry the node, then choose Auto-approve when ready again.›",
      "[<lock-open> Auto-approve when ready]",
    ],
    [
      "[<check>Approve] [<chevron-down> Approve options]",
      "<circle-x> Could not reach the daemon — boom‹Could not reach the daemon · boom›",
      "[<lock-open> Auto-approve when ready]",
    ],
    ["[<check>Approve] [<chevron-down> Approve options]", "(no release-verdict)", "[off <lock-open> Arming auto-approve…]"],
    ["[<check>Approve] [<chevron-down> Approve options]", "(no release-verdict)", "[<lock-open> Auto-approve when ready]"],
    ["[<check>Approve] [<chevron-down> Approve options]", "(no release-verdict)", "[off on <check> <lock-open> Auto-approve when ready]"],
  ]);
  expect(sent().slice(0, 1)).toEqual(['POST /runs/r1/nodes/impl/release {"iter":1}']);
  expect(sent()).toHaveLength(4);
});

it("a node set aside says where its place went, and is resumed without an answer (ADR-0133)", async () => {
  const setAside = (over: Partial<SetAside> = {}): SetAside => ({ since: at("09:59"), runner_name: "aws-1", phase: "set_aside", ...over });
  const { node, run } = await open({ node: { ...waits({ message: "Which currency?" }), set_aside: true }, run: { set_aside: setAside() } });
  const now = () => [...part("node-set-aside-chip", true), ...banners(true)];
  expect(now()).toEqual([
    "<moon> set aside‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
    "<circle-question-mark> Question — Which currency?‹Question · Which currency? · Reply in the terminal and press Enter to resume.› waiting 2 min",
    "Reply in the terminal and press Enter to resume.",
    "<circle-arrow-right> Set aside — its session stopped at 09:59 and gave its place on aws-1 back · an answer resumes it here or on another Runner‹Set aside · its session stopped at 09:59 and gave its place on aws-1 back · an answer resumes it here or on another Runner› 1 min [<play>Resume]‹Resumes it without an answer, to type in its terminal›",
  ]);
  await settle(5 * 60_000);
  expect(part("set-aside-banner-since")).toEqual(["6 min"]);
  panel.on("POST /runs/*/commands", refused("Only an owner resumes a Run"));
  await click("set-aside-resume");
  expect(look(document.body).slice(-1)).toEqual(["<circle-alert> Resuming run failed: Only an owner resumes a Run [<x> Dismiss]"]);
  const slow = later({ ok: true });
  panel.on("POST /runs/*/commands", slow.answer);
  await click("set-aside-resume");
  expect(part("set-aside-resume")).toEqual(["[off <loader-circle>Resuming…]"]);
  await click("set-aside-resume");
  slow.release();
  await settled();
  expect(sent()).toEqual(['POST /runs/r1/commands {"kind":"resume_run"}', 'POST /runs/r1/commands {"kind":"resume_run"}']);
  const phases: Record<string, unknown> = {};
  const states: Record<string, SetAside> = {
    "refused": setAside({ refusal: "no Runner carries the project", runner_name: undefined, runner: "i-0ab" }),
    "resuming": setAside({ phase: "resuming", resuming_on: "aws-2" }),
    "resuming somewhere": setAside({ phase: "resuming" }),
    "in line": setAside({ phase: "waiting", queue_rank: 2 }),
    "in line, answered": setAside({ phase: "waiting", answers: [{ node_id: "impl", iter: 1, text: "Euros" }] as never }),
    "a Runner drains": setAside({ phase: "waiting", waits_because: "aws-2 drains" }),
  };
  for (const [name, set_aside] of Object.entries(states)) {
    await run({ set_aside });
    phases[name] = now();
  }
  expect(phases).toEqual({
    "refused": [
      "<moon> set aside‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "<circle-question-mark> Question — Which currency?‹Question · Which currency? · Reply in the terminal and press Enter to resume.› waiting 7 min",
      "Reply in the terminal and press Enter to resume.",
      "<circle-arrow-right> Set aside — its session stopped at 09:59 and gave its place on i-0ab back · an answer resumes it here or on another Runner‹Set aside · its session stopped at 09:59 and gave its place on i-0ab back · an answer resumes it here or on another Runner› 6 min [<play>Resume]‹Resumes it without an answer, to type in its terminal›",
      "Resume refused: no Runner carries the project",
    ],
    "resuming": [
      "(no node-set-aside-chip)",
      "<loader-circle> Resuming on aws-2 — its conversation and its files come back · about 20 s · your answer goes in once it is back‹Resuming on aws-2 · its conversation and its files come back · about 20 s · your answer goes in once it is back›",
    ],
    "resuming somewhere": [
      "(no node-set-aside-chip)",
      "<loader-circle> Resuming on a Runner — its conversation and its files come back · about 20 s · your answer goes in once it is back‹Resuming on a Runner · its conversation and its files come back · about 20 s · your answer goes in once it is back›",
    ],
    "in line": [
      "<moon> set aside‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "<circle-arrow-right> Waiting for a Runner to resume · 2nd in line — every Runner that carries it is full · it resumes first‹Waiting for a Runner to resume · 2nd in line · every Runner that carries it is full · it resumes first›",
    ],
    "in line, answered": [
      "<moon> set aside‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "<circle-arrow-right> Waiting for a Runner to resume — every Runner that carries it is full · your answer is kept‹Waiting for a Runner to resume · every Runner that carries it is full · your answer is kept›",
    ],
    "a Runner drains": [
      "<moon> set aside‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "<circle-arrow-right> Waiting for a Runner to resume — aws-2 drains · it resumes first‹Waiting for a Runner to resume · aws-2 drains · it resumes first›",
    ],
  });
  await node({ set_aside: false });
  expect(now()).toEqual([
    "(no node-set-aside-chip)",
    "<circle-question-mark> Question — Which currency?‹Question · Which currency? · Reply in the terminal and press Enter to resume.› waiting 7 min",
    "Reply in the terminal and press Enter to resume.",
  ]);
  await node({ set_aside: true });
  await run({ set_aside: undefined });
  expect(now()).toEqual([
    "(no node-set-aside-chip)",
    "<circle-question-mark> Question — Which currency?‹Question · Which currency? · Reply in the terminal and press Enter to resume.› waiting 7 min",
    "Reply in the terminal and press Enter to resume.",
  ]);
});
