import { fireEvent, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { analyst, aroundEachChat, at, chat, chatRun, click, hint, key, live, look, onOpenCanvas, openChat, press, ran, reviewer, says, sent, settled, thread, write, zone } from "../test/chatPage";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import { later, Status } from "../test/daemon";

/** The page of the Mode Chat around its thread: its head, its columns, its drawers, the terminal in the thread's place. */
aroundEachChat();

const toasts = () => screen.queryAllByTestId(/^toast-(success|error|warning|info)$/).map((el) => `${el.dataset.testid!.slice(6)}: ${look(el).join(" ")}`);
const draft = () => screen.queryByTestId<HTMLTextAreaElement>("reply-input")?.value;
const head = (titles = false) => look(screen.getByTestId("chat-thread").querySelector("header")!, titles);
const ptys = () => chat.sockets.filter((s) => s.path.includes("/pty")).map((s) => `${s.path.split("/")[2]} ${s.closedWith ?? "open"}`);

it("three zones: the Runs, the thread of the whole Run, the Path of the node at work; the head says which node, its actions are icons", async () => {
  await openChat(chatRun(), {}, { runsRail: "the rail of the Runs" });
  expect(["chat-runs", "chat-thread", "chat-path-zone"].map((id) => zone(id))).toEqual([
    ["Runs [<x> Close Runs]", "the Runs"],
    [
      "[<menu> Runs] <loader-circle: Running> ship <chevron-right> Reviewer 2/2 [<check> Approve] [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship",
      "<bot: Agent> Analyst <circle-check: Completed> iteration 1 09:00 → 09:10 10m 0s",
      "analyst/1 here",
      "<user-round: Interactive agent> Reviewer <circle-check: Completed> iteration 1 09:11 → 09:19 8m 0s",
      "reviewer/1 here",
      "<bot: Agent> Analyst <circle-check: Completed> iteration 2 09:20 → 09:30 10m 0s",
      "analyst/2 here",
      "<user-round: Interactive agent> Reviewer <loader-circle: Running> iteration 2 09:31 → 29m 0s",
      "reviewer/2 here",
      "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
      "{Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
    ],
    [
      "Path [<x> Close Path]",
      "Path",
      "[<panel-right-close> Collapse the Path]",
      "Current nodelive",
      "<user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
      "<cpu> · <gauge> · <timer> 29m 0s <coins> ·",
      "[<check>Approve] [<chevron-down> Approve options]",
      "Other nodes",
      "[<bot: Agent> Analyst <circle-check: Completed>]",
      "Files",
      "[on Current] [All]",
      "[<chevron-down> Inputs 0]",
      "[<chevron-down> Outputs 0]",
    ],
  ]);
  expect(head(true)).toEqual([
    "[<menu> Runs] <loader-circle: Running> ship‹Pipeline: ship› <chevron-right> Reviewer‹Node: Reviewer› 2/2‹Iteration 2 of 2› [<check> Approve] [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
  ]);
  const hovers: Record<string, string[]> = {};
  for (const id of ["chat-open-terminal", "chat-open-canvas"]) hovers[id] = await hint(screen.getByTestId(id));
  expect(hovers).toEqual({
    "chat-open-terminal": ["TerminalThe agent's terminal, in the conversation's place"],
    "chat-open-canvas": ["Canvas viewThe whole pipeline"],
  });
  await click("chat-open-canvas");
  expect(onOpenCanvas).toHaveBeenCalledTimes(1);
});

it("the head, the thread and the Path are about the node the address names, whatever its state", async () => {
  const page = await openChat(null);
  const page_ = () => [head().join(" "), zone("chat-thread").slice(1).filter((line) => !/here$|^\[|^<(bot|user-round)/.test(line)).join(" | "), zone("chat-path-current").slice(0, 2).join(" ")];
  const sees: Record<string, unknown> = { "no Run yet": page_() };
  const on = async (what: string, props: Parameters<typeof page.show>[0]) => (await page.show(props), (sees[what] = page_()));
  await on("no node named", { run: chatRun() });
  await on("a finished one", { selectedNodeId: "analyst" });
  await on("one not started, no state of it", { selectedNodeId: "writer" });
  await on("one that waits its turn", { run: chatRun([analyst(), reviewer(), ran("writer", [], { status: "pending" })]) });
  await on("one the Run does not have", { selectedNodeId: "ghost" });
  const scripted = chatRun([analyst(), reviewer(), ran("build", [["completed", "09:05", "09:06"]])]);
  scripted.node_defs.push({ id: "build", node_type: "script", inputs: [], outputs: [] } as never);
  await on("a script", { run: scripted, selectedNodeId: "build" });
  await on("a script alone", { run: { ...scripted, nodes: { build: scripted.nodes.build } } });
  await on("nothing started", { run: chatRun([]), selectedNodeId: null });
  await on("no node at all", { run: { ...chatRun([]), node_defs: [] } });
  await on("an archived Run", { run: chatRun(undefined, { status: "archived" }) });
  await on("its node waits for someone", { run: chatRun([analyst(), reviewer({ status: "awaiting_user" })]) });
  expect(sees).toEqual({
    "no Run yet": ["[<menu> Runs] [<route> Path] [<workflow> Canvas view]", "<message-square> Loading the Run…", "(no chat-path-current)"],
    "no node named": [
      "[<menu> Runs] <loader-circle: Running> ship <chevron-right> Reviewer 2/2 [<check> Approve] [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship | <loader-circle> Reviewer is working… 29m 0s [<square> Interrupt] | {Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
      "Current nodelive <user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    ],
    "a finished one": [
      "[<menu> Runs] <circle-check: Completed> ship <chevron-right> Analyst 2/2 [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship | <loader-circle> Reviewer is working… 29m 0s [<square> Interrupt] | {Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
      "Current nodelive <user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    ],
    "one not started, no state of it": [
      "[<menu> Runs] ship <chevron-right> Writer [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship | <loader-circle> Reviewer is working… 29m 0s [<square> Interrupt] | Writer has not started yet | {Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
      "Current nodelive <user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    ],
    "one that waits its turn": [
      "[<menu> Runs] <circle: Pending> ship <chevron-right> Writer [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship | <loader-circle> Reviewer is working… 29m 0s [<square> Interrupt] | Writer has not started yet | {Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
      "Current nodelive <user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    ],
    "one the Run does not have": [
      "[<menu> Runs] <loader-circle: Running> ship <chevron-right> Reviewer 2/2 [<check> Approve] [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship | <loader-circle> Reviewer is working… 29m 0s [<square> Interrupt] | {Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
      "Current nodelive <user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    ],
    "a script": [
      "[<menu> Runs] <circle-check: Completed> ship <chevron-right> build [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship | <loader-circle> Reviewer is working… 29m 0s [<square> Interrupt] | build is a script node: no conversation | {Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
      "Current nodelive <user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    ],
    "a script alone": [
      "[<menu> Runs] <circle-check: Completed> ship <chevron-right> build [<route> Path] [<workflow> Canvas view]",
      "<message-square> A script node has no conversation",
      "Current nodecompleted <square-terminal: Script> build <circle-check: Completed>",
    ],
    "nothing started": [
      "[<menu> Runs] ship <chevron-right> Analyst [<route> Path] [<workflow> Canvas view]",
      "<message-square> Not started yet, no conversation to show",
      "Current nodepending <bot: Agent> Analyst <circle: Pending>",
    ],
    "no node at all": ["[<menu> Runs] ship [<route> Path] [<workflow> Canvas view]", "<message-square> This Run has no node", "(no chat-path-current)"],
    "an archived Run": [
      "[<menu> Runs] <loader-circle: Running> ship <chevron-right> Reviewer 2/2 [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship",
      "Current noderunning <user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    ],
    "its node waits for someone": [
      "[<menu> Runs] <circle-question-mark: Awaiting you> ship <chevron-right> Reviewer 2/2 [<check> Approve] [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
      "Run started · 08:59 · ship | {Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]",
      "Current nodelive <user-round: Interactive agent> Reviewer 2/2 <circle-question-mark: Awaiting you>",
    ],
  });
});

it("a node's laps are counted the same in the head and in the Path's loop card", async () => {
  const loops = [{ id: "again", kind: "bounded", members: ["analyst", "reviewer"], max_iter: 5 }] as LoopRegion[];
  const edges = [["analyst", "reviewer"], ["reviewer", "analyst"], ["reviewer", "writer"]].map(([from, to]) => ({ source: { node: from, port: "out" }, target: { node: to, port: "in" } })) as EdgeDef[];
  const run = chatRun(undefined, { loop_states: { again: { loop_node_id: "again", current_iter: 2, max_iter: 5, done: false, is_foreach: false } } as never });
  await openChat(run, {}, { loops, edges });
  expect([zone("chat-node-iter", true), zone("chat-path", true)]).toEqual([
    ["2/5‹Lap 2 of 5 of the loop›"],
    [
      "Path",
      "[<panel-right-close> Collapse the Path]",
      "Previous",
      "[<bot: Agent> Analyst‹Analyst› <circle-check: Completed>]‹Open Analyst›",
      "Current nodelive",
      "<user-round: Interactive agent> Reviewer‹Reviewer› 2/5‹Lap 2 of 5 of the loop› <loader-circle: Running>",
      "<cpu> ·‹Model› <gauge> ·‹Effort› <timer> 29m 0s‹Duration: 29m 0s› <coins> ·‹Cost›",
      "[<check>Approve] [<chevron-down> Approve options]",
      "Next · when it completes",
      "[always]‹always›",
      "[<repeat> Analyst 2/5]‹Back to Analyst, lap 2/5›",
      "[always]‹always›",
      "[<bot: Agent> Writer‹Writer› <circle: Pending>]‹Open Writer›",
      "Files",
      "[on Current] [All]",
      "[<chevron-down> Inputs 0]",
      "[<chevron-down> Outputs 0]",
    ],
  ]);
});

it("the terminal takes the thread's place in the same column: the draft goes in the agent's input, unsent, and comes back (CORE-488)", async () => {
  await openChat();
  const zones = () => ["chat-terminal", "chat-conversation", "chat-path-zone", "chat-runs"].filter((id) => screen.queryByTestId(id) && !screen.getByTestId(id).closest("[hidden]"));
  await press("Terminal");
  expect([zones(), ptys(), head(), zone("chat-terminal"), sent()]).toEqual([
    ["chat-terminal", "chat-path-zone", "chat-runs"],
    ["pdo-r1-reviewer-iter-2 open"],
    [
      "[<menu> Runs] <loader-circle: Running> ship <chevron-right> Reviewer 2/2 [<check> Approve] [on <square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]",
    ],
    [
      "<keyboard> pdo-r1-reviewer-iter-2 attached · live [off <copy> Copy selection] [<external-link> Detach to OS terminal] [Back to the conversation]",
    ],
    [],
  ]);
  // The same button brings the thread back, the very one that was read, its rows not asked for again: an empty input leaves the box as it is.
  const read = () => chat.asked(/transcript/).length;
  const [section, reads] = [document.querySelector("[data-testid=chat-conversation] section"), read()];
  await press("Terminal");
  expect([document.contains(section), read() - reads]).toEqual([true, 0]);
  expect([zones(), draft(), sent(), ptys(), toasts()]).toEqual([
    ["chat-conversation", "chat-path-zone", "chat-runs"],
    "",
    ["POST /runs/r1/nodes/reviewer/input/take {\"iter\":2,\"poste\":\"poste-A\"}"],
    ["pdo-r1-reviewer-iter-2 1000"],
    [],
  ]);

  await write("Check v3 too\nand v2");
  const slow = later({ ok: true, iter: 2 });
  chat.on("POST /runs/*/nodes/*/input", slow.answer);
  await press("Terminal");
  // While it goes in, the button does nothing; what is written meanwhile stays.
  await press("Terminal");
  expect(zones()[0]).toBe("chat-terminal");
  slow.release();
  await settled();
  expect([draft(), sent().slice(1), toasts()]).toEqual([
    "",
    ["POST /runs/r1/nodes/reviewer/input {\"iter\":2,\"text\":\"Check v3 too\\nand v2\",\"poste\":\"poste-A\"}"],
    ["success: <circle-check> Your draft is in the agent's input, not sent [<x> Dismiss]"],
  ]);
  chat.on("POST /runs/*/nodes/*/input/take", { ok: true, iter: 2, text: "Check v3 too\nand v2, completed" });
  await press("Back to the conversation");
  expect([zones(), draft(), sent().slice(2)]).toEqual([
    ["chat-conversation", "chat-path-zone", "chat-runs"],
    "Check v3 too\nand v2, completed",
    ["POST /runs/r1/nodes/reviewer/input/take {\"iter\":2,\"poste\":\"poste-A\"}"],
  ]);

  // Written in the box while the input is on its way back: both are kept, one after the other.
  await write("");
  await press("Terminal");
  const back = later({ ok: true, iter: 2, text: "typed there" });
  chat.on("POST /runs/*/nodes/*/input/take", back.answer);
  await press("Terminal");
  await write("written here");
  back.release();
  await settled();
  expect(draft()).toBe("written here\ntyped there");

  // Written while the draft goes in: it is not lost with what was typed.
  const late = later({ ok: true, iter: 2 });
  chat.on("POST /runs/*/nodes/*/input", late.answer);
  await press("Terminal");
  await write("something else");
  late.release();
  await settled();
  expect(draft()).toBe("something else");
});

it("what the agent's input refuses stays where it is, and a toast says why", async () => {
  await openChat();
  const [IN, OUT] = ["POST /runs/*/nodes/*/input", "POST /runs/*/nodes/*/input/take"];
  const refusals = {
    "someone else drives it": new Status(409, { error: "not_pilot", message: "another poste has the terminal" }),
    "a harness PDO does not type in": new Status(409, { error: "input_not_supported" }),
    "no input on its screen": new Status(409, { error: "input_unreadable" }),
    "another refusal": new Status(500, { error: "tmux is gone" }),
  };
  const said: Record<string, unknown[]> = {};
  for (const [why, answer] of Object.entries(refusals)) {
    chat.on(IN, answer);
    chat.on(OUT, answer);
    await write("mine");
    await press("Terminal");
    const going = toasts().at(-1);
    await press("Terminal");
    said[why] = [going, toasts().at(-1), draft()];
  }
  expect(said).toEqual({
    "someone else drives it": [
      "warning: <triangle-alert> Someone else has the terminal: your draft stays in the reply box [<x> Dismiss]",
      "warning: <triangle-alert> Someone else has the terminal: its input stays there [<x> Dismiss]",
      "mine",
    ],
    "a harness PDO does not type in": [
      "warning: <triangle-alert> PDO cannot type into this harness's input: your draft stays in the reply box [<x> Dismiss]",
      "warning: <triangle-alert> PDO cannot read this harness's input: your text stays in the terminal [<x> Dismiss]",
      "mine",
    ],
    "no input on its screen": [
      "warning: <triangle-alert> The terminal shows no input right now: your draft stays in the reply box [<x> Dismiss]",
      "warning: <triangle-alert> The terminal shows no input right now: your text stays there [<x> Dismiss]",
      "mine",
    ],
    "another refusal": [
      "warning: <triangle-alert> Your draft stays in the reply box: tmux is gone [<x> Dismiss]",
      "warning: <triangle-alert> Your text stays in the terminal: tmux is gone [<x> Dismiss]",
      "mine",
    ],
  });
});

it("left another way than by its button, the terminal gives its input back all the same, to its own Run's draft", async () => {
  const page = await openChat();
  const typed = (text: string) => chat.on("POST /runs/*/nodes/*/input/take", { ok: true, iter: 2, text });
  const shown = () => [!!screen.queryByTestId("chat-terminal"), draft(), localStorage.getItem("pdo.draft.r1"), sent().at(-1)];
  await press("Terminal");
  typed("typed in the TUI");
  await page.show({ run: chatRun(undefined, { run_id: "r2" }) });
  expect(shown()).toEqual([false, "", "typed in the TUI", "POST /runs/r1/nodes/reviewer/input/take {\"iter\":2,\"poste\":\"poste-A\"}"]);
  await page.show({ run: chatRun() });
  expect(shown()).toEqual([
    false,
    "typed in the TUI",
    "typed in the TUI",
    "POST /runs/r1/nodes/reviewer/input/take {\"iter\":2,\"poste\":\"poste-A\"}",
  ]);
  // Another node of the same Run, then the page closed.
  await write("");
  await press("Terminal");
  typed("again");
  await page.show({ selectedNodeId: "analyst" });
  expect(shown()).toEqual([false, "again", "again", "POST /runs/r1/nodes/reviewer/input/take {\"iter\":2,\"poste\":\"poste-A\"}"]);
  // A finished node has a kept pane and no input: nothing goes in, nothing comes back.
  const before = sent().length;
  await press("Terminal");
  expect([zone("chat-terminal").join(" "), draft(), sent().length - before]).toEqual([
    "<lock> pdo-r1-analyst-iter-2 no pane kept [off <copy> Copy selection] [Back to the conversation]",
    "again",
    0,
  ]);
  await press("Terminal");
  expect(sent()).toHaveLength(before);
  await page.show({ selectedNodeId: null });
  await write("");
  await press("Terminal");
  typed("the last words");
  await page.close();
  expect([localStorage.getItem("pdo.draft.r1"), sent().at(-1)]).toEqual(["the last words", "POST /runs/r1/nodes/reviewer/input/take {\"iter\":2,\"poste\":\"poste-A\"}"]);
});

it("each Run keeps its own draft, on this device and in its other tabs", async () => {
  const page = await openChat();
  await write("draft of r1");
  await page.show({ run: chatRun(undefined, { run_id: "r2" }) });
  expect(draft()).toBe("");
  await write("draft of r2");
  await page.show({ run: chatRun() });
  expect([draft(), localStorage.getItem("pdo.draft.r1"), localStorage.getItem("pdo.draft.r2")]).toEqual(["draft of r1", "draft of r1", "draft of r2"]);
  // Another tab wrote it, then cleared everything.
  const fromAnotherTab = async (init: StorageEventInit) => (fireEvent(window, new StorageEvent("storage", init)), settled());
  localStorage.setItem("pdo.draft.r1", "from the other tab");
  await fromAnotherTab({ key: "pdo.theme" });
  expect(draft()).toBe("draft of r1");
  await fromAnotherTab({ key: "pdo.draft.r1" });
  expect(draft()).toBe("from the other tab");
  localStorage.clear();
  await fromAnotherTab({ key: null });
  expect(draft()).toBe("");
  await write("x");
  await write("");
  expect(localStorage.getItem("pdo.draft.r1")).toBeNull();
});

it("the Runs and the Path collapse to a rail by their button or by [ and ], and stay so on this device (CORE-481)", async () => {
  const first = await openChat(chatRun(), {}, { runsRail: "the rail of the Runs" });
  const columns = () => ["chat-runs", "chat-path-zone"].map((id) => (screen.getByTestId(id).hasAttribute("data-collapsed") ? `rail: ${zone(id)[0]}` : "open"));
  const seen: unknown[] = [columns()];
  const press_ = async (init: KeyboardEventInit, on?: Element) => (await key(init, on ?? window), await settled(), seen.push([init.key, ...columns()]));
  await press_({ key: "[" });
  await press_({ key: "]" });
  await press_({ key: "]" }, screen.getByTestId("reply-input"));
  await press_({ key: "]" });
  await press_({ key: "[" });
  expect(seen).toEqual([
    ["open", "open"],
    ["[", "rail: the rail of the Runs", "open"],
    ["]", "rail: the rail of the Runs", "rail: [<panel-right-open> Expand the Path] [Path]"],
    ["]", "rail: the rail of the Runs", "rail: [<panel-right-open> Expand the Path] [Path]"],
    ["]", "rail: the rail of the Runs", "open"],
    ["[", "open", "open"],
  ]);
  const kept = () => Object.entries({ ...localStorage }).filter(([key]) => /collaps/i.test(key)).sort();
  await key({ key: "[" }, window);
  expect(kept()).toEqual([["pdo.ui.collapsed.runs", "1"]]);
  await key({ key: "[" }, window);
  await press("Collapse the Path");
  expect(kept()).toEqual([["pdo.ui.collapsed.path", "1"]]);
  await first.close();
  const again = await openChat(chatRun(), {}, { runsRail: "the rail of the Runs" });
  expect([columns(), zone("chat-path-zone", true)[0]]).toEqual([
    ["open", "rail: [<panel-right-open> Expand the Path] [Path]"],
    "[<panel-right-open> Expand the Path] [Path]‹Expand the Path›",
  ]);
  await press("Expand the Path");
  expect(columns()).toEqual(["open", "open"]);
  // A surface over the page, or a phone: the keys do nothing.
  await again.show({ hotkeys: false });
  await key({ key: "[" }, window);
  expect(columns()).toEqual(["open", "open"]);
  await again.show({ hotkeys: true });
  window.innerWidth = 390;
  fireEvent(window, new Event("resize"));
  await key({ key: "[" }, window);
  expect(columns()).toEqual(["open", "open"]);
});

it("on a phone the Runs and the Path are drawers, one at a time, closed by the cross, Escape or the choice made (CORE-465)", async () => {
  window.innerWidth = 390;
  const rows = (
    <>
      <div className="lp-row">Other run</div>
      <input aria-label="Filter" />
    </>
  );
  const page = await openChat(chatRun(), {}, { runsPane: rows });
  const open = () => ["chat-runs", "chat-path-zone"].filter((id) => screen.getByTestId(id).hasAttribute("data-open")).join();
  const seen: string[] = [open()];
  const then = async (what: string, gesture: () => unknown) => (await gesture(), await settled(), seen.push(`${what}: ${open() || "none"}`));
  await then("Runs", () => press("Runs"));
  await then("its cross", () => press("Close Runs"));
  await then("Path", () => press("Path"));
  expect(zone("chat-path-zone").slice(0, 3)).toEqual([
    "Path [<x> Close Path]",
    "Current nodelive",
    "<user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
  ]);
  await then("its cross", () => press("Close Path"));
  await then("Path", () => press("Path"));
  await then("another key", () => key({ key: "a" }, window));
  await then("Escape", () => key({ key: "Escape" }, window));
  await then("Runs", () => press("Runs"));
  await then("its filter", () => fireEvent.click(screen.getByLabelText("Filter")));
  await then("a Run", () => fireEvent.click(screen.getByText("Other run")));
  await then("Path", () => press("Path"));
  await then("the same Run, read again", () => page.show({ run: chatRun() }));
  await then("another Run", () => page.show({ run: chatRun(undefined, { run_id: "r2" }) }));
  expect(seen).toEqual([
    "",
    "Runs: chat-runs",
    "its cross: none",
    "Path: chat-path-zone",
    "its cross: none",
    "Path: chat-path-zone",
    "another key: chat-path-zone",
    "Escape: none",
    "Runs: chat-runs",
    "its filter: chat-runs",
    "a Run: none",
    "Path: chat-path-zone",
    "the same Run, read again: chat-path-zone",
    "another Run: none",
  ]);
});

it("another Run on screen starts its thread at its own bottom, the Path with it", async () => {
  const page = await openChat(chatRun(), { transcripts: { "reviewer/2": thread(says("the end of r1")) } });
  const other = chatRun([ran("analyst", [["running", "09:40"]])], { run_id: "r2", name: "Weekly", pipeline_name: "report", started_at: at("09:39") });
  chat.state.transcripts["analyst/1"] = thread(says("the start of r2"));
  await page.show({ run: other });
  expect([head(), zone("chat-thread-list"), zone("chat-path-current")]).toEqual([
    ["[<menu> Runs] <loader-circle: Running> report <chevron-right> Analyst [<square-terminal> Terminal] [<route> Path] [<workflow> Canvas view]"],
    [
      "Run started · 09:39 · report",
      "<bot: Agent> Analyst <loader-circle: Running> iteration 1 09:40 → 20m 0s",
      "the start of r2",
      "<loader-circle> Analyst is working… 20m 0s [<square> Interrupt]",
    ],
    ["Current nodelive", "<bot: Agent> Analyst <loader-circle: Running>", "<cpu> · <gauge> · <timer> 20m 0s <coins> ·"],
  ]);
});

it("a screen reader hears the name of each part of the page", async () => {
  const parts = () => [...document.querySelectorAll("[aria-label]:not(button)")].filter((el) => !el.closest(".chat-node__body, .d-card, header")).map((el) => `${el.getAttribute("role") ?? el.tagName.toLowerCase()} ${el.getAttribute("aria-label")}`);
  await openChat(undefined, { io: { "reviewer/2": { live: [live("reviewer/2", "report", "09:50")] } }, files: { "reviewer/iter-2/live/report.md": "# Progress" } });
  expect(parts()).toEqual([
    "aside Runs",
    "section Conversation",
    "textarea Reply to the agent",
    "aside Path",
    "div Path of the node",
    "section Current node",
    "img Interactive agent",
    "img Running",
    "section Other nodes",
    "img Agent",
    "img Completed",
    "section Files",
    "img live",
  ]);
});
