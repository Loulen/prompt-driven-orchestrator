import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { setChatBrief } from "../hooks/useChatBrief";
import { analyst, aroundEachChat, at, calls, chat, chatRun, click, drawThread, lap, look, onOpenCanvas, onSelectNode, openChat, press, ran, reads, reviewer, says, sent, settled, thread, write, zone } from "../test/chatPage";
import { later, settle, Status } from "../test/daemon";

/** The thread of the Mode Chat: every node of the Run, one section per lap, as a reader scrolls it. */
aroundEachChat();

const said = (key: string, from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => says(`${key} says ${from + i}`));
const told = (key: string, n: number) => thread(says(`Brief of ${key}`, "prompt"), ...said(key, 1, n));
/** Each lap of the loop said ten things: a section is 1,030 px high, the pane 500. */
const LONG = { transcripts: Object.fromEntries(["analyst/1", "reviewer/1", "analyst/2", "reviewer/2"].map((key) => [key, told(key, 10)])) };
let drawn: ReturnType<typeof drawThread>;
const draw = (heights?: Record<string, number>) => () => (drawn = drawThread(heights));
/** The first and the last line on screen, and what the Path is about. */
const view = () => {
  const lines = drawn.shows();
  return [lines[0], lines.at(-1), zone("chat-path-current").slice(0, 2).join(" ").replace(/<[^>]*> ?/g, "").trim(), zone("chat-back-live").join()];
};
const loading = () => screen.queryAllByTestId("chat-node-loading").map((el) => el.getAttribute("aria-label"));
const flow = () => screen.getByTestId("chat-flow").dataset.slide;

it("holds one section per lap of each agent, in the order they started, under the line of the Run's start", async () => {
  const build = ran("build", [["completed", "09:05", "09:06"]]);
  const alongside = ran("scout", [["awaiting_user", "09:15"]]);
  const lost = ran("lost", [["failed", null]]);
  const bare = ran("bare", [], { status: "completed", iter: 1, started_at: at("09:16"), completed_at: at("09:17") });
  const waits = ran("later", [["waiting", null]]);
  const run = chatRun([analyst(), reviewer({ status: "awaiting_user" }), build, alongside, lost, bare, waits]);
  run.node_defs.push(...["build", "scout", "lost", "bare", "later", "ghost"].map((id) => ({ id, node_type: id === "build" ? "script" : id === "scout" ? undefined : "agent" }) as never));
  const page = await openChat(run, { transcripts: { "scout/1": thread(calls("Bash", "ls -la"), calls("Read", "/repo/README.md")), "lost/1": thread(calls("Bash", "make", { status: "pending" })) } });
  expect([...screen.getByTestId("chat-thread-list").children].map((el) => look(el))).toEqual([
    ["Run started · 08:59 · ship"],
    ["<bot: Agent> Analyst <circle-check: Completed> iteration 1 09:00 → 09:10 10m 0s", "<message-square> No message"],
    ["<user-round: Interactive agent> Reviewer <circle-check: Completed> iteration 1 09:11 → 09:19 8m 0s", "<message-square> No message"],
    [
      "<bot: Agent> scout <circle-question-mark: Awaiting you> iteration 1 09:15 → 45m 0s",
      "[<circle-check> 2 actions · Bash ls -la, Read README.md <chevron-right>]",
      "Your input needed",
      "The agent waits on something only its terminal shows: answer it there.",
      "[<square-terminal>Open the terminal]",
    ],
    ["<bot: Agent> bare <circle-check: Completed> iteration 1 09:16 → 09:17 1m 0s", "<message-square> No message"],
    ["<bot: Agent> Analyst <circle-check: Completed> iteration 2 09:20 → 09:30 10m 0s", "<message-square> No message"],
    [
      "<user-round: Interactive agent> Reviewer <circle-question-mark: Awaiting you> iteration 2 09:31 → 29m 0s",
      "<loader-circle> Waiting for the first message",
    ],
    // It ended before its call was answered (CORE-662).
    ["<bot: Agent> lost <circle-x: Failed> iteration 1", "[<circle-dashed> 1 action · Bash make no result <chevron-right>]"],
  ]);
  expect(screen.getAllByTestId("chat-node-section").map((el) => `${el.dataset.section}${el.dataset.live ? " live" : ""} ${within(el).getByTestId("chat-node-separator").dataset.st}`)).toEqual([
    "analyst/1 done",
    "reviewer/1 done",
    "scout/1 live awaiting",
    "bare/1 done",
    "analyst/2 done",
    "reviewer/2 live awaiting",
    "lost/1 failed",
  ]);
  await page.show({ run: { ...run, status: "archived" } });
  expect(screen.getAllByTestId("chat-node-section").filter((el) => el.dataset.live).length).toEqual(0);
  await page.show({ run: { ...run, started_at: "", node_defs: [] } });
  expect(zone("chat-thread").slice(1)).toEqual(["<message-square> This Run has no node"]);
});

it("opens at its bottom, on the node at work, and reads the sections as they near the screen", async () => {
  await openChat(chatRun(), LONG, {}, draw());
  expect([drawn.shows(), drawn.where(), loading(), reads()]).toEqual([
    [
      "reviewer/2 says 7",
      "reviewer/2 says 8",
      "reviewer/2 says 9",
      "reviewer/2 says 10",
      "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
    ],
    "2960 px down, 0 left",
    ["Analyst, loaded as you scroll", "Reviewer, loaded as you scroll"],
    ["reviewer/2 from 0 for 50", "analyst/2 from 0 for 50"],
  ]);
  // 400 px above the screen, a section is read; the reader stays on the line they were on.
  await drawn.to(2_000);
  expect([view(), drawn.where(), loading(), reads().slice(1)]).toEqual([
    ["analyst/2 says 7", "reviewer/2 says 2", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]"],
    "2000 px down, 960 left",
    ["Analyst, loaded as you scroll", "Reviewer, loaded as you scroll"],
    ["analyst/2 from 0 for 50"],
  ]);
  await drawn.to(1_600);
  expect([view(), drawn.where(), loading(), reads().slice(2)]).toEqual([
    ["analyst/2 says 3", "analyst/2 says 8", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]"],
    "2000 px down, 1360 left",
    ["Analyst, loaded as you scroll"],
    ["reviewer/1 from 0 for 50"],
  ]);
  // Read once, a section stays read.
  await drawn.to(99_999);
  expect([view(), loading()]).toEqual([
    ["reviewer/2 says 7", "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]", "Current nodelive Reviewer 2/2", "(no chat-back-live)"],
    ["Analyst, loaded as you scroll"],
  ]);
});

it("keeps the skeleton of a section until its first rows land, and the line read where it is when they do", async () => {
  await openChat(chatRun(), LONG, {}, draw());
  const slow = later({ available: true, harness: "claude", entries: LONG.transcripts["reviewer/1"], total: 11, messages: 11, tool_calls: 0 });
  chat.on("GET /runs/*/nodes/reviewer/transcript", slow.answer);
  await drawn.to(1_650);
  expect([drawn.shows(), drawn.where(), reads().at(-1), loading()]).toEqual([
    ["analyst/2 says 4", "analyst/2 says 5", "analyst/2 says 6", "analyst/2 says 7", "analyst/2 says 8", "analyst/2 says 9"],
    "1650 px down, 1310 left",
    "reviewer/1 from 0 for 50",
    ["Analyst, loaded as you scroll", "Reviewer, loaded as you scroll"],
  ]);
  slow.release();
  await settled();
  expect([drawn.shows(), drawn.where(), loading()]).toEqual([
    ["analyst/2 says 4", "analyst/2 says 5", "analyst/2 says 6", "analyst/2 says 7", "analyst/2 says 8", "analyst/2 says 9"],
    "2050 px down, 1310 left",
    ["Analyst, loaded as you scroll"],
  ]);
  // What grows above the reader, once drawn, does not move them either.
  await drawn.resize({ "reviewer/1 says 3": 400 });
  expect([drawn.shows(), drawn.where()]).toEqual([
    ["analyst/2 says 4", "analyst/2 says 5", "analyst/2 says 6", "analyst/2 says 7", "analyst/2 says 8", "analyst/2 says 9"],
    "2350 px down, 1310 left",
  ]);
  // The place kept is the last one: read a little higher, what grows under it moves nothing.
  act(() => void (screen.getByTestId("conversation-scroll").scrollTop = 2_150));
  await settle(50);
  await drawn.resize({ "analyst/2 says 4": 400 });
  expect(drawn.where()).toBe("2150 px down, 1810 left");
});

it("the Path follows the section at the reader's eye, sliding their way; the node chosen does not change", async () => {
  await openChat(chatRun(), LONG, {}, draw());
  const read = [[...view(), flow()]];
  // The eye is at 40 % of the pane, 200 px under its top. The last one scrolls to a section already read.
  for (const top of [2_240, 1_900, 1_300, 1_300, 2_600, 99_999]) {
    await drawn.to(top);
    read.push([...view(), flow(), zone("chat-path-live").join()]);
  }
  expect(read).toEqual([
    [
      "reviewer/2 says 7",
      "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
      "Current nodelive Reviewer 2/2",
      "(no chat-back-live)",
      undefined,
    ],
    [
      "analyst/2 says 10",
      "reviewer/2 says 4",
      "Current nodelive Reviewer 2/2",
      "[<arrow-down>Back to Reviewer (live)]",
      undefined,
      "(no chat-path-live)",
    ],
    [
      "analyst/2 says 6",
      "reviewer/2 says 1",
      "On screencompleted Analyst 2/2",
      "[<arrow-down>Back to Reviewer (live)]",
      "down",
      "[<arrow-down>Live node]",
    ],
    ["== analyst/2", "analyst/2 says 5", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]", "down", "[<arrow-down>Live node]"],
    [
      "reviewer/1 says 7",
      "analyst/2 says 1",
      "On screencompleted Reviewer 1/2",
      "[<arrow-down>Back to Reviewer (live)]",
      "down",
      "[<arrow-down>Live node]",
    ],
    ["analyst/2 says 9", "reviewer/2 says 4", "Current nodelive Reviewer 2/2", "[<arrow-down>Back to Reviewer (live)]", "up", "(no chat-path-live)"],
    [
      "reviewer/2 says 7",
      "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
      "Current nodelive Reviewer 2/2",
      "(no chat-back-live)",
      "up",
      "(no chat-path-live)",
    ],
  ]);
  expect([zone("chat-breadcrumb"), onSelectNode.mock.calls]).toEqual([["ship <chevron-right> Reviewer 2/2"], []]);
});

it("brings the reader back to the node at work, from under the thread and from the Path", async () => {
  await openChat(chatRun([analyst(), reviewer()]), LONG, {}, draw());
  await drawn.to(1_700);
  await click("chat-back-live");
  expect([view(), drawn.where().split(", ")[1]]).toEqual([
    ["reviewer/2 says 7", "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]", "Current nodelive Reviewer 2/2", "(no chat-back-live)"],
    "0 left",
  ]);
  await drawn.to(1_700);
  await click("chat-path-live");
  expect([view(), drawn.where().split(", ")[1]]).toEqual([
    ["reviewer/2 says 7", "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]", "Current nodelive Reviewer 2/2", "(no chat-back-live)"],
    "0 left",
  ]);
  // On a phone, from the Path's drawer.
  window.innerWidth = 390;
  act(() => void fireEvent(window, new Event("resize")));
  await drawn.to(1_700);
  await press("Path");
  const drawer = zone("chat-path-zone").slice(0, 4);
  await click("chat-path-live");
  expect([drawer, drawn.where().split(", ")[1]]).toEqual([
    ["Path [<x> Close Path]", "[<arrow-down>Live node]", "On screencompleted", "<bot: Agent> Analyst 2/2 <circle-check: Completed>"],
    "0 left",
  ]);
});

it("a Run that is over ends on its last section, which « Back to » names without « live »", async () => {
  await openChat(chatRun([analyst(), ran("reviewer", [["completed", "09:11", "09:19"], ["completed", "09:31", "09:40"]])], { status: "completed" }), LONG, {}, draw());
  await drawn.to(1_700);
  expect([view(), zone("reply-box")]).toEqual([
    ["analyst/2 says 4", "analyst/2 says 9", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer]"],
    ["(no reply-box)"],
  ]);
});

it("a node that starts adds its section at the bottom: a reader there goes with it, one reading up does not move", async () => {
  const page = await openChat(chatRun(), { transcripts: { ...LONG.transcripts, "writer/1": told("writer/1", 10) } }, {}, draw());
  const done = ran("reviewer", [["completed", "09:11", "09:19"], ["completed", "09:31", "09:57"]]);
  await page.nodes(done, ran("writer", [["running", "09:58", undefined, { interactive: true }]]));
  expect([view(), drawn.where().split(", ")[1], zone("chat-breadcrumb")]).toEqual([
    ["writer/1 says 7", "<loader-circle> Writer is working… 2m 0s [<square> Interrupt]", "Current nodelive Writer", "(no chat-back-live)"],
    "0 left",
    ["ship <chevron-right> Writer"],
  ]);
  await drawn.to(1_700);
  const before = drawn.shows();
  chat.state.transcripts["writer/1"] = told("writer/1", 12);
  await settle(2_000);
  expect(drawn.shows()).toEqual(before);
  await click("chat-back-live");
  expect(view()).toEqual([
    "writer/1 says 9",
    "<loader-circle> Writer is working… 2m 2s [<square> Interrupt]",
    "Current nodelive Writer",
    "(no chat-back-live)",
  ]);
  // At the bottom, what the agent says next comes into view by itself.
  chat.state.transcripts["writer/1"] = told("writer/1", 13);
  await settle(2_000);
  expect(view()).toEqual([
    "writer/1 says 10",
    "<loader-circle> Writer is working… 2m 4s [<square> Interrupt]",
    "Current nodelive Writer",
    "(no chat-back-live)",
  ]);
  // The pane shrinks under a reader at the bottom, a phone's keyboard opening: they stay there.
  await drawn.resize({}, 200);
  expect(view()).toEqual([
    "writer/1 says 13",
    "<loader-circle> Writer is working… 2m 4s [<square> Interrupt]",
    "Current nodelive Writer",
    "(no chat-back-live)",
  ]);
});

it("a node named by the address has its last section brought to the top, and held there until the reader moves", async () => {
  const page = await openChat(chatRun(), LONG, { selectedNodeId: "analyst" }, draw());
  expect([view(), zone("chat-breadcrumb"), zone("chat-thread-note")]).toEqual([
    ["reviewer/1 says 10", "analyst/2 says 5", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]"],
    ["ship <chevron-right> Analyst 2/2"],
    ["(no chat-thread-note)"],
  ]);
  // What lands above and around it does not push it away.
  await drawn.resize({ "reviewer/1 says 2": 700 });
  expect(view()).toEqual(["reviewer/1 says 10", "analyst/2 says 5", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]"]);
  // The reader moves: it is let go.
  await drawn.to(1_900);
  const read = drawn.shows()[0];
  await drawn.resize({ "reviewer/1 says 2": 100 });
  expect([read, drawn.shows()[0]]).toEqual(["reviewer/1 says 7", "reviewer/1 says 7"]);
  // Let go as well by the scrollbar, which turns no wheel.
  await page.show({ selectedNodeId: "reviewer" });
  await page.show({ selectedNodeId: "analyst" });
  await drawn.drag(1_900);
  const dragged = drawn.shows()[0];
  await drawn.resize({ "reviewer/1 says 2": 700 });
  expect([dragged, drawn.shows()[0]]).toEqual([dragged, dragged]);
  // The same node asked again from the Path, then another, then none: the bottom.
  await click("chat-path-live");
  expect(view()).toEqual([
    "reviewer/2 says 7",
    "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
    "Current nodelive Reviewer 2/2",
    "(no chat-back-live)",
  ]);
  await click("chat-path-pick");
  expect([view(), onSelectNode.mock.calls]).toEqual([
    ["reviewer/1 says 10", "analyst/2 says 5", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]"],
    [["analyst"]],
  ]);
  await page.show({ selectedNodeId: "reviewer" });
  expect(view()).toEqual([
    "reviewer/2 says 7",
    "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
    "Current nodelive Reviewer 2/2",
    "(no chat-back-live)",
  ]);
  await page.show({ selectedNodeId: "analyst" });
  expect(view()).toEqual(["reviewer/1 says 10", "analyst/2 says 5", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]"]);
  await page.show({ selectedNodeId: null });
  expect(view()).toEqual([
    "reviewer/2 says 7",
    "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
    "Current nodelive Reviewer 2/2",
    "(no chat-back-live)",
  ]);
});

it("a node named before the Run is known is brought into view once it is", async () => {
  const page = await openChat(null, LONG, { selectedNodeId: "analyst" }, draw());
  await page.show({ run: chatRun() });
  expect(view()).toEqual(["reviewer/1 says 10", "analyst/2 says 5", "On screencompleted Analyst 2/2", "[<arrow-down>Back to Reviewer (live)]"]);
});

it("a short section named comes as high as the thread allows, then to the top once there is room under it", async () => {
  await openChat(chatRun(), { transcripts: { ...LONG.transcripts, "analyst/2": told("analyst/2", 1), "reviewer/2": told("reviewer/2", 1) } }, { selectedNodeId: "analyst" }, draw());
  expect([view(), drawn.where()]).toEqual([
    ["reviewer/1 says 9", "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]", "Current nodelive Reviewer 2/2", "(no chat-back-live)"],
    "1560 px down, 0 left",
  ]);
  chat.state.transcripts["reviewer/2"] = told("reviewer/2", 10);
  await settle(2_000);
  expect([view(), drawn.where()]).toEqual([
    ["reviewer/1 says 10", "reviewer/2 says 4", "Current nodelive Reviewer 2/2", "[<arrow-down>Back to Reviewer (live)]"],
    "1692 px down, 768 left",
  ]);
});

it("a message sent brings the reader down, then what they said to the top with what follows it", async () => {
  await openChat(chatRun(), LONG, {}, draw({ "is working": 40 }));
  await drawn.to(1_700);
  await write("Go on");
  fireEvent.keyDown(screen.getByTestId("reply-input"), { key: "Enter" });
  await settled();
  expect([view(), sent()]).toEqual([
    ["reviewer/2 says 6", "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]", "Current nodelive Reviewer 2/2", "(no chat-back-live)"],
    ["POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"Go on\",\"poste\":\"poste-A\"}"],
  ]);
  // The agent answers at length: the bubble stays in view, at the top.
  chat.state.transcripts["reviewer/2"] = thread(...told("reviewer/2", 10), says("Go on", "prompt"), ...said("reviewer/2", 11, 20));
  await settle(2_000);
  expect([drawn.shows(), drawn.where()]).toEqual([
    ["reviewer/2 says 10", "Go on", "reviewer/2 says 11", "reviewer/2 says 12", "reviewer/2 says 13", "reviewer/2 says 14"],
    "3752 px down, 648 left",
  ]);
  // Only once: what comes next moves nobody.
  chat.state.transcripts["reviewer/2"] = thread(...told("reviewer/2", 10), says("Go on", "prompt"), ...said("reviewer/2", 11, 22));
  await settle(2_000);
  expect(view()).toEqual(["reviewer/2 says 10", "reviewer/2 says 14", "Current nodelive Reviewer 2/2", "[<arrow-down>Back to Reviewer (live)]"]);
});

it("the bubble is waited for even when the transcript has it before the daemon answers; not once the reader left, nor after a minute", async () => {
  const slow = later({ ok: true, pilot_elsewhere: false });
  await openChat(chatRun(), LONG, {}, draw({ "is working": 40 }));
  const send = async (text: string) => (await write(text), fireEvent.keyDown(screen.getByTestId("reply-input"), { key: "Enter" }), settled());
  let held = told("reviewer/2", 10);
  const lands = async (text: string) => {
    held = thread(...held, says(text, "prompt"), ...said(text, 1, 9));
    chat.state.transcripts["reviewer/2"] = held;
    await settle(2_000);
    return [drawn.shows()[0], drawn.where().split(", ")[1]];
  };
  chat.on("POST /runs/*/nodes/*/reply", slow.answer);
  await send("One");
  expect(await lands("One")).toEqual(["reviewer/2 says 10", "548 left"]);
  slow.release();
  await settled();
  // The reader goes away before the bubble is there.
  await send("Two");
  await drawn.to(1_700);
  const before = drawn.shows()[0];
  expect([before, (await lands("Two"))[0]]).toEqual(["analyst/2 says 4", "analyst/2 says 4"]);
  // Too late: the thread follows its bottom, as for anything that comes.
  await send("Three");
  await settle(60_000);
  expect(await lands("Three")).toEqual(["Three says 5", "0 left"]);
});

it("shows the brief PDO gave a node by the person's setting only", async () => {
  await openChat();
  const briefs = () => screen.queryAllByTestId("conversation-brief").map((el) => [el.closest<HTMLElement>("[data-section]")!.dataset.section, look(el)[0]]);
  expect(briefs()).toEqual([]);
  act(() => setChatBrief(true));
  await settled();
  expect(briefs()).toEqual([
    ["analyst/1", "[<chevron-right> Instructions PDO gave the agent]"],
    ["reviewer/1", "[<chevron-right> Instructions PDO gave the agent]"],
    ["analyst/2", "[<chevron-right> Instructions PDO gave the agent]"],
    ["reviewer/2", "[<chevron-right> Instructions PDO gave the agent]"],
  ]);
  act(() => setChatBrief(false));
  await settled();
  expect(briefs().length).toEqual(0);
});

it("a long section is read from its end, its older pages one after the other as its top nears", async () => {
  await openChat(chatRun([reviewer()]), { transcripts: { ...LONG.transcripts, "reviewer/2": told("reviewer/2", 129) } }, {}, draw());
  expect([view(), reads()]).toEqual([
    [
      "reviewer/2 says 126",
      "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
      "Current nodelive Reviewer 2/2",
      "(no chat-back-live)",
    ],
    ["reviewer/2 from 0 for 50", "reviewer/1 from 0 for 50", "reviewer/2 from 80 for 50", "reviewer/2 from 30 for 50"],
  ]);
  await drawn.to(700);
  expect([view(), reads().slice(4)]).toEqual([
    ["reviewer/1 says 7", "reviewer/2 says 1", "On screencompleted Reviewer 1/2", "[<arrow-down>Back to Reviewer (live)]"],
    ["reviewer/2 from 0 for 30"],
  ]);
  await drawn.to(0);
  expect(view()).toEqual([
    "Run started · 08:59 · ship",
    "reviewer/1 says 5",
    "On screencompleted Reviewer 1/2",
    "[<arrow-down>Back to Reviewer (live)]",
  ]);
});

it("says what a section has when it has no row: waiting, silent, unreadable, or read again", async () => {
  const page = await openChat(chatRun([reviewer()]), { transcripts: { "reviewer/1": [] } });
  const body = (key: string) => look(lap(key).children[1]);
  expect([body("reviewer/1"), body("reviewer/2")]).toEqual([
    ["<message-square> No message"],
    [
      "<loader-circle> Waiting for the first message",
      "Nothing yet? The agent may be on a dialog only its terminal shows. [Open the terminal]",
      "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
    ],
  ]);
  await press("Open the terminal");
  expect([zone("chat-open-terminal"), onOpenCanvas.mock.calls.length]).toEqual([["[on <square-terminal> Terminal]"], 0]);
  // Waiting for a person, the hint is of no use: the line above the box says it.
  await page.nodes(reviewer({ status: "awaiting_user", awaiting: { cause: "declared", since: at("09:59") } as never }));
  expect(body("reviewer/2")).toEqual(["<loader-circle> Waiting for the first message"]);
  chat.on("GET /runs/*/nodes/*/transcript", { available: false, harness: "pi", entries: [], total: 0, messages: 0, tool_calls: 0 });
  await settle(2_000);
  // A harness whose transcript PDO does not read: it waits for no message.
  expect(body("reviewer/2").join()).not.toContain("Waiting for the first message");
  chat.on("GET /runs/*/nodes/*/transcript", new Status(500, { error: "disk on fire" }));
  await settle(2_000);
  expect(look(lap("reviewer/2").children[1], true)).toEqual(["<triangle-alert> disk on fire‹disk on fire›"]);
  expect(lap("reviewer/2").querySelector("[role=alert]")).toHaveTextContent("disk on fire");
});

it("a transcript rewritten while its end is read does not leave a skeleton for ever", async () => {
  const answers = [{ total: 60, next: 50 }, { total: 60 }];
  const slow = later({ available: true, harness: "claude", entries: [], total: 0, messages: 0, tool_calls: 0 });
  const run = chatRun([ran("reviewer", [["running", "09:31"]])]);
  const page = await openChat(null);
  chat.on("GET /runs/*/nodes/*/transcript", () => { const next = answers.shift(); return next ? { available: true, harness: "claude", entries: [], messages: 60, tool_calls: 0, ...next } : slow.answer(); });
  await page.show({ run });
  expect(look(lap("reviewer/1")).slice(1)).toEqual(["<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]"]);
  slow.release();
  await settled();
  expect(look(lap("reviewer/1")).slice(1)).toEqual([
    "<loader-circle> Waiting for the first message",
    "Nothing yet? The agent may be on a dialog only its terminal shows. [Open the terminal]",
    "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
  ]);
});
