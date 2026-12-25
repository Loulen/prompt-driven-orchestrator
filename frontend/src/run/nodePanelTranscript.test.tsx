import { act, fireEvent, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { later, refused, settle } from "../test/daemon";
import { aroundEachPanel, at, calls, click, iteration, look, open, panel, part, press, says, settled, tab, thread } from "../test/nodePanel";
import type { TranscriptEntry } from "../shared/generated/TranscriptEntry";
import { drawScroller } from "../test/scroller";
import { RUN_SEARCH_EVENT } from "./model/runSearch";
import { useRunSearchStore } from "./store/runSearchStore";
import { noteArchived } from "./store/runsList/archivedSinceLoad";

/** The Transcript tab of a node: every entry of an iteration, page by page, and the hit of the Run's search. */
aroundEachPanel();

const lines = (n: number, from = 0) => thread(...Array.from({ length: n }, (_, i) => says(`line ${i + from}`)));
const entries = () => [...document.querySelectorAll<HTMLElement>("[data-entry]")].map((el) => `${el.dataset.entry} ${look(el, true).join(" / ")}${el.dataset.focused ? " *" : ""}`);
const said = () => entries().map((line) => line.replace(/^(\d+) .*?(\w+ \d+)$/, "$2"));
const reads = () => panel.asked(/transcript\?/).map((r) => r.replace(/.*iter=/, "iter=").replace("&after=", " from ").replace("&limit=", " for "));
const drawList = () => drawScroller(".ri-tx__scroll", "[data-entry]");
const order = () => click("transcript-order");

it("the transcript says who spoke, when, and what each tool call did, folded until it is asked", async () => {
  const long = "word ".repeat(300);
  await open({
    node: { iter: 2, iterations: [iteration(1), iteration(2, { status: "running", completed_at: null })] },
    transcript: (iter) => iter === 1 ? thread(says("The first pass.")) : thread(
      says("Which file holds the **spec**?", "prompt", { at: at("09:51:03") }),
      says(long),
      says("<bash-input>pdo complete</bash-input>", "prompt"),
      calls("Read", "spec.md", { output_bytes: 2100 }),
      calls("Edit", "cart.ts", { diff: { added: 3, removed: 1 }, output_bytes: 40 }),
      calls("Bash", "npm test", { status: "error", output_bytes: 3_200_000 }),
      calls("Bash", "npm run build", { status: "pending" }),
    ),
  });
  await tab("Transcript");
  expect([look(document.querySelector(".ri-tx__bar")!, true), screen.getByTestId("transcript-counts").getAttribute("aria-label"), entries().map((l) => l.replace(/(word )+/, "words "))]).toEqual([
    [
      "[<repeat> Iteration 2/2 <chevron-down>]‹Iteration› <message-square> 3 <wrench> 4‹3 messages · 4 tool calls folded› live‹The iteration is live› [<arrow-down-wide-narrow> Newest first] [<search>Search run]‹Search the transcripts of the whole Run (⌘⇧F)›",
    ],
    "3 messages · 4 tool calls",
    [
      "6 [<chevron-right> <wrench> Bash npm run build‹npm run build› <loader-circle>running]",
      "5 [<chevron-right> <wrench> Bash npm test‹npm test› 3.2 MB error]",
      "4 [<chevron-right> <wrench> Edit cart.ts‹cart.ts› +3 −1 40 B]",
      "3 [<chevron-right> <wrench> Read spec.md‹spec.md› 2.1 kB]",
      "2 <user> Prompt / ! pdo complete",
      "1 <bot> Agent / words … / [Show more]",
      "0 <user> Prompt 09:51:03 / Which file holds the spec?",
    ],
  ]);
  expect([part("transcript-start"), reads()]).toEqual([["Start of the transcript"], ["iter=2 from 0 for 50"]]);
  await press("Show more");
  expect(entries().at(-2)!.replace(/(word ?)+/, (all) => `${all.trim().split(" ").length} words `)).toEqual("1 <bot> Agent / 300 words / [Show less]");
  await press("Show less");
  expect(entries().at(-2)!.replace(/(word ?)+/, (all) => `${all.trim().split(" ").length} words `)).toEqual("1 <bot> Agent / 240 words … / [Show more]");

  const slow = later({ input: "npm run build", is_error: false, diff: [], truncated: false });
  panel.on("GET /runs/*/nodes/*/transcript/tools/*", slow.answer);
  const row = (n: number) => document.querySelector(`[data-entry="${n}"]`)!;
  const unfold = async (n: number) => (fireEvent.click(row(n).querySelector("button")!), settled());
  const calledFor = () => panel.asked(/tools/).length;
  await unfold(6);
  expect(look(row(6))).toEqual(["[<chevron-down> <wrench> Bash npm run build <loader-circle>running]", "Loading…"]);
  slow.release();
  await settled();
  expect([look(row(6)), panel.asked(/tools/)]).toEqual([
    ["[<chevron-down> <wrench> Bash npm run build <loader-circle>running]", "Input", "npm run build", "<loader-circle>No output yet"],
    ["GET /runs/r1/nodes/impl/transcript/tools/6?iter=2"],
  ]);
  // Still running, it is read again at each unfold; what is over is read once.
  await unfold(6);
  await unfold(6);
  expect(calledFor()).toBe(2);
  panel.on("GET /runs/*/nodes/*/transcript/tools/*", { input: "npm run build", output: "built", is_error: false, diff: [], truncated: false });
  panel.state.transcript = (iter) => iter === 1 ? thread(says("The first pass.")) : thread(says("Which file?", "prompt"), says(long), says("x"), calls("Read"), calls("Edit"), calls("Bash"), calls("Bash", "npm run build", { output_bytes: 512 }));
  await settle(2000);
  expect([look(row(6)), calledFor()]).toEqual([
    ["[<chevron-down> <wrench> Bash npm run build 512 B]", "Input", "npm run build", "Output", "built"],
    3,
  ]);
  await unfold(6);
  await unfold(6);
  expect(calledFor()).toBe(3);
  panel.on("GET /runs/*/nodes/*/transcript/tools/*", { input: "{}", output: "updated", is_error: false, truncated: false, diff: [{ op: "context", text: "a" }, { op: "remove", text: "b" }, { op: "add", text: "c" }] });
  await unfold(4);
  expect([look(row(4)), [...row(4).querySelectorAll("[data-op]")].map((el) => [(el as HTMLElement).dataset.op, el.textContent])]).toEqual([
    ["[<chevron-down> <wrench> Edit cart.ts +3 −1 40 B]", "a", "- b", "+ c", "Output", "updated"],
    [["context", "  a"], ["remove", "- b"], ["add", "+ c"]],
  ]);
  panel.on("GET /runs/*/nodes/*/transcript/tools/*", refused("The session file is gone"));
  await unfold(3);
  expect(look(row(3))).toEqual(["[<chevron-down> <wrench> Read spec.md 2.1 kB]", "The session file is gone"]);

  const heard = vi.fn();
  window.addEventListener(RUN_SEARCH_EVENT, (e) => heard((e as CustomEvent).detail), { once: true });
  await click("transcript-search-run");
  expect(heard.mock.calls).toEqual([[{ runId: "r1" }]]);
  // The other iteration has its own.
  fireEvent.click(screen.getAllByRole("button", { name: /^Iteration/ }).at(-1)!);
  await settled();
  fireEvent.click(screen.getAllByTestId("iter-option-1").at(-1)!);
  await settled();
  expect([look(document.querySelector(".ri-tx__bar")!), entries(), reads().slice(-1)]).toEqual([
    ["[<repeat> Iteration 1/2 <chevron-down>] <message-square> 1 <wrench> 0 [<arrow-down-wide-narrow> Newest first] [<search>Search run]"],
    ["0 <bot> Agent / The first pass."],
    ["iter=1 from 0 for 50"],
  ]);
});

it("newest first: the end is read first, what is older as one scrolls, what comes lands on top (CORE-81)", async () => {
  const list = drawList();
  const { node } = await open({ transcript: lines(120) });
  await tab("Transcript");
  expect([reads(), list.shows(), part("transcript-more")]).toEqual([
    ["iter=1 from 0 for 50", "iter=1 from 70 for 50"],
    ["Agentline 119", "Agentline 117"],
    ["[+70 older entries · loaded as you scroll]"],
  ]);
  await list.to(30);
  expect([reads().length, list.shows()]).toEqual([2, ["Agentline 89", "Agentline 87"]]);
  await list.to(46);
  expect([reads().slice(-1), list.shows(), part("transcript-more")]).toEqual([
    ["iter=1 from 20 for 50"],
    ["Agentline 73", "Agentline 71"],
    ["[+20 older entries · loaded as you scroll]"],
  ]);
  await click("transcript-more");
  expect([reads().slice(-1), said().length, part("transcript-more"), part("transcript-start")]).toEqual([
    ["iter=1 from 0 for 20"],
    120,
    ["(no transcript-more)"],
    ["Start of the transcript"],
  ]);
  // At the top, the reader sees what comes; lower down, what they read stays where it is.
  await list.to(0);
  panel.state.transcript = lines(121);
  await settle(2000);
  expect([list.shows(), part("transcript-new")]).toEqual([["Agentline 120", "Agentline 118"], ["(no transcript-new)"]]);
  await list.to(10);
  const there = list.shows();
  panel.state.transcript = lines(124);
  await settle(2000);
  expect(list.shows()).toEqual(there);
  expect(part("transcript-new")).toEqual(["[↑ 3 new]"]);
  panel.state.transcript = lines(125);
  await settle(2000);
  expect(part("transcript-new")).toEqual(["[↑ 4 new]"]);
  await click("transcript-new");
  expect([list.shows(), part("transcript-new")]).toEqual([["Agentline 124", "Agentline 122"], ["(no transcript-new)"]]);
  await list.to(20);
  panel.state.transcript = lines(126);
  await settle(2000);
  expect(part("transcript-new")).toEqual(["[↑ 1 new]"]);
  await list.to(0);
  expect(part("transcript-new")).toEqual(["(no transcript-new)"]);
  // The end of the iteration reads what landed as it ended, then nothing more.
  panel.state.transcript = lines(127);
  await node({ status: "completed", completed_at: at("10:01") });
  const count = reads().length;
  await settle(10_000);
  expect([list.shows(), reads().length - count, look(document.querySelector(".ri-tx__bar")!)]).toEqual([
    ["Agentline 126", "Agentline 124"],
    0,
    ["<repeat> Iteration 1 <message-square> 127 <wrench> 0 [<arrow-down-wide-narrow> Newest first] [<search>Search run]"],
  ]);
});

it("a page short of one entry loads it too, as long as the pane has room", async () => {
  await open({ transcript: lines(51) });
  await tab("Transcript");
  expect([reads().slice(1), entries().length]).toEqual([["iter=1 from 1 for 50", "iter=1 from 0 for 1"], 51]);
  const before = reads().length;
  await order();
  expect([reads().slice(before), entries().length]).toEqual([["iter=1 from 0 for 50", "iter=1 from 50 for 50"], 51]);
});

it("one entry left is counted as one, on either side", async () => {
  drawList();
  await open({ transcript: lines(51) });
  await tab("Transcript");
  const newestFirst = part("transcript-more");
  await order();
  expect([newestFirst, part("transcript-more")]).toEqual([["[+1 older entry · loaded as you scroll]"], ["[+1 entry · loaded as you scroll]"]]);
});

it("oldest first: the choice is this device's, for every node; the next page loads near the bottom", async () => {
  const list = drawList();
  const { reopen } = await open({ transcript: lines(120) });
  await tab("Transcript");
  // The browser holds the reader's line itself, but where rows land on top.
  const drawnAs = [screen.getByTestId("transcript-tab").dataset.order];
  await order();
  expect([...drawnAs, screen.getByTestId("transcript-tab").dataset.order]).toEqual(["newest-first", "oldest-first"]);
  expect([look(document.querySelector(".ri-tx__bar")!, true), localStorage.getItem("pdo.ui.transcriptOrder"), reads().slice(2), list.shows(), part("transcript-more")]).toEqual([
    [
      "<repeat> Iteration 1‹Iteration› <message-square> 120 <wrench> 0‹120 messages · 0 tool calls folded› live‹The iteration is live› [<arrow-up-narrow-wide> Oldest first] [<search>Search run]‹Search the transcripts of the whole Run (⌘⇧F)›",
    ],
    "\"oldest-first\"",
    ["iter=1 from 0 for 50"],
    ["Agentline 0", "Agentline 2"],
    ["[+70 entries · loaded as you scroll]"],
  ]);
  // What comes past the pages read is only counted.
  panel.state.transcript = lines(121);
  await settle(2000);
  expect([reads().slice(-1), part("transcript-more"), part("transcript-new")]).toEqual([
    ["iter=1 from 120 for 1"],
    ["[+71 entries · loaded as you scroll]"],
    ["(no transcript-new)"],
  ]);
  await list.to(44);
  expect([reads().length, list.shows()]).toEqual([4, ["Agentline 44", "Agentline 46"]]);
  await list.to(46);
  expect([reads().slice(-1), part("transcript-more")]).toEqual([["iter=1 from 50 for 50"], ["[+21 entries · loaded as you scroll]"]]);
  await list.to(96);
  expect([reads().slice(-1), part("transcript-more"), part("transcript-start")]).toEqual([
    ["iter=1 from 100 for 50"],
    ["(no transcript-more)"],
    ["(no transcript-start)"],
  ]);
  // At the bottom of what is whole, the reader follows; higher up, they are told.
  await list.to(1000);
  panel.state.transcript = lines(123);
  await settle(2000);
  expect([list.shows(), part("transcript-new")]).toEqual([["Agentline 120", "Agentline 122"], ["(no transcript-new)"]]);
  await list.to(50);
  panel.state.transcript = lines(125);
  await settle(2000);
  expect([list.shows(), part("transcript-new")]).toEqual([["Agentline 50", "Agentline 52"], ["[↓ 2 new]"]]);
  await click("transcript-new");
  expect([list.shows(), part("transcript-new")]).toEqual([["Agentline 122", "Agentline 124"], ["(no transcript-new)"]]);
  await reopen();
  await tab("Transcript");
  expect([look(document.querySelector(".ri-tx__bar")!), list.shows()]).toEqual([
    ["<repeat> Iteration 1 <message-square> 125 <wrench> 0 live [<arrow-up-narrow-wide> Oldest first] [<search>Search run]"],
    ["Agentline 0", "Agentline 2"],
  ]);
  await order();
  expect([localStorage.getItem("pdo.ui.transcriptOrder"), list.shows()]).toEqual(['"newest-first"', ["Agentline 124", "Agentline 122"]]);
});

it("a live read starts from the first call still running; one left a page behind no longer holds it (CORE-649)", async () => {
  const start = [says("Go", "prompt"), calls("Read", "a.ts", { status: "pending" }), says("Meanwhile")];
  const { reopen } = await open({ transcript: thread(...start) });
  await tab("Transcript");
  panel.state.transcript = thread(says("Go", "prompt"), calls("Read", "a.ts", { output_bytes: 2100 }), says("Meanwhile"), says("Read."));
  await settle(2000);
  expect([reads(), entries()]).toEqual([
    ["iter=1 from 0 for 50", "iter=1 from 1 for 50"],
    ["3 <bot> Agent / Read.", "2 <bot> Agent / Meanwhile", "1 [<chevron-right> <wrench> Read a.ts‹a.ts› 2.1 kB]", "0 <user> Prompt / Go"],
  ]);
  // Folded, the call that ended is not read.
  expect(panel.asked(/tools/)).toEqual([]);
  // The session died in two calls: the transcript goes on without them, and asks for each again on its own, in turn.
  const died = (n: number, read: object = {}, grep: object = {}) => thread(says("Go", "prompt"), calls("Read", "a.ts", { status: "pending", ...read }), says("Meanwhile"), calls("Grep", "cart", { status: "pending", ...grep }), ...lines(n - 4));
  const beats: Record<string, unknown> = {};
  for (const loaded of [50, 51, 52, 53, 120]) {
    panel.state.transcript = died(loaded);
    await reopen();
    await tab("Transcript");
    const beat = async (transcript: TranscriptEntry[]) => {
      const before = reads().length;
      panel.state.transcript = transcript;
      await settle(2000);
      return [...reads().slice(before).map((read) => read.replace("iter=1 ", "")), entries()[0]];
    };
    beats[`${loaded} loaded`] = [await beat(died(loaded + 2)), await beat(died(loaded + 4)), await beat(died(loaded + 5, { status: "ok" }, { status: "ok" }))];
  }
  expect(beats).toEqual({
    "50 loaded": [
      ["from 1 for 50", "50 <bot> Agent / line 46"],
      ["from 3 for 50", "from 1 for 1", "52 <bot> Agent / line 48"],
      ["from 53 for 50", "from 3 for 1", "54 <bot> Agent / line 50"],
    ],
    "51 loaded": [
      ["from 3 for 50", "from 1 for 1", "52 <bot> Agent / line 48"],
      ["from 53 for 50", "from 3 for 1", "54 <bot> Agent / line 50"],
      ["from 55 for 50", "from 1 for 1", "55 <bot> Agent / line 51"],
    ],
    "52 loaded": [
      ["from 3 for 50", "from 1 for 1", "52 <bot> Agent / line 48"],
      ["from 53 for 50", "from 3 for 1", "55 <bot> Agent / line 51"],
      ["from 56 for 50", "from 1 for 1", "56 <bot> Agent / line 52"],
    ],
    "53 loaded": [
      ["from 53 for 50", "from 1 for 1", "54 <bot> Agent / line 50"],
      ["from 55 for 50", "from 3 for 1", "56 <bot> Agent / line 52"],
      ["from 57 for 50", "from 1 for 1", "57 <bot> Agent / line 53"],
    ],
    "120 loaded": [
      ["from 120 for 50", "from 1 for 1", "121 <bot> Agent / line 117"],
      ["from 122 for 50", "from 3 for 1", "123 <bot> Agent / line 119"],
      ["from 124 for 50", "from 1 for 1", "124 <bot> Agent / line 120"],
    ],
  });
  // Their answers came late: both are shown.
  await settle(2000);
  await order();
  expect(entries().slice(0, 4)).toEqual([
    "0 <user> Prompt / Go",
    "1 [<chevron-right> <wrench> Read a.ts‹a.ts›]",
    "2 <bot> Agent / Meanwhile",
    "3 [<chevron-right> <wrench> Grep cart‹cart›]",
  ]);
});

it("a transcript with nothing to show says why; one that could not be read is asked again", async () => {
  const { node, reopen } = await open();
  await tab("Transcript");
  const now = () => part("transcript-tab", true).slice(1);
  const states: Record<string, unknown> = { running: now() };
  await node({ status: "completed", completed_at: at("10:00") });
  states.completed = now();
  // One of each is counted as one.
  panel.on("GET /runs/*/nodes/*/transcript", { available: true, harness: "claude", entries: thread(says("Hi"), calls("Bash", "ls")), total: 2, messages: 1, tool_calls: 1 });
  await reopen();
  await tab("Transcript");
  expect(screen.getByTestId("transcript-counts").getAttribute("aria-label")).toBe("1 message · 1 tool call");
  const none = { available: false, entries: [], total: 0, messages: 0, tool_calls: 0 };
  for (const [name, page] of Object.entries({ aider: { ...none, harness: "aider" }, "no agent": none })) {
    panel.on("GET /runs/*/nodes/*/transcript", page);
    await reopen();
    await tab("Transcript");
    states[name] = part("transcript-tab", true);
  }
  panel.on("GET /runs/*/nodes/*/transcript", refused("The session file is locked"));
  await reopen({ status: "running", completed_at: null });
  await tab("Transcript");
  states.locked = now();
  panel.on("GET /runs/*/nodes/*/transcript", { available: true, harness: "claude", entries: lines(1), total: 1, messages: 1, tool_calls: 0 });
  await settle(2000);
  states["read again"] = now();
  expect(states).toEqual({
    "running": ["<loader-circle> Waiting for the first message"],
    "completed": ["<message-square> No message"],
    "aider": ["<message-square> Unavailable for aider"],
    "no agent": ["<bot> No agent on this node"],
    "locked": ["<triangle-alert> The session file is locked‹The session file is locked›"],
    "read again": ["<bot> Agent", "line 0", "Start of the transcript"],
  });
});

it("a Run archived under the reader's eyes is read again from its kept copy, its secrets masked", async () => {
  const { reopen, run } = await open({ node: { status: "completed", completed_at: at("10:00") }, transcript: thread(says("The key is secret-in-clear."), says("Done.")) });
  await tab("Transcript");
  expect(entries()).toEqual(["1 <bot> Agent / Done.", "0 <bot> Agent / The key is secret-in-clear."]);
  const before = reads().length;
  act(() => noteArchived("another"));
  await settled();
  expect(reads()).toHaveLength(before);
  const slow = later({ available: true, harness: "claude", entries: thread(says("The key is [masked by PDO].")), total: 1, messages: 1, tool_calls: 0 });
  panel.on("GET /runs/*/nodes/*/transcript", slow.answer);
  act(() => noteArchived("r1"));
  await settled();
  expect(entries()).toEqual([]);
  slow.release();
  await settled();
  expect(entries()).toEqual(["0 <bot> Agent / The key is [masked by PDO]."]);
  // What failed before the archive is not its concern.
  panel.on("GET /runs/*/nodes/*/transcript", refused("The worktree is gone"));
  await run({ run_id: "r2" });
  await reopen();
  await tab("Transcript");
  expect(part("transcript-error")).toEqual(["<triangle-alert> The worktree is gone"]);
  panel.on("GET /runs/*/nodes/*/transcript", later({}).answer);
  act(() => noteArchived("r2"));
  await settled();
  expect(part("transcript-error")).toEqual(["(no transcript-error)"]);
});

const choose = async (index: number, { iter = 1, node_id = "impl", run = "r1" } = {}) => {
  act(() => useRunSearchStore.getState().choose(run, { node_id, iter, hit: { kind: "message", index, speaker: "agent", snippet: { before: "", matched: "", after: "" } } }));
  for (let i = 0; i < 4; i++) await settled();
};
const answers = (query: string) => act(() => {
  useRunSearchStore.getState().open("r1");
  useRunSearchStore.getState().setQuery("still typing");
  useRunSearchStore.getState().settle({ status: "done", error: null, result: { query, hits: [], matched: 1, nodes: [{ node_id: "impl", matched: 1 }], truncated: false, cancelled: false } });
});

it("a hit of the Run's search opens the transcript on it: its pages loaded, unfolded, its word marked", async () => {
  drawList();
  const brought: string[] = [];
  Element.prototype.scrollIntoView = function (this: Element, how) {
    brought.push(`${this.tagName} ${this.closest<HTMLElement>("[data-entry]")!.dataset.entry} ${JSON.stringify(how)}`);
  };
  const all = lines(120).map((entry) => (entry.index === 115 ? { ...entry, text: `Add a **Debounce** ${"x".repeat(1300)}` } : entry.index % 10 === 3 ? { ...calls("Edit", `f${entry.index}.ts`), index: entry.index } : entry));
  const { node, props } = await open({ node: { status: "completed", completed_at: at("10:00"), iter: 2, iterations: [iteration(1), iteration(2)] }, transcript: (iter) => (iter === 1 ? all : lines(3)) });
  // From the I/O tab, on the other iteration.
  answers("debounce");
  await choose(115);
  const focused = () => entries().filter((line) => line.endsWith("*")).map((line) => line.replace(/x{50,}/, (xs) => `${xs.length} x`));
  const marks = () => [...document.querySelectorAll("mark")].map((el) => el.textContent);
  expect([part("detail-tabs-bar"), look(document.querySelector(".ri-tx__bar")!), reads(), focused(), marks(), brought]).toEqual([
    ["[<arrow-left-right> I/O] [on <message-square> Transcript]"],
    ["[<repeat> Iteration 1/2 <chevron-down>] <message-square> 108 <wrench> 12 [<arrow-down-wide-narrow> Newest first] [<search>Search run]"],
    ["iter=1 from 0 for 50", "iter=1 from 70 for 50"],
    ["115 <bot> Agent / Add a Debounce 1300 x / [Show less] *"],
    ["Debounce"],
    ["MARK 115 {\"block\":\"center\"}"],
  ]);
  await choose(5);
  expect([reads().slice(2), focused(), brought.slice(1)]).toEqual([
    ["iter=1 from 20 for 50", "iter=1 from 0 for 20"],
    ["5 <bot> Agent / line 5 *"],
    ["ARTICLE 5 {\"block\":\"center\"}"],
  ]);
  await choose(13);
  expect([focused(), panel.asked(/tools/)]).toEqual([
    ["13 [<chevron-down> <wrench> Edit f13.ts‹f13.ts›] / Input / No output: the session ended before this call returned *"],
    ["GET /runs/r1/nodes/impl/transcript/tools/13?iter=1"],
  ]);
  // Folded by the reader, it stays so; the same hit chosen again unfolds it.
  fireEvent.click(document.querySelector('[data-entry="13"] button')!);
  await settled();
  expect(focused()).toEqual(["13 [<chevron-right> <wrench> Edit f13.ts‹f13.ts›] *"]);
  await choose(13);
  expect([focused(), brought.slice(-2)]).toEqual([
    ["13 [<chevron-down> <wrench> Edit f13.ts‹f13.ts›] / Input / No output: the session ended before this call returned *"],
    ["DIV 13 {\"block\":\"center\"}", "DIV 13 {\"block\":\"center\"}"],
  ]);
  // Followed once: a reader gone to another tab is not called back as the node moves.
  await tab(/^I\/O/);
  await node({ frontmatter_retries: 1 });
  expect(part("detail-tabs-bar")).toEqual(["[on <arrow-left-right> I/O] [<message-square> Transcript]"]);
  // Nor is one who comes back to the node later.
  await props({ selectedNodeId: null });
  await props({ selectedNodeId: "impl" });
  expect(part("detail-tabs-bar")).toEqual(["[on <arrow-left-right> I/O] [<message-square> Transcript]"]);
  // Another iteration's hit is not this one's: the panel goes there; another node's or Run's changes nothing.
  await choose(1, { iter: 2 });
  expect([look(document.querySelector(".ri-tx__bar")!), focused()]).toEqual([
    ["[<repeat> Iteration 2/2 <chevron-down>] <message-square> 3 <wrench> 0 [<arrow-down-wide-narrow> Newest first] [<search>Search run]"],
    ["1 <bot> Agent / line 1 *"],
  ]);
  await tab(/^I\/O/);
  await choose(1, { node_id: "test" });
  await choose(1, { run: "r2" });
  expect(part("detail-tabs-bar")).toEqual(["[on <arrow-left-right> I/O] [<message-square> Transcript]"]);
  await tab("Transcript");
  await order();
  answers("line 1");
  await settled();
  expect(marks()).toEqual(["line 1"]);
  await choose(115);
  expect([reads().slice(-3), focused(), brought.slice(-1)]).toEqual([
    ["iter=1 from 0 for 50", "iter=1 from 50 for 50", "iter=1 from 100 for 50"],
    ["115 <bot> Agent / Add a Debounce 1300 x / [Show less] *"],
    ["ARTICLE 115 {\"block\":\"center\"}"],
  ]);
  // The reader goes to the other iteration by hand: the hit stays behind, on its own.
  await choose(1);
  const onHit = focused();
  fireEvent.click(screen.getAllByRole("button", { name: /^Iteration/ })[0]);
  await settled();
  await click("iter-option-2");
  expect([onHit, look(document.querySelector(".ri-tx__bar")!)[0].slice(0, 25), focused()]).toEqual([["1 <bot> Agent / line 1 *"], "[<repeat> Iteration 2/2 <", []]);
  act(() => useRunSearchStore.getState().close());
  await settled();
  expect([focused(), marks()]).toEqual([[], []]);
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
});
