import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import type { NodeState } from "../shared/generated/NodeState";
import type { TranscriptEntry } from "../shared/generated/TranscriptEntry";
import { analyst, aroundEachChat, at, atWork, block, calls, chat, chatRun, click, hint, look, onSelectNode, openChat, press, ran, reviewer, says, sent, settled, thread, write, zone } from "../test/chatPage";
import { later, refused, settle, Status } from "../test/daemon";

/** What a person does to the agent in the Mode Chat: answer it, choose who reads the answer, interrupt it, approve. */
aroundEachChat();

const field = () => screen.getByTestId<HTMLTextAreaElement>("reply-input");
const enter = async (init: KeyboardEventInit = {}) => (fireEvent.keyDown(field(), { key: "Enter", ...init }), settled());
const box = () => zone("reply-box");
const waits = (awaiting: Record<string, unknown> | null, over: Partial<NodeState> = {}) =>
  reviewer({ status: "awaiting_user", ...(awaiting && { awaiting: { since: at("09:58"), ...awaiting } as never }), ...over });
const scout = (over: Partial<NodeState> = {}) => ran("scout", [["running", "09:40"]], over);
/** A Run whose Scout works alongside Reviewer. */
const abreast = (one: NodeState = reviewer(), other = scout()) => {
  const run = chatRun([analyst(), one, other]);
  run.node_defs.push({ id: "scout", name: "Scout", node_type: "agent", inputs: [], outputs: [] } as never);
  return run;
};

it("a message goes to the agent at work: Enter sends it once, Shift+Enter breaks the line; its bubble is its receipt (CORE-482, CORE-488)", async () => {
  await openChat();
  expect([box(), await hint(screen.getByTestId("reply-send"))]).toEqual([
    ["{Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]"],
    ["Send (Enter)Write a message first"],
  ]);
  await write("first line");
  expect(await hint(screen.getByTestId("reply-send"))).toEqual(["Send (Enter)New line · Shift+Enter"]);
  await enter({ shiftKey: true });
  await enter({ isComposing: true });
  expect(sent()).toEqual([]);
  const slow = later({ ok: true, iter: 2, resumed: false, pilot_elsewhere: false });
  chat.on("POST /runs/*/nodes/*/reply", slow.answer);
  await enter();
  await enter();
  expect([box(), field().value, sent()]).toEqual([
    ["{Reply to the agent: first line} [off <send-horizontal> Sending…]"],
    "first line",
    ["POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"first line\",\"poste\":\"poste-A\"}"],
  ]);
  slow.release();
  await settled();
  expect([box(), field().value]).toEqual([["{Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]"], ""]);
  // By the button, then by Ctrl+Enter.
  await write("again");
  await press(/^Send/);
  await write("and again");
  await enter({ ctrlKey: true });
  await write("   ");
  await enter();
  expect([field().value, sent().slice(1)]).toEqual([
    "   ",
    [
      "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"again\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"and again\",\"poste\":\"poste-A\"}",
    ],
  ]);
});

it("a message that is refused stays in the box, and the box says why until the text changes", async () => {
  await openChat();
  const refusals: Record<string, unknown> = {
    "in the daemon's words": refused("The node no longer has a live session."),
    "a permission dialog holds the terminal (CORE-630)": new Status(409, { error: "harness_dialog_on_screen", message: "a dialog" }),
    "the daemon is away": () => Promise.reject(new TypeError("Failed to fetch")),
  };
  const said: Record<string, unknown> = {};
  await write("go on");
  for (const [why, answer] of Object.entries(refusals)) {
    chat.on("POST /runs/*/nodes/*/reply", answer);
    await enter();
    said[why] = [zone("reply-status"), screen.getByTestId("reply-status").getAttribute("role"), field().value];
  }
  expect(said).toEqual({
    "in the daemon's words": [["Not sent: The node no longer has a live session. Your text is kept."], "alert", "go on"],
    "a permission dialog holds the terminal (CORE-630)": [
      [
        "Not sent: the agent's terminal shows a dialog. A permission request waits there: answer it in the terminal, then send again. Your text is kept.",
        "[<square-terminal>Open terminal]",
      ],
      "alert",
      "go on",
    ],
    "the daemon is away": [
      ["Not sent: Sending the reply failed: could not reach localhost:3000 (Failed to fetch). Your text is kept."],
      "alert",
      "go on",
    ],
  });
  chat.on("POST /runs/*/nodes/*/reply", refusals["a permission dialog holds the terminal (CORE-630)"]);
  await enter();
  await click("reply-open-terminal");
  expect([zone("chat-terminal"), sent().at(-1)]).toEqual([
    [
      "<keyboard> pdo-r1-reviewer-iter-2 attached · live [off <copy> Copy selection] [<external-link> Detach to OS terminal] [Back to the conversation]",
    ],
    "POST /runs/r1/nodes/reviewer/input {\"iter\":2,\"text\":\"go on\",\"poste\":\"poste-A\"}",
  ]);
  await press("Back to the conversation");
  await write("go on then");
  expect(zone("reply-status")).toEqual(["(no reply-status)"]);
});

it("the answers a wait proposes fill the line; several are checked, then sent together (CORE-367, CORE-482)", async () => {
  const page = await openChat(chatRun([analyst(), waits({ cause: "declared", message: "Which one?", options: ["Staging", "Prod", "Both"] })]));
  expect([box(), screen.getByTestId("reply-box").hasAttribute("data-awaiting"), zone("chat-working")]).toEqual([
    [
      "<hand>",
      "Reviewer is waiting for your answer · Which one?",
      "[Staging] [Prod] [Both]",
      "{Reply to the agent: (Answer Reviewer…)} [off <send-horizontal> Send]",
    ],
    true,
    ["(no chat-working)"],
  ]);
  await write("something");
  await click("reply-option-1");
  expect([field().value, document.activeElement === field(), sent()]).toEqual(["Prod", true, []]);
  await enter();
  expect(sent()).toEqual(["POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"Prod\",\"poste\":\"poste-A\"}"]);
  const several = (since: string) => page.nodes(waits({ cause: "declared", message: "Which ones?", options: ["Staging", "Prod", "Both"], multi: true, since }));
  await several(at("09:59"));
  expect([box(), await hint(screen.getByTestId("reply-options-send"))]).toEqual([
    [
      "<hand>",
      "Reviewer is waiting for your answer · Which ones?",
      "[Staging] [Prod] [Both] [off Send selection]",
      "{Reply to the agent: (Answer Reviewer…)} [off <send-horizontal> Send]",
    ],
    ["Check at least one answer first"],
  ]);
  for (const option of [2, 0, 1, 1]) await click(`reply-option-${option}`);
  expect([zone("reply-options"), field().value]).toEqual([["[on Staging] [Prod] [on Both] [Send 2 selected]"], ""]);
  chat.on("POST /runs/*/nodes/*/reply", refused("Not now."));
  await click("reply-options-send");
  expect([zone("reply-options"), zone("reply-status"), sent().at(-1)]).toEqual([
    ["[on Staging] [Prod] [on Both] [Send 2 selected]"],
    ["Not sent: Not now. Your text is kept."],
    "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"Staging, Both\",\"poste\":\"poste-A\"}",
  ]);
  await click("reply-option-1");
  expect(zone("reply-status")).toEqual(["(no reply-status)"]);
  chat.on("POST /runs/*/nodes/*/reply", { ok: true, pilot_elsewhere: false });
  await click("reply-options-send");
  expect([zone("reply-options"), sent().at(-1)]).toEqual([
    ["[Staging] [Prod] [Both] [off Send selection]"],
    "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"Staging, Prod, Both\",\"poste\":\"poste-A\"}",
  ]);
  // Another wait with the same answers starts with none checked; read again, a wait keeps them.
  await click("reply-option-0");
  await several(at("09:59"));
  expect(zone("reply-options").join()).toContain("Send 1 selected");
  await several(at("10:00"));
  expect(zone("reply-options").join()).toContain("Send selection");
});

it("the line above the box says what the agent waits for, in what PDO knows of it (CORE-488)", async () => {
  const page = await openChat();
  const asks = calls("AskUserQuestion", "", { status: "pending", question: { questions: [{ question: "Which DB?", header: "DB", options: [{ label: "SQLite" }], multi_select: false }] } as never });
  const cases: [string, NodeState, TranscriptEntry[]][] = [
    ["it works", reviewer(), atWork()],
    ["a question it declared", waits({ cause: "declared", message: "Which one?" }), thread(says("Done."))],
    ["a question in its last message", waits({ cause: "declared" }), thread(says("Shall I?"))],
    ["its turn ended", waits({ cause: "turn_ended" }), thread(says("Done."))],
    ["a permission", waits({ cause: "declared", message: "Which one?" }), atWork()],
    ["a permission for a call without a summary", waits({ cause: "declared" }), thread(calls("Task", "", { status: "pending" }))],
    ["a native question", waits({ cause: "declared" }), thread(asks)],
    ["no question at all", waits({ cause: "declared" }), thread(calls("Bash", "ls"))],
    ["a dialog of its harness", waits({ cause: "harness_dialog", message: "Trust?", dialog: { id: "managed", title: "Managed settings", hint: "", summary: "trust the settings? 1 (yes) or 2 (exit)" } }), []],
    ["a dialog of another harness", waits({ cause: "harness_dialog", message: "Trust?" }, { harness: "copilot" }), []],
    ["a dialog of a harness PDO has no name for", waits({ cause: "harness_dialog" }, { harness: "aider" }), []],
    ["its children", waits({ cause: "children" }), thread(says("Done."))],
    ["Approve", waits({ cause: "completion_not_released" }), thread(says("Done."))],
    ["a wait of which nothing is known", waits(null), thread(says("Done."))],
  ];
  const said: Record<string, unknown> = {};
  for (const [i, [what, node, entries]] of cases.entries()) {
    chat.state.transcripts["reviewer/2"] = entries;
    await page.show({ run: chatRun([analyst(), node], { run_id: `r${i}` }) });
    said[what] = [zone("chat-input-needed").join(" "), field().placeholder];
  }
  expect(said).toEqual({
    "it works": ["(no chat-input-needed)", "Message Reviewer…"],
    "a question it declared": ["<hand> Reviewer is waiting for your answer · Which one?", "Answer Reviewer…"],
    "a question in its last message": ["<hand> Reviewer is waiting for your answer", "Answer Reviewer…"],
    "its turn ended": ["<hand> Reviewer is waiting for your answer", "Answer Reviewer…"],
    "a permission": [
      "<hand> Reviewer asks your permission in its terminal · to run Bash: npm test [<square-terminal>Open the terminal]",
      "Answer Reviewer…",
    ],
    "a permission for a call without a summary": [
      "<hand> Reviewer asks your permission in its terminal · to run Task [<square-terminal>Open the terminal]",
      "Answer Reviewer…",
    ],
    "a native question": ["<hand> Reviewer is waiting for your answer · Which DB?", "Answer Reviewer…"],
    "no question at all": [
      "<hand> Reviewer is waiting for you · without a question: its terminal shows where it stopped [<square-terminal>Open the terminal]",
      "Answer Reviewer…",
    ],
    "a dialog of its harness": [
      "<hand> Claude Code is asking you in Reviewer's terminal · trust the settings? 1 (yes) or 2 (exit) [<square-terminal>Open the terminal]",
      "Message Reviewer…",
    ],
    "a dialog of another harness": [
      "<hand> Copilot CLI is asking you in Reviewer's terminal · Trust? [<square-terminal>Open the terminal]",
      "Message Reviewer…",
    ],
    "a dialog of a harness PDO has no name for": [
      "<hand> aider is asking you in Reviewer's terminal [<square-terminal>Open the terminal]",
      "Message Reviewer…",
    ],
    "its children": ["(no chat-input-needed)", "Message Reviewer…"],
    "Approve": ["(no chat-input-needed)", "Message Reviewer…"],
    "a wait of which nothing is known": ["(no chat-input-needed)", "Message Reviewer…"],
  });
  // Where only the terminal answers, it opens in the thread's place.
  chat.state.transcripts["reviewer/2"] = atWork();
  await page.show({ run: chatRun([analyst(), waits({ cause: "declared" })]) });
  await click("chat-input-needed-terminal");
  expect(zone("chat-terminal")).toEqual([
    "<keyboard> pdo-r1-reviewer-iter-2 attached · live [off <copy> Copy selection] [<external-link> Detach to OS terminal] [Back to the conversation]",
  ]);
});

it("with two agents at work, the person chooses who reads the message; a phone has no choice (CORE-464, CORE-484)", async () => {
  const page = await openChat(abreast(), { transcripts: { "reviewer/2": thread(says(block('Form([{name: "ok", label: "Back up", type: "check"}], "Deploy")'))) } });
  const to = async (name: string) => (fireEvent.click(within(screen.getByTestId("chat-recipient")).getByRole("button")), await settled(), fireEvent.click(screen.getByRole("option", { name })), settled());
  expect(box()).toEqual(["To [Reviewer <chevron-down>]", "{Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]"]);
  await write("to the one at the bottom");
  await enter();
  await write("to the other");
  fireEvent.click(within(screen.getByTestId("chat-recipient")).getByRole("button"));
  await settled();
  expect(screen.getAllByRole("option").map((el) => look(el).join(" "))).toEqual(["[on <check> Reviewer]", "[Scout]"]);
  fireEvent.click(screen.getByRole("option", { name: "Scout" }));
  await settled();
  // The text is the Run's: it stays when the reader of it changes.
  expect([box(), field().value]).toEqual([
    ["To [Scout <chevron-down>]", "{Reply to the agent: to the other} [<send-horizontal> Send]"],
    "to the other",
  ]);
  await enter();
  expect(sent()).toEqual([
    "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"to the one at the bottom\",\"poste\":\"poste-A\"}",
    "POST /runs/r1/nodes/scout/reply {\"iter\":1,\"text\":\"to the other\",\"poste\":\"poste-A\"}",
  ]);
  // The form of the node on screen is still its own to answer, whoever reads the box.
  await click("injected-form-submit");
  expect(sent().slice(2)).toEqual([`POST /runs/r1/nodes/reviewer/reply {"iter":2,"text":"Form reply: ok: no","poste":"poste-A"}`]);
  // It waits: its line says no more than that, and leads to its thread.
  await page.show({ run: abreast(reviewer(), scout({ status: "awaiting_user", awaiting: { cause: "declared", since: at("09:59") } as never })) });
  expect(zone("chat-input-needed")).toEqual(["<hand>", "Scout is waiting for you · its thread shows what for", "[Show its thread]"]);
  await click("chat-input-needed-thread");
  expect(onSelectNode.mock.calls).toEqual([["scout"]]);
  await page.show({ run: abreast(reviewer(), scout({ status: "awaiting_user", awaiting: { cause: "declared", message: "Which one?", since: at("09:59") } as never })) });
  expect(zone("chat-input-needed")).toEqual(["<hand>", "Scout is waiting for your answer · Which one?"]);
  // Refused by a dialog of that other agent: its terminal is not the one this page opens.
  chat.on("POST /runs/*/nodes/*/reply", new Status(409, { error: "harness_dialog_on_screen" }));
  await write("hello");
  await enter();
  expect(zone("reply-status")).toEqual([
    "Not sent: the agent's terminal shows a dialog. A permission request waits there: answer it in the terminal, then send again. Your text is kept.",
  ]);
  chat.on("POST /runs/*/nodes/*/reply", { ok: true, pilot_elsewhere: false });
  await write("from a phone");
  window.innerWidth = 390;
  act(() => void fireEvent(window, new Event("resize")));
  await settled();
  expect(box()).toEqual(["{Reply to the agent: from a phone} [<send-horizontal> Send]"]);
  await enter();
  expect(sent().at(-1)).toMatch(/^POST \/runs\/r1\/nodes\/reviewer\/reply/);
  window.innerWidth = 1024;
  act(() => void fireEvent(window, new Event("resize")));
  await settled();
  // The one chosen ends: the message goes back to the node at the bottom, then to whoever is left, then to no one.
  await to("Scout");
  await page.show({ run: abreast(reviewer(), ran("scout", [["completed", "09:40", "10:00"]])) });
  expect(box()).toEqual(["{Reply to the agent: (Message Reviewer…)} [off <send-horizontal> Send]"]);
  await page.show({ run: abreast(ran("reviewer", [["completed", "09:11", "10:00"]])) });
  expect(box()).toEqual(["{Reply to the agent: (Message Scout…)} [off <send-horizontal> Send]"]);
  await page.show({ run: abreast(ran("reviewer", [["completed", "09:11", "10:00"]]), ran("scout", [["failed", "09:40", "10:00"]])) });
  expect(box()).toEqual(["(no reply-box)"]);
});

it("the agent's work is said under its last message: the call in progress, since when; it seems to wait after 30 s of silence", async () => {
  const page = await openChat(undefined, { transcripts: { "reviewer/2": thread(says("Go", "prompt", { at: at("09:59") }), says("On it.", "agent", { at: at("09:59") }), calls("Read", "/a"), calls("Bash", "npm test", { status: "pending" })) } });
  const bar = () => [...zone("chat-working"), screen.getByTestId("chat-working").hasAttribute("data-quiet")];
  let other = 1;
  const now = async (...entries: TranscriptEntry[]) => ((chat.state.transcripts["reviewer/2"] = thread(...entries)), await page.show({ run: chatRun(undefined, { run_id: `r${++other}` }) }), bar());
  expect([bar(), look(screen.getByTestId("chat-working-what"), true)]).toEqual([
    ["<loader-circle> Bash npm test 1m 0s [<square> Interrupt]", false],
    ["Bash npm test‹npm test›"],
  ]);
  await settle(3_000);
  expect(bar()).toEqual(["<loader-circle> Bash npm test 1m 3s [<square> Interrupt]", false]);
  const go = says("Go", "prompt", { at: at("09:58") });
  const bars = {
    "between two calls": await now(go, calls("Bash", "npm test")),
    "a call without a summary": await now(go, calls("Task", "", { status: "pending" })),
    "someone wrote since": await now(go, says("And this", "prompt", { at: at("09:59") }), calls("Bash", "npm test")),
    "just said something": await now(go, says("Done.", "agent", { at: new Date(Date.now() - 20_000).toISOString() })),
    "nothing for 30 s": (await settle(11_000), bar()),
    "said without a date": await now(go, says("Done.", "agent", { at: undefined })),
    "no date at all: since the node started": await now(says("Go", "prompt", { at: undefined }), calls("Bash", "ls")),
  };
  expect(bars).toEqual({
    "between two calls": ["<loader-circle> Reviewer is working… 2m 3s [<square> Interrupt]", false],
    "a call without a summary": ["<loader-circle> Task 2m 3s [<square> Interrupt]", false],
    "someone wrote since": ["<loader-circle> Reviewer is working… 1m 3s [<square> Interrupt]", false],
    "just said something": ["<loader-circle> Reviewer is working… 2m 3s [<square> Interrupt]", false],
    "nothing for 30 s": ["Reviewer seems to wait at its prompt 31s [<square> Interrupt]", true],
    "said without a date": ["<loader-circle> Reviewer is working… 2m 14s [<square> Interrupt]", false],
    "no date at all: since the node started": ["<loader-circle> Reviewer is working… 29m 14s [<square> Interrupt]", false],
  });
});

it("Interrupt has the daemon press Escape in the agent's terminal, once, and says why when it could not (CORE-693)", async () => {
  const page = await openChat();
  const pty = () => chat.socket("/sessions/pdo-r1-reviewer-iter-2/pty");
  const answers = (sent: boolean) => (pty().say({ type: "interrupted", sent }), settled());
  await press("Interrupt");
  await press(/Interrupt/);
  expect(zone("chat-working")).toEqual(["<loader-circle> Reviewer is working… 29m 0s [off <square> Interrupt]"]);
  // The answer of a Runner far away: the button waits for it, the socket open.
  await settle(9_000);
  const asked = () => [chat.sockets.filter((s) => s.path.includes("/pty")).length, pty().received, pty().closedWith, ...zone("chat-working")];
  expect(asked()).toEqual([1, ['{"type":"interrupt"}'], null, "<loader-circle> Reviewer is working… 29m 9s [off <square> Interrupt]"]);
  await answers(true);
  expect(asked()).toEqual([1, ['{"type":"interrupt"}'], 1000, "<loader-circle> Reviewer is working… 29m 9s [<square> Interrupt]"]);
  // Someone else drives the terminal: the daemon does not press the key.
  await press("Interrupt");
  pty().say({ type: "role", role: "spectator", pilot: { cols: 80, rows: 24 } });
  await answers(false);
  expect([pty().received, zone("chat-working")]).toEqual([
    ['{"type":"interrupt"}'],
    [
      "<loader-circle> Reviewer is working… 29m 9s [<square> Interrupt]",
      "Read-only — another browser has control. Take control from the terminal bar.",
    ],
  ]);
  expect(screen.getByRole("alert")).toHaveTextContent("another browser has control");
  // The refusal goes with the next try, and with the node it was about.
  await press("Interrupt");
  expect(zone("chat-interrupt-refusal")).toEqual(["(no chat-interrupt-refusal)"]);
  pty().say({ type: "role", role: "spectator", pilot: { cols: 80, rows: 24 } });
  await answers(false);
  expect(zone("chat-interrupt-refusal")).not.toEqual(["(no chat-interrupt-refusal)"]);
  await page.nodes(reviewer({ iter: 3, iterations: [...reviewer().iterations, { iter: 3, status: "running", started_at: at("09:59"), completed_at: null, interactive: true } as never] }));
  expect(zone("chat-working")).toEqual(["<loader-circle> Reviewer is working… 29m 9s [<square> Interrupt]"]);
  chat.refuses = (path) => path.includes("/pty");
  await press("Interrupt");
  await settle(600);
  expect(zone("chat-working")).toEqual([
    "<loader-circle> Reviewer is working… 29m 9s [<square> Interrupt]",
    "The terminal is not reachable: the agent was not interrupted",
  ]);
  // Retry, Start, Restart and Stop are the Canvas's.
  expect(screen.queryAllByRole("button", { name: /^(Retry|Start|Restart|Stop)/ })).toEqual([]);
});

it("Approve is in the head, as a check, and in the Path: one action, for an interactive node alone", async () => {
  const page = await openChat(chatRun([analyst(), waits({ cause: "completion_not_released" })]));
  chat.on("POST /runs/*/commands", { ok: true });
  expect([zone("chat-approve-head"), zone("chat-approve")]).toEqual([["[<check> Approve]"], ["[<check>Approve] [<chevron-down> Approve options]"]]);
  await click("chat-approve-head-btn");
  await click("chat-approve-btn");
  expect(sent()).toEqual([
    "POST /runs/r1/commands {\"kind\":\"mark_node_done\",\"node_id\":\"reviewer\",\"iter\":2}",
    "POST /runs/r1/commands {\"kind\":\"mark_node_done\",\"node_id\":\"reviewer\",\"iter\":2}",
  ]);
  // Another node named: the head no longer names the one to approve.
  await page.show({ selectedNodeId: "analyst" });
  expect([zone("chat-approve-head"), zone("chat-approve")]).toEqual([
    ["(no chat-approve-head)"],
    ["[<check>Approve] [<chevron-down> Approve options]"],
  ]);
  await page.show({ selectedNodeId: null });
  const alone = waits({ cause: "completion_not_released" });
  alone.iterations = alone.iterations.map((lap) => ({ ...lap, interactive: false }));
  await page.nodes({ ...alone, iterations: alone.iterations.map((lap) => ({ ...lap, interactive: lap.iter === 2 })) });
  expect(zone("chat-approve-head")).toEqual(["[<check> Approve]"]);
  await page.nodes({ ...alone, iterations: alone.iterations.map((lap) => ({ ...lap, interactive: lap.iter === 1 })) });
  expect([zone("chat-approve-head"), zone("chat-approve")]).toEqual([["(no chat-approve-head)"], ["(no chat-approve)"]]);
});
