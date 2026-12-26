import { act, fireEvent, screen, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { later, refused, settle, Status } from "../test/daemon";
import type { AwaitingInfo } from "../shared/generated/AwaitingInfo";
import type { NativeQuestionItem } from "../shared/generated/NativeQuestionItem";
import type { NodeState } from "../shared/generated/NodeState";
import { consumeTerminalFocus } from "../session/model/terminalFocusIntent";
import type { SetAside } from "../shared/generated/SetAside";
import { MODAL_FRAME_STORAGE_PREFIX } from "../shared/ui/kit/modalFrameMemory";
import { pinConversationPanel, pinTerminalPanel } from "../test/appearance";
import { aroundEachPanel, at, calls, click, copied, hint, iteration, key, look, open, panel, part, press, says, sent, settled, tab, terms, thread } from "../test/nodePanel";
import { drawScroller } from "../test/scroller";
import { rowsOf } from "../test/terminals";

/** The Conversation of a node: what its agent and a person said, and what a person answers there. */
aroundEachPanel();
beforeEach(pinConversationPanel);

const waits = (awaiting: Partial<AwaitingInfo> = {}, over: Partial<NodeState> = {}): Partial<NodeState> => ({ status: "awaiting_user", awaiting: { cause: "declared", since: at("09:58"), ...awaiting }, ...over });
const rows = () => part("conversation-view", true);
/** The rows of the thread, each on a line, with whose it is. */
const items = () => [...document.querySelectorAll<HTMLElement>(".ri-cv__list > *")].map((el) => `${el.dataset.from ?? el.dataset.kind ?? el.dataset.state ?? el.dataset.testid ?? el.className}: ${look(el).join(" / ")}`);
const box = () => screen.getByTestId<HTMLTextAreaElement>("reply-input");
const type = async (text: string) => (fireEvent.change(box(), { target: { value: text } }), settled());
/** The thread has a size: 100 px a row, 300 px on screen. */
const drawThread = () => drawScroller(".ri-cv__scroll", ".ri-cv__list > *");

it("the thread reads the transcript as a chat: the brief folded, PDO's lines apart, the calls gathered", async () => {
  const { node } = await open({
    transcript: thread(
      says("Add **a cart**.", "prompt"),
      says("On it.\n\n- one\n- two"),
      calls("Read", "/src/cart.ts"),
      calls("Bash", "npm test", { status: "error", output_bytes: 2048 }),
      calls("Edit", "/src/cart.ts", { diff: { added: 3, removed: 1 } }),
      says("  [pdo-runtime] outputs refused: fix them", "prompt"),
      says("[pdo-runtime] the Run is back\n[pdo-answer]\n Euros \n", "prompt"),
      says("[pdo-runtime] back\n[pdo-answer]\n", "prompt"),
      says("Use `euros`", "prompt"),
      calls("Bash", ""),
      says("<task-notification><status>failed</status><summary> npm test ended </summary></task-notification>", "prompt"),
      says("<task-notification><status>failed</status></task-notification>", "prompt"),
      says("<task-notification></task-notification>", "prompt"),
      says("[Request interrupted by user for tool use]", "prompt"),
      says("<local-command-stdout>Set model</local-command-stdout>", "prompt"),
      says("<local-command-stdout></local-command-stdout>", "prompt"),
      says("<bash-input>ls</bash-input>", "prompt"),
      says("<bash-stdout>a.ts</bash-stdout><bash-stderr>warn</bash-stderr>", "prompt"),
      says("<bash-stdout></bash-stdout><bash-stderr></bash-stderr>", "prompt"),
      says("<bash-input></bash-input>", "prompt"),
      calls("Grep", "cart", { status: "ok" }),
      calls("Bash", "npm run build", { status: "pending" }),
    ),
  });
  expect(items()).toEqual([
    "conversation-brief: [<chevron-right> Instructions PDO gave the agent]",
    "agent: On it. / one / two",
    "error: [<circle-x> Read · /src/cart.ts +2 <chevron-right>]",
    "conversation-runtime: PDO: outputs refused: fix them",
    "conversation-runtime: PDO: the Run is back",
    "human: Euros",
    "conversation-runtime: PDO: back",
    "human: Use euros",
    "done: [<circle-check> Bash <chevron-right>]",
    "notice: npm test ended",
    "notice: A background task failed",
    "notice: A background task finished",
    "notice: Interrupted by the user",
    "notice: Set model",
    "notice: A local command ran",
    "human: ! ls",
    "notice: a.ts / warn",
    "notice: The command printed nothing",
    "human: <bash-input></bash-input>",
    "running: [<loader-circle> Bash · npm run build +1 <chevron-right>]",
  ]);
  expect([...look(document.querySelector(".ri-session")!, true).filter((line) => /Session|Terminal|Conversation|Expand/.test(line)), panel.sockets.filter((s) => s.path.includes("/pty")).length]).toEqual([
    "[<square-terminal> Terminal] [on <messages-square> Conversation]",
    "[<file-up> Import files into this node] [off <copy> Copy selection] [<maximize2> Expand conversation]",
    0,
  ]);
  await press("Instructions PDO gave the agent");
  expect(part("conversation-brief")).toEqual(["[<chevron-down> Instructions PDO gave the agent]", "Add a cart."]);
  panel.on("GET /runs/*/nodes/*/transcript/tools/*", { input: '{"command":"npm test"}', output: "1 failed", is_error: true, diff: [], truncated: true });
  fireEvent.click(document.querySelector<HTMLElement>(".ri-cv__actline")!);
  await settled();
  expect(part("conversation-activity-calls")).toEqual([
    "[<chevron-right> <wrench> Read /src/cart.ts]",
    "[<chevron-right> <wrench> Bash npm test 2.0 kB error]",
    "[<chevron-right> <wrench> Edit /src/cart.ts +3 −1]",
  ]);
  fireEvent.click(screen.getAllByTestId("transcript-tool-toggle")[1]);
  await settled();
  expect(part("conversation-activity-calls")).toEqual([
    "[<chevron-right> <wrench> Read /src/cart.ts]",
    "[<chevron-down> <wrench> Bash npm test 2.0 kB error]",
    "Input",
    "{\"command\":\"npm test\"}",
    "Output (error)",
    "1 failed",
    "Output cut · rest in the session file",
    "[<chevron-right> <wrench> Edit /src/cart.ts +3 −1]",
  ]);
  // The step in progress leads the last row; ended with its session, it is not running any more.
  fireEvent.click(document.querySelector<HTMLElement>(".ri-cv__actline")!);
  await settled();
  expect(part("conversation-activity-calls")).toEqual(["(no conversation-activity-calls)"]);
  panel.on("GET /runs/*/nodes/*/transcript/tools/*", { input: "npm run build", is_error: false, diff: [], truncated: false });
  fireEvent.click([...document.querySelectorAll<HTMLElement>(".ri-cv__actline")].at(-1)!);
  await settled();
  fireEvent.click(screen.getAllByTestId("transcript-tool-toggle")[1]);
  await settled();
  const working = look(document.querySelector(".ri-cv__list")!.lastElementChild!);
  await node({ status: "completed", completed_at: at("10:00") });
  expect([working, look(document.querySelector(".ri-cv__list")!.lastElementChild!, true)]).toEqual([
    [
      "[<loader-circle> Bash · npm run build +1 <chevron-down>]",
      "[<chevron-right> <wrench> Grep cart]",
      "[<chevron-down> <wrench> Bash npm run build <loader-circle>running]",
      "Input",
      "npm run build",
      "<loader-circle>No output yet",
    ],
    [
      "[<circle-dashed> Bash · npm run build‹npm run build› no result‹The session ended before this call returned› +1 <chevron-down>]",
      "[<chevron-right> <wrench> Grep cart‹cart›]",
      "[<chevron-down> <wrench> Bash npm run build‹npm run build› no result‹The session ended before this call returned›]",
      "Input",
      "npm run build",
      "No output: the session ended before this call returned",
    ],
  ]);
});

it("the thread follows the agent, leaves a reader where they are, and loads what is older as they go up (CORE-484)", async () => {
  const screenOf = drawThread();
  const all = (n: number) => thread(...Array.from({ length: n }, (_, i) => says(`line ${i}`)));
  const { node } = await open({ transcript: all(120) });
  const reads = () => panel.asked(/transcript\?/).map((r) => r.replace(/.*iter=1&/, ""));
  expect([reads(), screenOf.shows(), look(document.querySelector(".ri-cv__older")!)]).toEqual([
    ["after=0&limit=50", "after=70&limit=50"],
    ["line 117", "line 119"],
    ["[+70 earlier entries · loaded as you scroll]"],
  ]);
  panel.state.transcript = all(122);
  await settle(2000);
  expect([reads().slice(-1), screenOf.shows()]).toEqual([["after=120&limit=50"], ["line 119", "line 121"]]);
  await screenOf.to(20);
  const there = screenOf.shows();
  panel.state.transcript = all(130);
  await settle(2000);
  expect(screenOf.shows()).toEqual(there);
  // Near the top, the page before lands above: what is read does not move.
  await screenOf.to(1);
  expect([reads().slice(-1), screenOf.shows(), look(document.querySelector(".ri-cv__older")!)]).toEqual([
    ["after=20&limit=50"],
    ["line 70", "line 72"],
    ["[+20 earlier entries · loaded as you scroll]"],
  ]);
  await click("conversation-older");
  expect([reads().slice(-1), document.querySelector(".ri-cv__older"), screenOf.shows()]).toEqual([
    ["after=0&limit=20"],
    null,
    ["line 70", "line 72"],
  ]);
  await screenOf.to(1000);
  panel.state.transcript = all(131);
  await settle(2000);
  expect(screenOf.shows()).toEqual(["line 128", "line 130"]);
  // The end of the iteration reads what landed as it ended, then nothing more.
  panel.state.transcript = all(133);
  await node({ status: "completed", completed_at: at("10:01") });
  const before = reads().length;
  await settle(10_000);
  expect([screenOf.shows(), reads().length - before]).toEqual([["line 130", "line 132"], 0]);
});

it("one line left above the thread is counted as one", async () => {
  drawThread();
  await open({ transcript: thread(...Array.from({ length: 51 }, (_, i) => says(`line ${i}`))) });
  expect(look(document.querySelector(".ri-cv__older")!)).toEqual(["[+1 earlier entry · loaded as you scroll]"]);
});

it("the thread follows the agent past a call left without an answer, and shows the answer when it lands (CORE-649)", async () => {
  const session = (n: number, read: "pending" | "ok", grep: "pending" | "ok") =>
    thread(says("Go", "prompt"), calls("Read", "a.ts", { status: read }), says("Meanwhile"), calls("Grep", "cart", { status: grep }), ...Array.from({ length: n - 4 }, (_, i) => says(`line ${i + 4}`)));
  const { reopen } = await open({ transcript: session(50, "pending", "ok") });
  const steps: Record<string, unknown> = {};
  // A page is 50 entries: the calls are in the last one, on its edge, or behind it.
  for (const n of [50, 51, 52, 53, 120]) {
    panel.state.transcript = session(n, "pending", "pending");
    await reopen();
    const beat = async (more: number, read: "pending" | "ok", grep: "pending" | "ok") => {
      panel.state.transcript = session(n + more, read, grep);
      for (let read = 0; read < 3; read++) await settle(2_000);
      return `${items().at(-1)}, ${screen.getAllByTestId("conversation-activity").map((el) => el.dataset.state).join(" ")}`;
    };
    steps[`opened on ${n}`] = [await beat(0, "pending", "pending"), await beat(3, "pending", "pending"), await beat(90, "pending", "pending"), await beat(91, "pending", "ok"), await beat(94, "ok", "ok")];
  }
  expect(steps).toEqual({
    "opened on 50": ["agent: line 49, running running", "agent: line 52, running running", "agent: line 139, running running", "agent: line 140, running done", "agent: line 143, done done"],
    "opened on 51": ["agent: line 50, running running", "agent: line 53, running running", "agent: line 140, running running", "agent: line 141, running done", "agent: line 144, done done"],
    "opened on 52": ["agent: line 51, running running", "agent: line 54, running running", "agent: line 141, running running", "agent: line 142, running done", "agent: line 145, done done"],
    "opened on 53": ["agent: line 52, running running", "agent: line 55, running running", "agent: line 142, running running", "agent: line 143, running done", "agent: line 146, done done"],
    "opened on 120": ["agent: line 119, running running", "agent: line 122, running running", "agent: line 209, running running", "agent: line 210, running done", "agent: line 213, done done"],
  });
});

it("a call its iteration ended without answering says so; its answer is looked for five more times (CORE-662)", async () => {
  const went = (last: "pending" | "ok") => thread(says("Go", "prompt"), calls("Grep", "cart"), says("Building."), calls("Bash", "vite build", { status: last }));
  const { node, reopen } = await open({ transcript: went("pending") });
  const steps: Record<string, unknown> = {};
  for (const [what, status, last] of [["its answer lands", "completed", "ok"], ["it never does", "interrupted", "pending"]] as const) {
    panel.state.transcript = went("pending");
    await reopen({ status: "running", completed_at: null });
    const reads = () => panel.asked(/transcript\?/).length;
    let before = reads();
    await node({ status, completed_at: at("10:00") });
    const seen = [[reads() - before, ...items().slice(1)]];
    panel.state.transcript = went(last);
    before = reads();
    for (let beat = 0; beat < 8; beat++) await settle(2_000);
    steps[what] = [...seen, [reads() - before, ...items().slice(1)]];
  }
  // A failed call keeps its cross beside the one the row names.
  panel.state.transcript = thread(says("Go", "prompt"), calls("Bash", "make", { status: "error" }), calls("Read", "spec.md", { status: "pending" }));
  await reopen({ status: "failed", completed_at: at("10:00") });
  const before = ["done: [<circle-check> Grep · cart <chevron-right>]", "agent: Building."];
  const unanswered = "unanswered: [<circle-dashed> Bash · vite build no result <chevron-right>]";
  expect([steps, items().at(-1)]).toEqual([
    {
      "its answer lands": [[1, ...before, unanswered], [1, ...before, "done: [<circle-check> Bash · vite build <chevron-right>]"]],
      "it never does": [[1, ...before, unanswered], [5, ...before, unanswered]],
    },
    "error: [<circle-x> Read · spec.md no result +1 <chevron-right>]",
  ]);
});

it("a short thread loads what is older until it fills the pane", async () => {
  drawThread();
  const long = thread(...Array.from({ length: 52 }, (_, i) => calls("Bash", `${i}`)));
  await open({ node: { status: "completed", completed_at: at("09:59") }, transcript: long });
  expect([items(), panel.asked(/transcript\?/).map((r) => r.replace(/.*iter=1&/, ""))]).toEqual([
    ["done: [<circle-check> Bash · 0 +51 <chevron-right>]"],
    ["after=0&limit=50", "after=2&limit=50", "after=0&limit=2"],
  ]);
});

it("a thread with nothing in it says why", async () => {
  const { node, reopen } = await open({ node: { status: "pending" } });
  const said: Record<string, string[]> = { pending: rows() };
  await node({ status: "running" });
  said.running = rows();
  await click("conversation-empty-terminal");
  expect(screen.getByTestId("session-view-switch").dataset.mode).toBe("terminal");
  await tab("Conversation");
  await node(waits());
  said.awaiting = rows();
  await reopen({ status: "completed", completed_at: at("09:59") });
  said.completed = rows();
  panel.on("GET /runs/*/nodes/*/transcript", new Status(500, { message: "the file is locked" }));
  await reopen();
  said.failed = rows();
  await reopen({ status: "running" });
  panel.on("GET /runs/*/nodes/*/transcript", { available: true, harness: "claude", entries: thread(says("Back.")), total: 1, messages: 1, tool_calls: 0 });
  await settle(2000);
  said["read again"] = rows();
  expect(said).toEqual({
    "pending": ["<message-square> The node has not started"],
    "running": [
      "<loader-circle> Waiting for the first message",
      "Nothing yet? The agent may be on a dialog only its terminal shows. [Open the terminal]",
    ],
    "awaiting": [
      "<loader-circle> Waiting for the first message",
      "Your input needed",
      "The agent waits on something only its terminal shows: answer it there.",
      "[<square-terminal>Open the terminal]",
    ],
    "completed": ["<message-square> No message"],
    "failed": ["<triangle-alert> the file is locked‹the file is locked›"],
    "read again": ["Back."],
  });
});

it("the tabs keep the Actor's choice; « Open the terminal » is for this wait alone (CORE-363)", async () => {
  const { node } = await open({ node: waits(), transcript: thread(says("Go", "prompt")) });
  const mode = () => screen.getByTestId("session-view-switch").dataset.mode;
  expect(rows()).toEqual([
    "[<chevron-right> Instructions PDO gave the agent]",
    "Your input needed",
    "The agent waits on something only its terminal shows: answer it there.",
    "[<square-terminal>Open the terminal]",
  ]);
  await click("conversation-open-terminal-btn");
  expect([mode(), panel.asked(/appearance/)]).toEqual(["terminal", []]);
  await node({ status: "running", awaiting: undefined });
  expect(mode()).toBe("conversation");
  await node(waits());
  expect(mode()).toBe("conversation");
  await tab("Terminal");
  expect([mode(), panel.asked(/appearance/), await hint(screen.getByTestId("session-tab-conversation"))]).toEqual([
    "terminal",
    ["PUT /actors/me/appearance {\"version\":1,\"elements\":{}}"],
    ["Conversation"],
  ]);
  expect(document.activeElement).not.toBe(terms.last.textarea);
  await tab("Conversation");
  // A click of the mouse on the tab gives the terminal the keyboard; the keys do not.
  fireEvent.click(screen.getByTestId("session-tab-terminal"), { detail: 1 });
  await settled();
  expect([mode(), document.activeElement === terms.last.textarea]).toEqual(["terminal", true]);
  const keyboard = () => document.activeElement === terms.last.textarea;
  await key({ key: "ArrowRight" }, screen.getByTestId("session-tab-terminal"));
  expect(mode()).toBe("conversation");
  await key({ key: "ArrowLeft" }, screen.getByTestId("session-tab-conversation"));
  await settled();
  expect([mode(), keyboard()]).toEqual(["terminal", false]);
  act(() => screen.getByTestId("session-tab-conversation").focus());
  fireEvent.click(screen.getByTestId("session-tab-conversation"), { detail: 1 });
  expect(consumeTerminalFocus()).toBe(false);
  await settled();
  await tab("Terminal");
  expect([mode(), keyboard()]).toEqual(["terminal", false]);
});

it("a node without a conversation shows its terminal, its tab saying why (ADR-0099)", async () => {
  const { reopen, run } = await open({ node: { harness: "aider" } });
  const said: Record<string, unknown> = {};
  const now = async () => [screen.getByTestId("session-view-switch").dataset.mode, ...(await hint(screen.getByTestId("session-tab-conversation"))), ...part("reply-box")];
  panel.on("GET /runs/*/nodes/*/transcript", { available: false, harness: "aider", entries: [], total: 0, messages: 0, tool_calls: 0 });
  await reopen();
  said["a harness not read"] = await now();
  // Known from then on: the panel does not ask again.
  const asked = panel.asked(/transcript/).length;
  await reopen();
  expect(panel.asked(/transcript/)).toHaveLength(asked);
  panel.on("GET /runs/*/nodes/*/transcript", { available: false, entries: [], total: 0, messages: 0, tool_calls: 0 });
  await reopen({ harness: undefined });
  said["no agent"] = await now();
  await run({ node_defs: panel.state.run.node_defs!.map((def) => ({ ...def, node_type: "script" })) });
  await reopen();
  said["a script"] = await now();
  expect(said).toEqual({
    "a harness not read": ["terminal", "PDO does not read the transcript of aider: its terminal is the only view", "(no reply-box)"],
    "no agent": ["terminal", "No agent on this node: its terminal is the only view", "(no reply-box)"],
    "a script": ["terminal", "A script node has no conversation: its terminal shows what it prints", "(no reply-box)"],
  });
});

it("a wait only the terminal can answer leads there (CORE-366)", async () => {
  const { node } = await open();
  const last: Record<string, Parameters<typeof thread>> = {
    "a question said": [says("Which one?")],
    "a call blocked": [says("Hm"), calls("Bash", "rm -rf", { status: "pending" })],
    "a call done": [says("Hm"), calls("Bash", "ls")],
    "a person last": [says("Go", "prompt")],
  };
  const waitsOn: Record<string, Partial<NodeState>> = {
    "a wait without a word": waits(),
    "a question of the wait": waits({ message: "Which one?" }),
    "a turn over": waits({ cause: "turn_ended" }),
    "running": { status: "running", awaiting: undefined },
  };
  const table: Record<string, string> = {};
  for (const [name, entries] of Object.entries(last)) {
    for (const [wait, over] of Object.entries(waitsOn)) {
      panel.state.transcript = thread(...entries);
      await node(over);
      await settle(2000);
      table[`${name}, ${wait}`] = part("conversation-open-terminal").length > 1 ? "Open the terminal" : "-";
    }
  }
  expect(table).toEqual({
    "a question said, a wait without a word": "-",
    "a question said, a question of the wait": "-",
    "a question said, a turn over": "-",
    "a question said, running": "-",
    "a call blocked, a wait without a word": "Open the terminal",
    "a call blocked, a question of the wait": "Open the terminal",
    "a call blocked, a turn over": "-",
    "a call blocked, running": "-",
    "a call done, a wait without a word": "Open the terminal",
    "a call done, a question of the wait": "-",
    "a call done, a turn over": "-",
    "a call done, running": "-",
    "a person last, a wait without a word": "Open the terminal",
    "a person last, a question of the wait": "-",
    "a person last, a turn over": "-",
    "a person last, running": "-",
  });
});

const question = (over: Partial<NativeQuestionItem> = {}): NativeQuestionItem => ({ header: "Layout", question: "Which layout?", multi_select: false, options: [{ label: "Grid", description: "Two columns" }, { label: "List", description: "" }], ...over });
const asks = (questions: NativeQuestionItem[], over: object = {}, answers?: string[]) => calls("AskUserQuestion", "", { status: "pending", question: { questions, ...(answers ? { answers } : {}) }, ...over });

it("a native question is answered in its card: one option, several, or one's own words (CORE-366)", async () => {
  await open({
    node: waits(),
    transcript: thread(says("Let me ask.", "agent"), asks([question(), question({ header: "", question: "Which fields?", multi_select: true, options: [{ label: "Name", description: "" }, { label: "Price", description: "" }, { label: "Stock", description: "" }] })])),
  });
  const card = () => [...part("question-card"), JSON.stringify(screen.getByTestId("question-card").dataset)];
  expect(card()).toEqual([
    "Your input needed",
    "Layout · Which layout?",
    "[Grid Two columns] [List]",
    "{Other answer to: Which layout?: (Other, or add a note…)}",
    "Which fields?",
    "[Name] [Price] [Stock]",
    "{Other answer to: Which fields?: (Other, or add a note…)}",
    "[off Submit answers]",
    "{\"state\":\"open\",\"testid\":\"question-card\"}",
  ]);
  expect(await hint(screen.getByTestId("question-submit"))).toEqual(["Answer every question, then submit."]);
  // A click of these tests goes through a group that is off: a person's does not.
  expect(screen.getByTestId("question-chip-0-0")).toBeEnabled();
  expect([screen.getAllByRole("radio").map((el) => el.textContent), screen.getAllByRole("checkbox").map((el) => el.textContent)]).toEqual([["GridTwo columns", "List"], ["Name", "Price", "Stock"]]);
  const other = async (q: number, text: string) => (fireEvent.change(screen.getByTestId(`question-other-${q}`), { target: { value: text } }), settled());
  const picks = () => part("question-card").filter((line) => /^\[|\{/.test(line));
  const steps: unknown[] = [];
  for (const step of [
    () => click("question-chip-0-0"),
    () => click("question-chip-0-1"),
    () => other(0, "Carousel"),
    () => click("question-chip-0-0"),
    () => other(0, "  "),
    () => click("question-chip-1-2"),
    () => click("question-chip-1-0"),
    () => other(1, " and tags "),
    () => click("question-chip-1-2"),
  ]) {
    await step();
    steps.push(picks());
  }
  expect(steps).toEqual([
    [
      "[on Grid Two columns] [List]",
      "{Other answer to: Which layout?: (Other, or add a note…)}",
      "[Name] [Price] [Stock]",
      "{Other answer to: Which fields?: (Other, or add a note…)}",
      "[off Submit answers]",
    ],
    [
      "[Grid Two columns] [on List]",
      "{Other answer to: Which layout?: (Other, or add a note…)}",
      "[Name] [Price] [Stock]",
      "{Other answer to: Which fields?: (Other, or add a note…)}",
      "[off Submit answers]",
    ],
    [
      "[Grid Two columns] [List]",
      "{Other answer to: Which layout?: Carousel}",
      "[Name] [Price] [Stock]",
      "{Other answer to: Which fields?: (Other, or add a note…)}",
      "[off Submit answers]",
    ],
    [
      "[on Grid Two columns] [List]",
      "{Other answer to: Which layout?: (Other, or add a note…)}",
      "[Name] [Price] [Stock]",
      "{Other answer to: Which fields?: (Other, or add a note…)}",
      "[off Submit answers]",
    ],
    [
      "[on Grid Two columns] [List]",
      "{Other answer to: Which layout?: }",
      "[Name] [Price] [Stock]",
      "{Other answer to: Which fields?: (Other, or add a note…)}",
      "[off Submit answers]",
    ],
    [
      "[on Grid Two columns] [List]",
      "{Other answer to: Which layout?: }",
      "[Name] [Price] [on Stock]",
      "{Other answer to: Which fields?: (Other, or add a note…)}",
      "[Submit answers]",
    ],
    [
      "[on Grid Two columns] [List]",
      "{Other answer to: Which layout?: }",
      "[on Name] [Price] [on Stock]",
      "{Other answer to: Which fields?: (Other, or add a note…)}",
      "[Submit answers]",
    ],
    [
      "[on Grid Two columns] [List]",
      "{Other answer to: Which layout?: }",
      "[on Name] [Price] [on Stock]",
      "{Other answer to: Which fields?: and tags }",
      "[Submit answers]",
    ],
    [
      "[on Grid Two columns] [List]",
      "{Other answer to: Which layout?: }",
      "[on Name] [Price] [Stock]",
      "{Other answer to: Which fields?: and tags }",
      "[Submit answers]",
    ],
  ]);
  expect(document.activeElement).toBe(document.body);
  expect(within(screen.getByTestId("question-card")).queryByRole("alert")).toBeNull();
  panel.on("POST /runs/*/nodes/*/native-question/answer", new Status(409, { error: "already_answered", message: "Already answered in the terminal" }));
  await click("question-submit");
  expect(card().slice(-3)).toEqual(["[Submit answers]", "Already answered in the terminal", "{\"state\":\"open\",\"testid\":\"question-card\"}"]);
  expect(within(screen.getByTestId("question-card")).getByRole("alert").textContent).toBe("Already answered in the terminal");
  const slow = later({ ok: true });
  panel.on("POST /runs/*/nodes/*/native-question/answer", slow.answer);
  await click("question-submit");
  expect(card().slice(-4)).toEqual([
    "[on Name] [Price] [Stock]",
    "{Other answer to: Which fields?: and tags }",
    "[off <loader-circle>Sending…]",
    "{\"state\":\"open\",\"testid\":\"question-card\"}",
  ]);
  await click("question-submit");
  slow.release();
  await settled();
  expect([card().slice(-4), await hint(screen.getByTestId("question-submit"))]).toEqual([
    [
      "[on Name] [Price] [Stock]",
      "{Other answer to: Which fields?: and tags }",
      "[off Submit answers]",
      "{\"state\":\"open\",\"testid\":\"question-card\"}",
    ],
    ["Sent: the agent receives your answers"],
  ]);
  expect(screen.getByTestId("question-chip-0-0")).toBeDisabled();
  await settle(19_000);
  expect(part("question-stale")).toEqual(["(no question-stale)"]);
  await settle(1000);
  expect(part("question-stale")).toEqual([
    "Still open? The dialog may not have taken the answer: check it in the terminal. [<square-terminal>Open the terminal]",
  ]);
  expect(sent()).toEqual([
    "POST /runs/r1/nodes/impl/native-question/answer {\"iter\":1,\"index\":1,\"answers\":[{\"choices\":[0]},{\"choices\":[0],\"other\":\"and tags\"}]}",
    "POST /runs/r1/nodes/impl/native-question/answer {\"iter\":1,\"index\":1,\"answers\":[{\"choices\":[0]},{\"choices\":[0],\"other\":\"and tags\"}]}",
  ]);
  await click("question-stale-terminal");
  expect(screen.getByTestId("session-view-switch").dataset.mode).toBe("terminal");
});

it("a native question that is not the reader's to answer there is read only", async () => {
  const one = [question()];
  const { node, run, reopen } = await open({ node: { status: "running" }, transcript: thread(asks(one)) });
  const card = () => [...part("question-card"), screen.getByTestId("question-card").dataset.state];
  const said: Record<string, unknown> = { "no wait holds it": card() };
  await click("question-open-terminal");
  expect(screen.getByTestId("session-view-switch").dataset.mode).toBe("terminal");
  await node(waits({ cause: "turn_ended" }));
  said["another wait"] = card();
  await run({ set_aside: { since: at("09:59"), phase: "set_aside" } as SetAside });
  await node(waits({}, { set_aside: true }));
  said["set aside"] = card();
  await run({ set_aside: undefined });
  await reopen({ status: "completed", set_aside: false, completed_at: at("09:59") });
  said["the session over"] = card();
  panel.state.transcript = thread(asks(one, { status: "error" }));
  await reopen(waits({}, { completed_at: null }));
  said.closed = card();
  panel.state.transcript = thread(asks([question(), question({ question: "Why?" })], { status: "ok" }, ["List"]));
  await reopen();
  said.answered = card();
  await reopen({ iter: 2, iterations: [iteration(1, { status: "awaiting_user" }), iteration(2, { status: "running", completed_at: null })] });
  panel.state.transcript = thread(asks(one));
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  said["an older iteration"] = card();
  expect(said).toEqual({
    "no wait holds it": [
      "Layout · Which layout?",
      "Grid · List",
      "This question waits in the agent's terminal menu: answer it there. [<square-terminal>Open the terminal]",
      "terminal",
    ],
    "another wait": [
      "Layout · Which layout?",
      "Grid · List",
      "This question waits in the agent's terminal menu: answer it there. [<square-terminal>Open the terminal]",
      "terminal",
    ],
    "set aside": ["Layout · Which layout?", "Grid · List", "Answer in the reply box below: the answer resumes the Run", "set_aside"],
    "the session over": ["Layout · Which layout?", "Grid · List", "Not answered", "closed"],
    "closed": ["Layout · Which layout?", "Grid · List", "Not answered", "closed"],
    "answered": ["Layout · Which layout?", "<check> List", "Layout · Why?", "<check> —", "answered"],
    "an older iteration": ["Layout · Which layout?", "Grid · List", "Not answered", "closed"],
  });
});

it("an option shows the preview the dialog has beside it, and then takes no words of one's own (CORE-542)", async () => {
  const drawn = question({ options: [{ label: "Grid", description: "", preview: "| a | b |\n|---|---|\n| 1 | 2 |" }, { label: "List", description: "", preview: "- one" }, { label: "None", description: "" }] });
  const { reopen } = await open({ node: waits(), transcript: thread(asks([drawn, question({ ...drawn, multi_select: true })])) });
  const said: Record<string, unknown> = { open: part("question-card") };
  await click("question-chip-0-1");
  said["the second picked"] = part("question-preview-0");
  await click("question-chip-0-2");
  said["the third picked"] = part("question-preview-0");
  for (const answer of ["List", "None", "Carousel"]) {
    panel.state.transcript = thread(asks([drawn], { status: "ok" }, [answer]));
    await reopen();
    said[`answered ${answer}`] = part("question-card");
  }
  panel.state.transcript = thread(asks([drawn]));
  await reopen({ status: "running", awaiting: undefined });
  said["in the terminal"] = part("question-card");
  expect(said).toEqual({
    "open": [
      "Your input needed",
      "Layout · Which layout?",
      "a b",
      "1 2",
      "[Grid] [List] [None]",
      "Pick an option. To add a note to it, answer in the terminal.",
      "Layout · Which layout?",
      "a b",
      "1 2",
      "[Grid] [List] [None]",
      "{Other answer to: Which layout?: (Other, or add a note…)}",
      "[off Submit answers]",
    ],
    "the second picked": ["one"],
    "the third picked": ["(no question-preview-0)"],
    "answered List": ["Layout · Which layout?", "one", "<check> List"],
    "answered None": ["Layout · Which layout?", "<check> None"],
    "answered Carousel": ["Layout · Which layout?", "<check> Carousel"],
    "in the terminal": [
      "Layout · Which layout?",
      "a b",
      "1 2",
      "Grid · List · None",
      "This question waits in the agent's terminal menu: answer it there. [<square-terminal>Open the terminal]",
    ],
  });
});

it("a Réponse goes to the agent on Enter; its text stays until it left (CORE-365, CORE-488)", async () => {
  const { node, reopen } = await open();
  const now = () => [...part("reply-box"), `${box().rows} rows`, box().placeholder, box().value];
  const said: Record<string, unknown> = { running: now(), empty: await hint(screen.getByTestId("reply-send")) };
  await node(waits());
  said.awaited = now();
  await node(waits({ cause: "turn_ended" }));
  said["a turn over"] = now();
  await node(waits({ cause: "completion_not_released" }));
  said["to approve"] = now();
  await node(waits({ cause: "child_awaiting" }));
  expect(now()).toEqual(said["to approve"]);
  await node({ status: "running", awaiting: undefined });
  await type("Use euros");
  said.typed = [...now(), ...(await hint(screen.getByTestId("reply-send")))];
  // What sends and what does not.
  const keys: Record<string, unknown> = {};
  for (const [name, init] of Object.entries({ "Shift+Enter": { key: "Enter", shiftKey: true }, "a letter": { key: "e" }, "Enter while composing": { key: "Enter", isComposing: true } })) keys[name] = [await key(init, box()), sent().length];
  panel.on("POST /runs/*/nodes/*/reply", refused("The agent's session is closed.  "));
  await key({ key: "Enter" }, box());
  said.refused = now();
  await type("Use euros!");
  said["typed again"] = now();
  const slow = later({ ok: true, pilot_elsewhere: true });
  panel.on("POST /runs/*/nodes/*/reply", slow.answer);
  await key({ key: "Enter", ctrlKey: true }, box());
  said.sending = now();
  await key({ key: "Enter" }, box());
  slow.release();
  await settled();
  said.sent = now();
  for (const init of [{ metaKey: true }, { ctrlKey: true, shiftKey: true }]) {
    await type("And tax");
    await key({ key: "Enter", ...init }, box());
  }
  await type("  \n");
  await key({ key: "Enter" }, box());
  await type("By the button");
  await click("reply-send");
  expect((box() as HTMLTextAreaElement).value).toBe("");
  expect([said, keys, sent()]).toEqual([
    {
      "running": ["{Reply to the agent: (Message the agent…)} [off <send-horizontal>Send]", "2 rows", "Message the agent…", ""],
      "empty": ["Write a message first"],
      "awaited": ["{Reply to the agent: (Answer the agent…)} [off <send-horizontal>Send]", "3 rows", "Answer the agent…", ""],
      "a turn over": ["{Reply to the agent: (Answer the agent…)} [off <send-horizontal>Send]", "3 rows", "Answer the agent…", ""],
      "to approve": ["{Reply to the agent: (Message the agent…)} [off <send-horizontal>Send]", "2 rows", "Message the agent…", ""],
      "typed": [
        "{Reply to the agent: Use euros} [<send-horizontal>Send]",
        "2 rows",
        "Message the agent…",
        "Use euros",
        "Send (Enter)New line · Shift+Enter",
      ],
      "refused": [
        "{Reply to the agent: Use euros} [<send-horizontal>Send]",
        "Not sent: The agent's session is closed. Your text is kept.",
        "2 rows",
        "Message the agent…",
        "Use euros",
      ],
      "typed again": ["{Reply to the agent: Use euros!} [<send-horizontal>Send]", "2 rows", "Message the agent…", "Use euros!"],
      "sending": ["{Reply to the agent: Use euros!} [off <loader-circle>Sending…]", "2 rows", "Message the agent…", "Use euros!"],
      "sent": ["{Reply to the agent: (Message the agent…)} [off <send-horizontal>Send]", "2 rows", "Message the agent…", ""],
    },
    { "Shift+Enter": [true, 0], "a letter": [true, 0], "Enter while composing": [true, 0] },
    [
      "POST /runs/r1/nodes/impl/reply {\"iter\":1,\"text\":\"Use euros\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/impl/reply {\"iter\":1,\"text\":\"Use euros!\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/impl/reply {\"iter\":1,\"text\":\"And tax\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/impl/reply {\"iter\":1,\"text\":\"By the button\",\"poste\":\"poste-A\"}",
    ],
  ]);
  // The daemon out of reach, and the draft kept on the device while one looks elsewhere.
  panel.down = true;
  await type("Later");
  await key({ key: "Enter" }, box());
  expect(part("reply-status")).toEqual(["Not sent: Sending the reply failed: could not reach localhost:3000 (Failed to fetch). Your text is kept."]);
  expect(screen.getAllByRole("alert")).toContain(screen.getByTestId("reply-status"));
  panel.down = false;
  await reopen();
  expect([box().value, localStorage.getItem("pdo.draft.r1")]).toEqual(["Later", "Later"]);
  await key({ key: "Enter" }, box());
  expect([box().value, localStorage.getItem("pdo.draft.r1")]).toEqual(["", null]);
  await tab("Terminal");
  expect(part("reply-box")).toEqual(["(no reply-box)"]);
});

it("a Réponse refused by a dialog on the agent's screen leads to the terminal, the text kept (CORE-630)", async () => {
  await open();
  panel.on("POST /runs/*/nodes/*/reply", new Status(409, { error: "harness_dialog_on_screen", message: "a dialog is on screen" }));
  await type("Yes");
  await click("reply-send");
  expect([...part("reply-box"), box().value]).toEqual([
    "{Reply to the agent: Yes} [<send-horizontal>Send]",
    "Not sent: the agent's terminal shows a dialog. A permission request waits there: answer it in the terminal, then send again. Your text is kept.",
    "[<square-terminal>Open terminal]",
    "Yes",
  ]);
  await click("reply-open-terminal");
  expect(screen.getByTestId("session-view-switch").dataset.mode).toBe("terminal");
});

it("a Réponse is offered on the iteration at work alone", async () => {
  const { node, run, reopen } = await open();
  const said: Record<string, boolean> = {};
  const offered = () => screen.queryByTestId("reply-box") !== null;
  for (const status of ["pending", "waiting", "running", "awaiting_user", "stale", "completed", "failed", "interrupted"] as const) {
    await node({ status });
    said[status] = offered();
  }
  await reopen({ status: "running", iter: 2, iterations: [iteration(1, { status: "running", completed_at: null }), iteration(2, { status: "running", completed_at: null })] });
  said["the last iteration"] = offered();
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  said["the first one"] = offered();
  await run({ status: "archived" });
  await reopen();
  said.archived = offered();
  expect(said).toEqual({
    "pending": false,
    "waiting": false,
    "running": true,
    "awaiting_user": true,
    "stale": false,
    "completed": false,
    "failed": false,
    "interrupted": false,
    "the last iteration": true,
    "the first one": false,
    "archived": false,
  });
});

it("the answers a wait proposes leave in a click, or are checked and sent together (CORE-367)", async () => {
  const { node } = await open({ node: waits({ options: ["Euros", "Dollars", "Both"] }) });
  await type("a draft");
  expect(part("reply-box")).toEqual(["[Euros] [Dollars] [Both]", "{Reply to the agent: a draft} [<send-horizontal>Send]"]);
  const slow = later({ ok: true, pilot_elsewhere: false });
  panel.on("POST /runs/*/nodes/*/reply", slow.answer);
  await click("reply-option-1");
  expect(part("reply-options")).toEqual(["[off Euros] [off Dollars] [off Both]"]);
  slow.release();
  await settled();
  expect(box().value).toBe("a draft");
  await node(waits({ options: ["Name", "Price", "Stock"], multi: true, since: at("09:59") }));
  const steps: unknown[] = [[part("reply-options"), await hint(screen.getByTestId("reply-options-send"))]];
  for (const id of ["reply-option-2", "reply-option-0", "reply-option-1", "reply-option-1"]) {
    await click(id);
    steps.push(part("reply-options"));
  }
  panel.on("POST /runs/*/nodes/*/reply", refused("The session is closed"));
  await click("reply-options-send");
  steps.push([part("reply-options"), part("reply-status")]);
  await click("reply-option-2");
  steps.push(part("reply-status"));
  await click("reply-option-2");
  panel.on("POST /runs/*/nodes/*/reply", { ok: true, pilot_elsewhere: false });
  await click("reply-options-send");
  steps.push(part("reply-options"));
  await click("reply-option-0");
  await node(waits({ options: ["Name", "Price", "Stock"], multi: true, since: at("10:00") }));
  steps.push(part("reply-options"));
  expect(steps).toEqual([
    [["[Name] [Price] [Stock] [off Send selection]"], ["Check at least one answer first"]],
    ["[Name] [Price] [on Stock] [Send 1 selected]"],
    ["[on Name] [Price] [on Stock] [Send 2 selected]"],
    ["[on Name] [on Price] [on Stock] [Send 3 selected]"],
    ["[on Name] [Price] [on Stock] [Send 2 selected]"],
    [["[on Name] [Price] [on Stock] [Send 2 selected]"], ["Not sent: The session is closed. Your text is kept."]],
    ["(no reply-status)"],
    ["[Name] [Price] [Stock] [off Send selection]"],
    ["[Name] [Price] [Stock] [off Send selection]"],
  ]);
  expect(sent()).toEqual([
    "POST /runs/r1/nodes/impl/reply {\"iter\":1,\"text\":\"Dollars\",\"poste\":\"poste-A\"}",
    "POST /runs/r1/nodes/impl/reply {\"iter\":1,\"text\":\"Name, Stock\",\"poste\":\"poste-A\"}",
    "POST /runs/r1/nodes/impl/reply {\"iter\":1,\"text\":\"Name, Stock\",\"poste\":\"poste-A\"}",
  ]);
  const none: Record<string, string[]> = {};
  for (const [name, over] of Object.entries({ "no option": waits({ options: [] }), "a turn over": waits({ cause: "turn_ended", options: ["A"] }), "the wait lifted": { status: "running", awaiting: { cause: "declared", since: at("09:58"), options: ["A"] } } as Partial<NodeState> })) {
    await node(over);
    none[name] = part("reply-options");
  }
  expect(none).toEqual({ "no option": ["(no reply-options)"], "a turn over": ["(no reply-options)"], "the wait lifted": ["(no reply-options)"] });
});

it("a node set aside keeps its conversation, its last screen and an answer that resumes it (ADR-0133)", async () => {
  const setAside = (over: Partial<SetAside> = {}): SetAside => ({ since: at("09:59"), runner_name: "aws-1", phase: "set_aside", ...over });
  const kept = (text: string, over = {}) => ({ node_id: "impl", iter: 1, text, ...over }) as never;
  pinTerminalPanel();
  const { node, run } = await open({ node: waits({ message: "Which currency?" }, { set_aside: true }), run: { set_aside: setAside() }, transcript: thread(says("Go", "prompt"), says("Which currency?")) });
  panel.on("GET /runs/*/nodes/*/pane", { content: "the last screen", session_name: "", resumed: false, stale: false, source: "snapshot" });
  const said: Record<string, unknown> = { "set aside": items() };
  await tab("Terminal");
  expect([panel.asked(/appearance/), look(document.querySelector(".ri-session")!), rowsOf(terms.last), panel.sockets.filter((s) => s.path.includes("/pty")).length]).toEqual([
    [],
    [
      "[on <square-terminal> Terminal] [<messages-square> Conversation]",
      "[<file-up> Import files into this node] [off <copy> Copy selection] [<maximize2> Expand terminal]",
      "<circle-question-mark: Awaiting you> Add a cart › Implement <repeat> Iteration 1 [<terminal> tmux session: pdo-r1-impl-iter-1 (click to copy, for tmux attach -t)] snapshot · set aside",
      "<moon> Read-only: the last screen before it was set aside. Answer below, or resume to type here. [<play>Resume]",
      "{Reply to the agent: (Answer the agent…)} [off <send-horizontal>Send]",
    ],
    ["the last screen"],
    0,
  ]);
  const before = sent().length;
  await click("set-aside-terminal-resume");
  expect(sent().slice(before)).toEqual(["POST /runs/r1/commands {\"kind\":\"resume_run\"}"]);
  await tab("Conversation");
  const states: Record<string, SetAside> = {
    "refused": setAside({ refusal: "no Runner carries the project" }),
    "in line": setAside({ phase: "waiting", queue_rank: 2 }),
    "in line, answered": setAside({ phase: "waiting", queue_rank: 1, answers: [kept("Dollars", { node_id: "test" }), kept("Yen", { iter: 2 }), kept("Euros")] }),
    "a Runner drains": setAside({ phase: "waiting", waits_because: "aws-2 drains" }),
    "resuming": setAside({ phase: "resuming", resuming_on: "aws-2" }),
    "resuming, answered": setAside({ phase: "resuming", answers: [kept("Euros")] }),
  };
  for (const [name, set_aside] of Object.entries(states)) {
    await run({ set_aside });
    said[name] = items().slice(2);
  }
  await run({ set_aside: setAside() });
  const answers: Record<string, unknown> = {};
  for (const [name, resume] of Object.entries({ kept: { phase: "waiting" }, resuming: { phase: "resuming", runner_name: "aws-2" }, "resuming somewhere": { phase: "resuming" }, refused: { phase: "set_aside", refusal: "no Runner carries the project" } })) {
    panel.on("POST /runs/*/nodes/*/reply", { ok: true, pilot_elsewhere: false, set_aside: { iter: 1, ...resume } });
    await type("Euros");
    await click("reply-send");
    const status = screen.getByTestId("reply-status");
    answers[name] = [status.textContent, status.getAttribute("role"), status.dataset.kind];
  }
  // Back on a Runner: said once, after the answer it read; the Actor's own choice of view returns.
  const back = { at: at("10:01"), runner_name: "aws-2", from_name: "aws-1", took_ms: 17_600, nodes: ["impl"] };
  await run({ set_aside: undefined });
  await node({ status: "running", awaiting: undefined, set_aside: false });
  expect(screen.getByTestId("session-view-switch").dataset.mode).toBe("terminal");
  await tab("Conversation");
  panel.state.transcript = thread(says("Go", "prompt"), says("[pdo-runtime] The Run is back.\n[pdo-answer]\nEuros", "prompt"), says("Euros it is."));
  await settle(2000);
  const resumed: Record<string, object> = {
    "on another Runner": back,
    "on the same": { ...back, from_name: "aws-2", took_ms: 200 },
    "nothing known": { at: at("10:01") },
    "not this node": { ...back, nodes: ["test"] },
  };
  for (const [name, last_resume] of Object.entries(resumed)) {
    await run({ last_resume } as never);
    said[`back ${name}`] = items();
  }
  panel.state.transcript = thread(says("Go", "prompt"), says("[pdo-runtime] The Run is back.", "prompt"), says("Hm"));
  await run({ last_resume: back } as never);
  await settle(2000);
  said["back without an answer"] = items();
  // An older iteration has none of these lines.
  await node({ iter: 2, set_aside: true, iterations: [iteration(1), iteration(2, { status: "awaiting_user", completed_at: null })] });
  await run({ set_aside: setAside(), last_resume: undefined } as never);
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  expect(items().filter((line) => /set aside at/.test(line))).toEqual([]);
  expect([said, answers]).toEqual([
    {
      "set aside": [
        "conversation-brief: [<chevron-right> Instructions PDO gave the agent]",
        "agent: Which currency?",
        "conversation-runtime: PDO: set aside at 09:59 · its place on aws-1 is free · your answer resumes it",
      ],
      "refused": [
        "conversation-runtime: PDO: set aside at 09:59 · its place on aws-1 is free · your answer resumes it",
        "conversation-runtime: PDO: resume refused: no Runner carries the project",
      ],
      "in line": [
        "conversation-runtime: PDO: set aside at 09:59 · its place on aws-1 is free · your answer resumes it",
        "conversation-runtime: PDO: no free place on a Runner that carries it · 2nd in line",
      ],
      "in line, answered": [
        "conversation-runtime: PDO: set aside at 09:59 · its place on aws-1 is free · your answer resumes it",
        "human: Euros",
        "conversation-runtime: PDO: no free place on a Runner that carries it · 1st in line · your answer is kept",
      ],
      "a Runner drains": [
        "conversation-runtime: PDO: set aside at 09:59 · its place on aws-1 is free · your answer resumes it",
        "conversation-runtime: PDO: aws-2 drains",
      ],
      "resuming": [
        "conversation-runtime: PDO: set aside at 09:59 · its place on aws-1 is free · your answer resumes it",
        "conversation-runtime: PDO: resuming on aws-2…",
      ],
      "resuming, answered": [
        "conversation-runtime: PDO: set aside at 09:59 · its place on aws-1 is free · your answer resumes it",
        "human: Euros",
        "conversation-runtime: PDO: resuming on a Runner · your answer is delivered once the agent is back",
      ],
      "back on another Runner": [
        "conversation-brief: [<chevron-right> Instructions PDO gave the agent]",
        "agent: Which currency?",
        "agent: Euros it is.",
        "conversation-runtime: PDO: resumed on aws-2 at 10:01 (was on aws-1) · 18 s · its conversation and its files came back",
      ],
      "back on the same": [
        "conversation-brief: [<chevron-right> Instructions PDO gave the agent]",
        "agent: Which currency?",
        "agent: Euros it is.",
        "conversation-runtime: PDO: resumed on aws-2 at 10:01 · 1 s · its conversation and its files came back",
      ],
      "back nothing known": [
        "conversation-brief: [<chevron-right> Instructions PDO gave the agent]",
        "agent: Which currency?",
        "agent: Euros it is.",
        "conversation-runtime: PDO: resumed on its Runner at 10:01 · its conversation and its files came back",
      ],
      "back not this node": ["conversation-brief: [<chevron-right> Instructions PDO gave the agent]", "agent: Which currency?", "agent: Euros it is."],
      "back without an answer": [
        "conversation-brief: [<chevron-right> Instructions PDO gave the agent]",
        "agent: Which currency?",
        "agent: Euros it is.",
        "conversation-runtime: PDO: resumed on aws-2 at 10:01 (was on aws-1) · 18 s · its conversation and its files came back",
      ],
    },
    {
      "kept": ["Kept · delivered when it resumes", null, "kept"],
      "resuming": ["Sent · it resumes on aws-2, the answer follows", null, "kept"],
      "resuming somewhere": ["Sent · it resumes on a Runner, the answer follows", null, "kept"],
      "refused": ["Kept · no Runner carries the project", "alert", "refused"],
    },
  ]);
});

it("on a Run set aside, a node that is not opens as its reader likes", async () => {
  pinTerminalPanel();
  await open({ node: { status: "completed", completed_at: at("09:58") }, run: { set_aside: { since: at("09:59"), runner_name: "aws-1", phase: "set_aside" } as SetAside } });
  expect(screen.getByTestId("session-view-switch").dataset.mode).toBe("terminal");
});

it("the Conversation has the session's tools: import, copy what is selected, the whole app (CORE-354)", async () => {
  await open({ transcript: thread(says("The cart is in.")) });
  const tools = () => part("session-head").at(-1);
  const select = async (el: Node | null) => {
    const range = document.createRange();
    if (el) range.selectNodeContents(el);
    const selection = document.getSelection()!;
    selection.removeAllRanges();
    if (el) selection.addRange(range);
    act(() => void document.dispatchEvent(new Event("selectionchange")));
    await settled();
  };
  const steps: unknown[] = [tools()];
  await select(screen.getByTestId("node-properties"));
  steps.push(tools());
  await select(screen.getByTestId("conversation-message-agent"));
  steps.push(tools(), await hint(screen.getByTestId("term-copy")));
  await click("term-copy");
  steps.push(copied.join(), await hint(screen.getByTestId("term-copy")));
  await settle(1500);
  steps.push(await hint(screen.getByTestId("term-copy")));
  navigator.clipboard.writeText = async () => Promise.reject(new Error("denied"));
  await click("term-copy");
  steps.push(await hint(screen.getByTestId("term-copy")));
  await select(null);
  steps.push(tools());
  expect(steps).toEqual([
    "[<file-up> Import files into this node] [off <copy> Copy selection] [<maximize2> Expand conversation]",
    "[<file-up> Import files into this node] [off <copy> Copy selection] [<maximize2> Expand conversation]",
    "[<file-up> Import files into this node] [<copy> Copy selection] [<maximize2> Expand conversation]",
    ["Copy selection (Ctrl+C)"],
    "The cart is in.",
    ["Copied"],
    ["Copy selection (Ctrl+C)"],
    ["Copy failed: select and press Ctrl+C"],
    "[<file-up> Import files into this node] [off <copy> Copy failed: select and press Ctrl+C] [<maximize2> Expand conversation]",
  ]);

  // The whole zone goes over the app, its box with it; a field in it keeps its keys, Escape closes.
  const large = () => screen.queryByTestId("conversation-fullsize");
  await press("Expand conversation");
  expect([look(large()!), large()!.getAttribute("aria-label"), screen.getByTestId("app").dataset.panels]).toEqual([
    [
      "[<square-terminal> Terminal] [on <messages-square> Conversation]",
      "[<file-up> Import files into this node] [off <copy> Copy failed: select and press Ctrl+C] [<minimize2> Collapse conversation]",
      "The cart is in.",
      "{Reply to the agent: (Message the agent…)} [off <send-horizontal>Send]",
    ],
    "Conversation of Implement",
    "locked",
  ]);
  const reached: string[] = [];
  const listen = (e: KeyboardEvent) => reached.push(e.key);
  document.addEventListener("keydown", listen);
  await key({ key: "n" }, box());
  act(() => box().blur());
  await key({ key: "m" }, document.body);
  // A field of the page under it does not hear the keys either.
  const under = document.body.appendChild(document.createElement("input"));
  await key({ key: "o" }, under);
  under.remove();
  expect(reached).toEqual(["n"]);
  document.removeEventListener("keydown", listen);
  await key({ key: "Escape" }, box());
  expect(large()).toBeNull();
  const beside = async (el: Element) => (fireEvent.pointerDown(el), fireEvent.pointerUp(el), settled());
  await press("Expand conversation");
  await beside(large()!);
  expect(large()).not.toBeNull();
  await beside(screen.getByTestId("terminal-overlay-backdrop"));
  expect(large()).toBeNull();
  await key({ key: "Enter", ctrlKey: true, shiftKey: true }, box());
  expect([large() !== null, sent()]).toEqual([true, []]);

  // Its import window opens over it, takes the keyboard, and gives it back to the box.
  vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => {});
  await click("term-import");
  expect(part("import-files-modal").slice(0, 2)).toEqual(["<file-up>", "Import files into impl"]);
  await key({ key: "Escape" }, document.body);
  expect([part("import-files-modal"), large() !== null, document.activeElement === box()]).toEqual([["(no import-files-modal)"], true, true]);
  // The shortcut enlarges that window, not the Conversation under it.
  await press("Collapse conversation");
  await click("term-import");
  await key({ key: "Enter", ctrlKey: true, shiftKey: true }, document.body);
  expect([large(), JSON.parse(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}import-files`)!).maximised]).toEqual([null, true]);
});
