import { fireEvent, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { LoopStateInfo } from "../shared/generated/LoopStateInfo";
import type { NodeState } from "../shared/generated/NodeState";
import type { RunState } from "../shared/generated/RunState";
import { analyst, aroundEachChat, at, chatRun, click, drawThread, look, onSelectNode, openChat, ran, reviewer, says, settled, thread, zone } from "../test/chatPage";
import { chatPathOf, nodeCounter } from "./model/chatPath";
import { conditionLabel, conditionPredicates } from "./model/conditionLabel";

/** The Path of the Mode Chat: what led to the node read, and where it can go (CORE-463, CORE-481). */
aroundEachChat();

const edge = (from: string, to: string, over: Partial<EdgeDef> = {}) => ({ source: { node: from, port: "out" }, target: { node: to, port: "in" }, ...over }) as EdgeDef;
const lapState = (over: Partial<LoopStateInfo> = {}): LoopStateInfo => ({ loop_node_id: "again", current_iter: 2, max_iter: 5, break_received: false, done: false, ...over });
/** Analyst feeds Reviewer, who sends it back, passes on to Writer, or ends. */
const LOOP = [
  edge("start", "analyst"),
  edge("analyst", "reviewer"),
  edge("reviewer", "analyst", { when: { verdict: { eq: "Fail" }, score: { lt: 3 } } }),
  edge("reviewer", "writer", { when: { verdict: { in: ["Pass", "Warn"] } } }),
  edge("reviewer", "end", { else: true }),
];
const AGAIN = [{ id: "again", kind: "bounded", members: ["analyst", "reviewer"], max_iter: 5 }] as LoopRegion[];
const def = (id: string, node_type = "agent", name = id[0].toUpperCase() + id.slice(1)) => ({ id, name, node_type, inputs: [], outputs: [] });
const looping = (nodes: NodeState[] = [analyst(), reviewer()], over: object = {}) =>
  chatRun(nodes, { node_defs: [def("start", "start"), def("analyst"), def("reviewer"), def("writer"), def("end", "end")], end_node: { id: "end", ports: [] }, loop_states: { again: lapState() }, ...over } as unknown as Partial<RunState>);
const agent = { model: "claude-opus-5-6", effort: "high" } as NodeState["agent"];
const cost = (usd: number, partial = false) => ({ usd, partial }) as unknown as NodeState["cost"];
/** The Path without its Files, which `chatLive.test.tsx` is about. */
const path = (titles = false) => zone("chat-path", titles).slice(0, zone("chat-path").indexOf("Files")).map(withoutEnd);
/** End has no status of its own, yet its card says « Pending », even once the Run is over: left out until it is settled. */
const withoutEnd = (line: string) => line.replace(/(<square> End\S*) <circle: Pending>/, "$1");
const pills = () => screen.getAllByTestId("chat-exit-condition");
const open = async (i: number) => {
  fireEvent.click(pills()[i]);
  await settled();
  return zone("chat-exit-detail");
};

it("around the node at work: the one before, its model, effort, time and cost, and each way out under its condition", async () => {
  // An agent beside its person on this lap, not on the one before: the icon is this lap's.
  const now = ran("reviewer", [["completed", "09:11", "09:19"], ["running", "09:31", undefined, { interactive: true }]], { agent, cost: cost(1.5) });
  const page = await openChat(looping([analyst(), now]), {}, { edges: LOOP, loops: AGAIN });
  expect(path(true)).toEqual([
    "Path",
    "[<panel-right-close> Collapse the Path]",
    "Previous",
    "[<bot: Agent> Analyst‹Analyst› <circle-check: Completed>]‹Open Analyst›",
    "Current nodelive",
    "<user-round: Interactive agent> Reviewer‹Reviewer› 2/5‹Lap 2 of 5 of the loop› <loader-circle: Running>",
    "<cpu> claude-opus-5-6‹Model: claude-opus-5-6› <gauge> high‹Effort: high› <timer> 29m 0s‹Duration: 29m 0s› <coins> ~$1.50‹Cost: ~$1.50›",
    "[<check>Approve] [<chevron-down> Approve options]",
    "Next · when it completes",
    "[Verdict = Fail and Score < 3]‹Verdict = Fail and Score < 3›",
    "[<repeat> Analyst 2/5]‹Back to Analyst, lap 2/5›",
    "[Verdict in [Pass, Warn]]‹Verdict in [Pass, Warn]›",
    "[<bot: Agent> Writer‹Writer› <circle: Pending>]‹Open Writer›",
    "[else]‹else›",
    "[<square> End‹End›]‹Open End›",
  ]);
  // As the canvas draws its cards: the icon of its type, its figures side by side.
  expect([screen.getByTestId("chat-path-meta").className, document.querySelectorAll("[data-testid=chat-flow] .cv-n__type").length]).toEqual(["cv-n__grid", 4]);
  expect(screen.getAllByTestId("chat-exit").map((x) => [x.hasAttribute("data-else"), x.hasAttribute("data-taken"), x.hasAttribute("data-open")])).toEqual([
    [false, false, false],
    [false, false, false],
    [true, false, false],
  ]);
  expect([...screen.getByTestId("chat-path").querySelectorAll("[data-testid=node-card]")].map((c) => c.getAttribute("data-st"))).toEqual([
    "done",
    "running",
    null,
    null,
  ]);
  expect(screen.getByTestId("chat-path-exits").querySelector("[data-count]")!.getAttribute("data-count")).toEqual("3");
  // A cost that is not whole, or nothing, is not said.
  const costs = [];
  for (const held of [cost(1.5, true), cost(0), undefined]) {
    await page.nodes(reviewer({ agent, cost: held }));
    costs.push(zone("chat-path-meta")[0]);
  }
  expect(costs).toEqual([
    "<cpu> claude-opus-5-6 <gauge> high <timer> 29m 0s <coins> ·",
    "<cpu> claude-opus-5-6 <gauge> high <timer> 29m 0s <coins> ·",
    "<cpu> claude-opus-5-6 <gauge> high <timer> 29m 0s <coins> ·",
  ]);
});

it("a condition opens on what it compares, one at a time, then on whether its way was taken", async () => {
  const page = await openChat(looping(), {}, { edges: LOOP, loops: AGAIN });
  expect([await open(0), pills().map((p) => p.getAttribute("aria-expanded"))]).toEqual([
    ["verdict eq Fail", "score lt 3"],
    ["true", "false", "false"],
  ]);
  expect([await open(1), pills().map((p) => p.getAttribute("aria-expanded"))]).toEqual([["verdict in Pass, Warn"], ["false", "true", "false"]]);
  // Drawn as the pill a wire carries on the canvas, the fallback apart.
  expect(pills().map((p) => [p.classList.contains("cv-pill"), p.dataset.else !== undefined])).toEqual([[true, false], [true, false], [true, true]]);
  expect(await open(2)).toEqual(["Fallback: taken when no other exit of this output matched."]);
  expect(await open(2)).toEqual(["(no chat-exit-detail)"]);
  await page.close();
  // Reviewer is over and Writer at work: the reader goes back up to Reviewer.
  let drawn!: ReturnType<typeof drawThread>;
  const passed = [analyst(), reviewer({ status: "completed", completed_at: at("09:31:30").replace("000Z", "673Z") })];
  const over = [...passed, ran("writer", [["running", "09:51"]])];
  const later = await openChat(looping(over), { transcripts: { "reviewer/2": thread(...Array.from({ length: 12 }, (_, i) => says(`Line ${i}`))) } }, { edges: LOOP, loops: AGAIN }, () => (drawn = drawThread()));
  await drawn.to(1_500);
  await drawn.to(900);
  expect(path().slice(2)).toEqual([
    "Previous",
    "[<bot: Agent> Analyst <circle-check: Completed>]",
    "On screencompleted",
    "<user-round: Interactive agent> Reviewer 2/5 <circle-check: Completed>",
    "<cpu> · <gauge> · <timer> 31s <coins> ·",
    "Next · when it completes",
    "[Verdict = Fail and Score < 3]",
    "[<repeat> Analyst 2/5]",
    "[Verdict in [Pass, Warn]]",
    "[<bot: Agent> Writer <loader-circle: Running>] taken",
    "[else]",
    "[<square> End]",
  ]);
  // The way back: its target ran before this lap, which did not send it back.
  expect([await open(0), await open(1), await open(2)]).toEqual([
    ["verdict eq Fail", "score lt 3", "Iteration 2 · not taken"],
    ["verdict in Pass, Warn", "Iteration 2 · taken"],
    ["Fallback: taken when no other exit of this output matched.", "Iteration 2 · not taken"],
  ]);
  // The Run gave the branch of Writer up.
  await later.nodes({ ...ran("writer", []), status: "skipped", pruned: true });
  expect([path().find((line) => line.includes("Writer")), await open(1)]).toEqual(["[<bot: Agent> Writer <circle-arrow-right: Skipped>]", ["verdict in Pass, Warn", "Iteration 2 · not taken"]]);
});

it("a click on a card reads that node; the node read is not a way to itself", async () => {
  const page = await openChat(looping([analyst(), reviewer(), ran("extra", [["completed", "09:05", "09:06"]]), ran("later", [])], { node_defs: [def("analyst"), def("reviewer"), def("writer"), def("extra", "agent", ""), def("later"), def("end", "end")] }), {}, { edges: LOOP, loops: AGAIN });
  expect([zone("chat-path-others"), zone("chat-path-current")]).toEqual([
    ["Other nodes", "[<bot: Agent> extra <circle-check: Completed>]"],
    [
      "Current nodelive",
      "<user-round: Interactive agent> Reviewer 2/5 <loader-circle: Running>",
      "<cpu> · <gauge> · <timer> 29m 0s <coins> ·",
      "[<check>Approve] [<chevron-down> Approve options]",
    ],
  ]);
  const picks = screen.getAllByTestId("chat-path-pick");
  for (const pick of picks) {
    fireEvent.click(pick);
    await settled();
  }
  await click("chat-exit-loop");
  expect(onSelectNode.mock.calls.flat()).toEqual(["analyst", "writer", "end", "extra", "analyst"]);
  // On the first lap, the way in is Start.
  await page.close();
  await openChat(looping([ran("analyst", [["running", "09:00"]])], { loop_states: {}, node_defs: [def("start", "start"), def("analyst"), def("reviewer")] as never }), {}, { edges: LOOP });
  const [start] = screen.getAllByTestId("chat-path-pick");
  fireEvent.click(start);
  expect([look(start), onSelectNode.mock.calls.flat().at(-1)]).toEqual([["[<play> Start <circle-check: Completed>]"], "start"]);
});

it("while the tab's pipeline is not read yet, the Path follows the edges of the Run itself", async () => {
  const info = (from: string, to: string, when_clause: unknown = null) => ({ source_node: from, source_port: "out", target_node: to, target_port: "in", when_clause });
  const page = await openChat(looping(undefined, { edges: [info("analyst", "reviewer"), info("reviewer", "writer", { verdict: { eq: "Pass" } }), info("reviewer", "end")] as never }));
  expect(path()).toEqual([
    "Path",
    "[<panel-right-close> Collapse the Path]",
    "Previous",
    "[<bot: Agent> Analyst <circle-check: Completed>]",
    "Current nodelive",
    "<user-round: Interactive agent> Reviewer 2/2 <loader-circle: Running>",
    "<cpu> · <gauge> · <timer> 29m 0s <coins> ·",
    "[<check>Approve] [<chevron-down> Approve options]",
    "Next · when it completes",
    "[Verdict = Pass]",
    "[<bot: Agent> Writer <circle: Pending>]",
    "[always]",
    "[<square> End]",
  ]);
  await page.show({ edges: LOOP, loops: AGAIN });
  expect(path().slice(6)).toEqual([
    "<cpu> · <gauge> · <timer> 29m 0s <coins> ·",
    "[<check>Approve] [<chevron-down> Approve options]",
    "Next · when it completes",
    "[Verdict = Fail and Score < 3]",
    "[<repeat> Analyst 2/5]",
    "[Verdict in [Pass, Warn]]",
    "[<bot: Agent> Writer <circle: Pending>]",
    "[else]",
    "[<square> End]",
  ]);
  await page.close();
  // A node the Run says nothing of keeps its card, as an agent.
  await openChat(looping(undefined, { edges: [info("analyst", "reviewer"), info("reviewer", "writer")], node_defs: [def("reviewer")], end_node: undefined }));
  expect([path()[3], path().at(-1)]).toEqual(["[<bot: Agent> analyst <circle-check: Completed>]", "[<bot: Agent> writer]"]);
});

it("a single way out is a way out", async () => {
  await openChat(looping([analyst(), reviewer()]), {}, { edges: [edge("analyst", "reviewer"), edge("reviewer", "writer")], loops: [] });
  expect(path().slice(path().findIndex((line) => line.startsWith("Next")))).toEqual(["Next · when it completes", "[always]", "[<bot: Agent> Writer <circle: Pending>]"]);
});

it("what led to a node is what ran: Start once the Run is going, not the source of a way back on the first lap", async () => {
  const state = (nodes: NodeState[], over: Partial<RunState> = {}) => looping(nodes, { loop_states: {}, ...over });
  const went = (run: RunState, id: string, edges = LOOP) => chatPathOf(run, id, edges).previous.map((p) => `${p.name} ${p.status}`);
  const first = ran("analyst", [["running", "09:00"]]);
  const seen: Record<string, string[]> = {
    "first lap": went(state([first, ran("reviewer", [])]), "analyst"),
    "second lap": went(state([first, ran("reviewer", [["completed", "09:01", "09:02"]])]), "analyst"),
    "not started, its sources not either": went(state([ran("analyst", []), ran("reviewer", [])]), "reviewer"),
    "not started, no state": went(state([first]), "reviewer"),
    "a join that still waits for one": went(state([ran("analyst", [["completed", "09:00", "09:01"]]), ran("reviewer", []), ran("writer", [])]), "writer", [edge("analyst", "writer"), edge("reviewer", "writer"), edge("analyst", "writer")]),
    "a way back to itself": went(state([first]), "analyst", [edge("analyst", "analyst")]),
    "Start named by the pipeline": went(state([first], { node_defs: [def("start", "start", "Begin"), def("analyst")] as never }), "analyst"),
    "Start under another id": went(state([first], { node_defs: [def("begin", "start"), def("analyst")] as never }), "analyst", [edge("begin", "analyst")]),
    "Start, not among the Run's nodes": went(state([first], { node_defs: [def("analyst")] as never }), "analyst", [edge("start", "analyst")]),
    "Start before the Run": went(state([ran("start", [["completed", "09:00"]]), ran("analyst", [])]), "analyst"),
    "a node the pipeline no longer has": went(state([first, ran("gone", [["failed", "08:59", "09:00"]])]), "analyst", [edge("gone", "analyst"), edge("ghost", "analyst")]),
  };
  expect(seen).toEqual({
    "first lap": ["Start completed"],
    "second lap": ["Start completed", "Reviewer completed"],
    "not started, its sources not either": ["Analyst pending"],
    "not started, no state": ["Analyst running"],
    "a join that still waits for one": ["Analyst completed", "Reviewer pending"],
    "a way back to itself": [],
    "Start named by the pipeline": ["Begin completed", "reviewer null"],
    "Start under another id": ["Begin completed"],
    "Start, not among the Run's nodes": ["Start completed"],
    "Start before the Run": ["Start null", "Reviewer pending"],
    "a node the pipeline no longer has": ["gone failed", "ghost null"],
  });
});

it("a way is taken once its target got what it carries: a node that started, End by the port it received", () => {
  const over = (...more: NodeState[]) => [analyst(), reviewer({ status: "completed" }), ...more];
  const taken = (run: RunState, edges = LOOP) => chatPathOf(run, "reviewer", edges).exits.map((x) => `${x.key} ${x.label}${x.isElse ? " (else)" : ""}: ${x.taken}`);
  const ending = (ports: object[], status = "running") => looping(over(), { status, end_node: { id: "end", ports } } as Partial<RunState>);
  expect(taken(looping(over(ran("writer", [])))).slice(1)).toEqual([
    "reviewer.out->writer.in Verdict in [Pass, Warn]: false",
    "reviewer.out->end.in else (else): false",
  ]);
  const reached = {
    "at work": taken(looping([analyst(), reviewer(), ran("writer", [["running", "09:40"]])]))[1],
    "Writer started": taken(looping(over(ran("writer", [["running", "09:40"]]))))[1],
    "End received the port": taken(ending([{ port_name: "in", status: "received" }]))[2],
    "End was fired": taken(ending([{ port_name: "in", status: "pending", fired_at: at("09:50") }]))[2],
    "End waits for it": taken(ending([{ port_name: "in", status: "pending" }], "completed"))[2],
    "End lists another port": taken(ending([{ port_name: "other", status: "received" }]))[2],
    "End lists another port, the Run over": taken(ending([{ port_name: "other", status: "received" }], "completed"))[2],
  };
  expect(reached).toEqual({
    "at work": "reviewer.out->writer.in Verdict in [Pass, Warn]: false",
    "Writer started": "reviewer.out->writer.in Verdict in [Pass, Warn]: true",
    "End received the port": "reviewer.out->end.in else (else): true",
    "End was fired": "reviewer.out->end.in else (else): true",
    "End waits for it": "reviewer.out->end.in else (else): false",
    "End lists another port": "reviewer.out->end.in else (else): false",
    "End lists another port, the Run over": "reviewer.out->end.in else (else): true",
  });
});

it("a lap is counted on the loop that holds the node, never on another one's; out of a loop, its iterations (CORE-484, CORE-512)", () => {
  const twoLoops = { side: lapState({ loop_node_id: "side", current_iter: 3, max_iter: 4 }), again: lapState() };
  const SIDE = { id: "side", kind: "bounded", members: ["writer"], max_iter: 4 } as LoopRegion;
  const back = [edge("reviewer", "analyst"), edge("reviewer", "reviewer"), edge("reviewer", "writer")];
  const laps = (run: RunState, loops?: LoopRegion[], iter?: number, id = "reviewer", edges = back) => {
    const around = chatPathOf(run, id, edges, loops);
    return [around.exits.map((x) => x.loop), nodeCounter(run, id, around, { loops, iter })];
  };
  const base = looping([analyst(), reviewer(), ran("writer", [["running", "09:45"]])]);
  const none = { ...base, loop_states: {} };
  const counted = {
    "its loop is open": laps(base, AGAIN),
    "one loop open, the regions not known": laps(base),
    "two open, the regions not known": laps({ ...base, loop_states: twoLoops }),
    "two open, its own": laps({ ...base, loop_states: twoLoops }, [SIDE, ...AGAIN]),
    "tracked by its Loop node": laps({ ...base, loop_states: { other: lapState() } }, AGAIN),
    "not tracked yet": laps(none, AGAIN),
    "not tracked yet, no bound": laps(none, [{ ...AGAIN[0], max_iter: null } as LoopRegion]),
    "a region that counts items": laps(none, [{ ...AGAIN[0], kind: "collection" } as LoopRegion]),
    "closed": laps({ ...base, loop_states: { again: lapState({ done: true, current_iter: 4 }) } }, AGAIN),
    "an earlier lap read": laps(base, AGAIN, 1),
    "the current lap read": laps(base, AGAIN, 2),
    "held by the region, no way back": laps(base, AGAIN, undefined, "analyst", [edge("analyst", "reviewer")]),
    "in no loop, run twice": laps(none),
    "in no loop, an earlier one read": laps(none, [], 1),
    "in no loop, run once": laps(none, [], undefined, "writer"),
    "not started": laps(none, [], undefined, "ghost"),
    "a run read before its laps were kept": laps({ ...none, nodes: { reviewer: { ...reviewer(), iterations: undefined } } } as unknown as RunState),
    "a node that started with it is no way back": laps({ ...base, nodes: { ...base.nodes, writer: ran("writer", [["running", "09:31"]]) } }),
    "laps it skipped are counted": laps({ ...none, nodes: { reviewer: { ...reviewer(), iter: 3, iterations: [{ iter: 1 }, { iter: 3 }] } } } as unknown as RunState),
  };
  expect(counted).toEqual({
    "its loop is open": [["2/5", "2/5", null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "one loop open, the regions not known": [["2/5", "2/5", null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "two open, the regions not known": [[null, null, null], { label: "2/2", title: "Iteration 2 of 2" }],
    "two open, its own": [["2/5", "2/5", null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "tracked by its Loop node": [["2/5", "2/5", null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "not tracked yet": [["2/5", "2/5", null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "not tracked yet, no bound": [["2/∞", "2/∞", null], { label: "2/∞", title: "Lap 2 of ∞ of the loop" }],
    "a region that counts items": [[null, null, null], { label: "2/2", title: "Iteration 2 of 2" }],
    "closed": [[null, null, null], { label: "4/5", title: "Lap 4 of 5 of the loop" }],
    "an earlier lap read": [["2/5", "2/5", null], { label: "1/5", title: "Lap 1 of 5 of the loop" }],
    "the current lap read": [["2/5", "2/5", null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "held by the region, no way back": [[null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "in no loop, run twice": [[null, null, null], { label: "2/2", title: "Iteration 2 of 2" }],
    "in no loop, an earlier one read": [[null, null, null], { label: "1/2", title: "Iteration 1 of 2" }],
    "in no loop, run once": [[], null],
    "not started": [[], null],
    "a run read before its laps were kept": [[null, null, null], null],
    "a node that started with it is no way back": [["2/5", "2/5", null], { label: "2/5", title: "Lap 2 of 5 of the loop" }],
    "laps it skipped are counted": [[null, null, null], { label: "3/3", title: "Iteration 3 of 3" }],
  });
});

it("on a Run, a condition and a loop's bound read the value of the variable they name, launched with or by default (CORE-624)", async () => {
  const back = [edge("reviewer", "writer", { when: { iter: { gte: "$max_iter" } } }), edge("reviewer", "reviewer", { else: true })];
  const loops = [{ ...AGAIN[0], max_iter: "$max_iter" }] as LoopRegion[];
  const variables = { max_iter: { type: "int", default: 5 } };
  const run = looping(undefined, { loop_states: {} });
  const read = (on: RunState, known?: typeof variables) => {
    const around = chatPathOf(on, "reviewer", back, loops, known);
    // Analyst has no way back: its loop alone tells its lap.
    const ahead = chatPathOf(on, "analyst", LOOP, loops, known);
    return [...around.exits.map((x) => [x.label, x.loop]), nodeCounter(on, "reviewer", around, { loops, variables: known })?.label, nodeCounter(on, "analyst", ahead, { loops, variables: known })?.label];
  };
  expect([read(run, variables), read({ ...run, variables: { max_iter: 3 } }, variables), read(run)]).toEqual([
    [["Iter ≥ 5", null], ["else", "2/5"], "2/5", "2/5"],
    [["Iter ≥ 3", null], ["else", "2/3"], "2/3", "2/3"],
    // The tab is not read yet: only the values the Run was launched with are known.
    [["Iter ≥ $max_iter", null], ["else", "2/$max_iter"], "2/$max_iter", "2/$max_iter"],
  ]);
  const over = looping([analyst(), reviewer({ status: "completed", completed_at: at("09:50") }), ran("writer", [])], { loop_states: {} });
  await openChat(over, {}, { edges: back, loops, variables });
  expect([...path().filter((line) => /Reviewer|Iter/.test(line)), ...(await open(0))]).toEqual([
    "<user-round: Interactive agent> Reviewer 2/5 <circle-check: Completed>",
    "[Iter ≥ 5]",
    "[<repeat> Reviewer 2/5]",
    "iter gte 5",
    "Iteration 2 · not taken",
  ]);
});

it("a condition reads as a short line, and one row per comparison in the words of the pipeline (CORE-537)", () => {
  const conditions: Record<string, unknown> = {
    equal: { verdict: { eq: "Pass" } }, "not equal": { verdict: { neq: "Fail" } }, under: { iter: { lt: 3 } }, "at most": { iter: { lte: 3 } }, over: { score: { gt: 0.5 } }, "at least": { score: { gte: 0.5 } },
    "one of": { verdict: { in: ["Pass", "Warn"] } }, "none of": { verdict: { not_in: ["Fail", "Skip"] } }, "an operator PDO does not know": { verdict: { like: "P" } },
    "a name of several words": { has_design_work: { eq: true } }, "a port's field": { "design.has_design_work": { eq: true } }, "a variable": { $retry_max: { eq: 1 } },
    "two fields": { verdict: { eq: "Pass" }, iter: { lt: 3 } }, "a range": { score: { gte: 1, lt: 5 } },
    either: { any: [{ verdict: { eq: "Pass" } }, { score: { gt: 1 } }] }, "either, and": { any: [{ a: { eq: 1 } }, { b: { eq: 2 }, d: { eq: 4 } }], c: { eq: 3 } }, "one either, and": { any: [{ a: { eq: 1 } }], c: { eq: 3 } }, "either of nothing": { any: [] }, "either of what is no clause": { any: ["x", { a: { eq: 1 } }] },
    "a field called any": { any: { eq: 1 } }, "a bare value": { verdict: "Pass" }, "a list": [1], nothing: null, "an empty clause": {}, "written as text": "x > 1", "blank text": " ",
  };
  const read = Object.fromEntries(Object.entries(conditions).map(([name, when]) => [name, [conditionLabel(when, false), ...conditionPredicates(when).map((p) => `${p.field} | ${p.op} | ${p.value}`)]]));
  expect(read).toEqual({
    "equal": ["Verdict = Pass", "verdict | eq | Pass"],
    "not equal": ["Verdict ≠ Fail", "verdict | neq | Fail"],
    "under": ["Iter < 3", "iter | lt | 3"],
    "at most": ["Iter ≤ 3", "iter | lte | 3"],
    "over": ["Score > 0.5", "score | gt | 0.5"],
    "at least": ["Score ≥ 0.5", "score | gte | 0.5"],
    "one of": ["Verdict in [Pass, Warn]", "verdict | in | Pass, Warn"],
    "none of": ["Verdict not in [Fail, Skip]", "verdict | not_in | Fail, Skip"],
    "an operator PDO does not know": ["Verdict like P", "verdict | like | P"],
    "a name of several words": ["Has design work = true", "has_design_work | eq | true"],
    "a port's field": ["design.has_design_work = true", "design.has_design_work | eq | true"],
    "a variable": ["$retry_max = 1", "$retry_max | eq | 1"],
    "two fields": ["Verdict = Pass and Iter < 3", "verdict | eq | Pass", "iter | lt | 3"],
    "a range": ["Score ≥ 1 and Score < 5", "score | gte | 1", "score | lt | 5"],
    "either": ["Verdict = Pass or Score > 1", "any |  | Verdict = Pass or Score > 1"],
    "either, and": ["(A = 1 or B = 2 and D = 4) and C = 3", "any |  | A = 1 or B = 2 and D = 4", "c | eq | 3"],
    "one either, and": ["A = 1 and C = 3", "any |  | A = 1", "c | eq | 3"],
    "either of nothing": ["never", "any |  | never"],
    "either of what is no clause": ["\"x\" or A = 1", "any |  | \"x\" or A = 1"],
    "a field called any": ["Any = 1", "any | eq | 1"],
    "a bare value": ["Verdict", "verdict |  | \"Pass\""],
    "a list": ["always"],
    "nothing": ["always"],
    "an empty clause": ["always"],
    "written as text": ["x > 1"],
    "blank text": ["always"],
  });
  expect([conditionLabel(null, true), conditionLabel({ verdict: { eq: "Pass" } }, true)]).toEqual(["else", "else"]);
  // On a Run, the value of the variable an operand names (CORE-624).
  const five = (value: unknown) => (value === "$max_iter" ? 5 : value);
  const [capped, either] = [{ iter: { gte: "$max_iter" } }, { any: [{ iter: { gte: "$max_iter" } }] }];
  expect([capped, either].map((when) => [conditionLabel(when, false, five), ...conditionPredicates(when, five).map((p) => p.value)])).toEqual([["Iter ≥ 5", "5"], ["Iter ≥ 5", "Iter ≥ 5"]]);
  expect([conditionLabel(capped, false), conditionPredicates(capped)]).toEqual(["Iter ≥ $max_iter", [{ field: "iter", op: "gte", value: "$max_iter" }]]);
});
