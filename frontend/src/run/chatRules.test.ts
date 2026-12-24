import { expect, it } from "vitest";
import { ApiError } from "../shared/http/client";
import { at, chatRun, live, ran } from "../test/chatPage";
import { calls, says, thread } from "../test/nodePanel";
import type { LiveArtifactIO } from "../shared/generated/LiveArtifactIO";
import type { NodeState } from "../shared/generated/NodeState";
import type { PortIO } from "../shared/generated/PortIO";
import type { RunState } from "../shared/generated/RunState";
import { classifyLive, liveTypeLabel } from "./components/chat/injected/liveClass";
import { askAboutText, withPrefill } from "./model/askAbout";
import { type ChartSpec, isDrawable } from "./model/chartData";
import { chatNodeOf, liveSessionNodes, replyRecipient } from "./model/chatNode";
import { chatApproveShown, liveFileLabel, quietSince, workingSince, writtenAt } from "./model/chatWork";
import { threadItems } from "./model/conversation";
import * as draft from "./model/draftTerminal";
import { formErrors, type FormField, formReplyText, formReplyValues, type FormValues } from "./model/formReply";
import { hasInjectedBlock, splitInjectedBlocks, threadParts } from "./model/injectedBlocks";
import { inputNeeded, inputNeededText, inTerminalOnly } from "./model/inputNeeded";
import { placeLiveArtifacts, writeOrdinal, writesFile } from "./model/liveAnchor";
import { sectionAtLine, threadSections } from "./model/threadSections";
import { mergeLive, mergePorts } from "./model/useChatFiles";

/** The rules of the Mode Chat that a scenario only reaches by their corners. */
const hour = (when: string | null) => (when ? new Date(when).toTimeString().slice(0, 5) : "-");
const each = <T, R>(cases: Record<string, T>, rule: (input: T) => R) => Object.fromEntries(Object.entries(cases).map(([name, input]) => [name, rule(input)]));

it("a write names an artifact by the end of its path, whatever the harness puts in front", () => {
  const PATH = "planner/iter-1/live/results.md";
  const names = (summary: string) => writesFile(summary, PATH);
  expect(each({ absolute: `/home/me/repo/.pdo/artifacts/${PATH}`, "from the worktree": `.pdo/artifacts/${PATH}`, itself: PATH, "on Windows": `C:\\repo\\${PATH.replace(/\//g, "\\")} `, "a folder's slash": `${PATH}/`, "another file": "planner/iter-1/live/other.md", "another node's": `/a/x${PATH}`, "another lap's": "/a/planner/iter-2/live/results.md", nothing: "  " }, names)).toEqual({
    "absolute": true,
    "from the worktree": true,
    "itself": true,
    "on Windows": true,
    "a folder's slash": true,
    "another file": false,
    "another node's": false,
    "another lap's": false,
    "nothing": false,
  });
  expect([writesFile("/a/b.md", "/b.md"), writesFile("/a/b.md", "")]).toEqual([true, false]);
  expect([1, 2, 3, 4, 10, 11, 12, 13, 20, 21, 22, 23, 24, 101, 111, 112, 122].map(writeOrdinal)).toEqual([
    null,
    "2nd write",
    "3rd write",
    "4th write",
    "10th write",
    "11th write",
    "12th write",
    "13th write",
    "20th write",
    "21st write",
    "22nd write",
    "23rd write",
    "24th write",
    "101st write",
    "111th write",
    "112th write",
    "122nd write",
  ]);
});

it("an artifact sits under the row that first wrote one of its files, the others at the foot (CORE-483, CORE-490)", () => {
  const file = (path: string, over = {}) => ({ path: `a/iter-1/live/${path}`, exists: true, size: 1, frontmatter: null, ...over });
  const artifacts = [
    { name: "screens", files: [file("screens/a.md"), file("screens/b.md")] },
    { name: "costs", files: [file("costs.md")] },
    { name: "results", files: [file("results.md")] },
    { name: "found", files: [file("found.md", { inherited: true })] },
    { name: "promised", files: [file("promised.md", { exists: false })] },
    { name: "piped", files: [file("piped.md")] },
  ];
  const wrote = (tool: string, path: string, over = {}) => calls(tool, `/repo/a/iter-1/live/${path}`, over);
  const rows = threadItems(thread(
    says("Go", "prompt"),
    calls("Bash", "printf x > /repo/a/iter-1/live/piped.md"), wrote("Write", "costs.md", { status: "error" }), wrote("Write", "found.md"), wrote("Write", "promised.md"),
    says("First."),
    wrote("write", "results.md"), wrote("Read", "screens/a.md"), wrote("Write", "costs.md"), wrote("MultiEdit", "screens/b.md"),
    says("Second."),
    wrote("Edit", "results.md"), wrote("Write", "screens/a.md"), wrote("NotebookEdit", "costs.md"),
  ), true);
  const { anchored, tail } = placeLiveArtifacts(rows, artifacts);
  expect([...anchored].map(([key, held]) => `${key} of ${rows.map((r) => r.key).join(" ")}: ${held.map((h) => `${h.artifact.name} ${h.writes}`).join(", ")}`)).toEqual([
    "a6 of m0 a1 m5 a6 m10 a11: screens 2, costs 1, results 2",
  ]);
  expect(tail.map((a) => a.name)).toEqual(["found", "promised", "piped"]);
});

it("the Files of every lap: a port once with all its files, an artifact by lap, one never written once (CORE-463, CORE-490)", () => {
  const port = (name: string, files: string[], missing = false): PortIO => ({ port: name, port_type: "markdown", repeated: false, missing, files: files.map((path) => ({ path, exists: true, size: 1, frontmatter: null })) });
  const ports = [[port("in", ["a"]), port("out", [], true), port("never", [], true)], [port("out", ["b", "c"]), port("in", ["a", "d"])], [port("never", [], true), port("in", ["d"])]];
  expect(mergePorts(ports).map((p) => `${p.port}: ${p.files.map((f) => f.path).join(" ")}${p.missing ? " missing" : ""}`)).toEqual([
    "in: a d",
    "out: b c",
    "never:  missing",
  ]);
  // What was read is left as it was.
  expect(ports[0][0].files.length).toEqual(1);
  const promised = (where: string, name: string): LiveArtifactIO => live(where, name, "09:50", { declared: true, files: [] });
  const named = (lists: LiveArtifactIO[][]) => mergeLive(lists).map((a) => a.path);
  expect(named([[live("a/1", "notes"), promised("a/1", "plan"), promised("a/1", "map")], [live("a/2", "notes"), live("a/2", "plan"), promised("a/2", "map")], [live("a/2", "notes"), promised("a/3", "plan")]])).toEqual([
    "a/iter-1/live/notes.md",
    "a/iter-1/live/map.md",
    "a/iter-2/live/notes.md",
    "a/iter-2/live/plan.md",
  ]);
});

const FIELDS: FormField[] = [
  { kind: "choice", name: "env", label: "Environment", options: ["staging", "prod"], multiple: false, required: true },
  { kind: "check", name: "dry", label: "Dry run", required: false },
  { kind: "choice", name: "regions", label: "Regions", options: ["eu", "us", "ap"], multiple: true, required: false },
  { kind: "text", name: "ticket", label: "Ticket", required: false },
];
it("a form's answer is one line a person can read, and only its own answer reads back into its fields (CORE-468, CORE-482)", () => {
  const cases: Record<string, [FormValues, string?]> = {
    full: [{ ticket: "T-1 · T-2: both", regions: ["us", "eu"], env: "prod", dry: true }, "after 18:00\nplease"],
    "the least": [{ env: "staging" }],
    "nothing given": [{ ticket: "  ", regions: [], env: "" }, " "],
    "a choice not offered": [{ env: "elsewhere", regions: ["mars"], ticket: "a\n\nb  c" }],
    "values of another kind": [{ env: ["prod"], ticket: true, dry: "yes" }],
  };
  expect(each(cases, ([values, comment]) => formReplyText(FIELDS, values, comment))).toEqual({
    "full": "Form reply: env: prod · dry: yes · regions: eu, us · ticket: T-1 · T-2: both · comment: after 18:00 please",
    "the least": "Form reply: env: staging · dry: no",
    "nothing given": "Form reply: dry: no",
    "a choice not offered": "Form reply: dry: no · ticket: a b c",
    "values of another kind": "Form reply: env: prod · dry: no",
  });
  expect(each(cases, ([values, comment]) => formReplyValues(FIELDS, formReplyText(FIELDS, values, comment)))).toEqual({
    "full": { values: { env: "prod", dry: true, regions: ["eu", "us"], ticket: "T-1 · T-2: both" }, comment: "after 18:00 please" },
    "the least": { values: { env: "staging", dry: false }, comment: "" },
    "nothing given": { values: { dry: false }, comment: "" },
    "a choice not offered": { values: { dry: false, ticket: "a b c" }, comment: "" },
    "values of another kind": { values: { env: "prod", dry: false }, comment: "" },
  });
  expect(formReplyText([FIELDS[3]], {})).toEqual("Form reply:");
  const read = (text: string) => formReplyValues(FIELDS, text);
  const answers = {
    "another message": "env: prod · dry: no", "an unknown field first": "Form reply: size: 3 · env: prod · dry: no", "an unknown field after": "Form reply: env: prod · dry: no · size: 3",
    "a choice not offered": "Form reply: env: mars · dry: no", "a field twice": "Form reply: env: prod · dry: no · ticket: a · env: b", "spaces around": "  Form reply: env: prod · dry: no \n", "a check of neither word": "Form reply: dry: maybe",
  };
  expect(each(answers, read)).toEqual({
    "another message": null,
    "an unknown field first": null,
    "an unknown field after": null,
    "a choice not offered": null,
    "a field twice": { values: { env: "prod", dry: false, ticket: "a · env: b" }, comment: "" },
    "spaces around": { values: { env: "prod", dry: false }, comment: "" },
    "a check of neither word": null,
  });
  expect(formReplyValues([{ kind: "text", name: "comment", label: "Comment", required: false }], "Form reply: comment: a · comment: b")).toEqual(null);
});

it("what is required holds the form: a text or a choice that says something, a check that is ticked", () => {
  const all = FIELDS.map((f) => ({ ...f, required: true }));
  expect([formErrors(FIELDS, {}), formErrors(all, {}), formErrors(all, { env: "mars", dry: false, regions: [], ticket: " " }), formErrors(all, { env: "prod", dry: true, regions: ["ap"], ticket: "T" })]).toEqual([
    { env: "Required" },
    { env: "Required", dry: "Required", regions: "Required", ticket: "Required" },
    { env: "Required", dry: "Required", regions: "Required", ticket: "Required" },
    {},
  ]);
});

/** A node with its state, when it started, and whether a person talks to it. */
const node = (id: string, status: NodeState["status"], start: string | null, interactive = true, laps = 1) =>
  ran(id, Array.from({ length: laps }, (_, i) => [i === laps - 1 ? status : "completed", start, undefined, { interactive: i === laps - 1 ? interactive : true }] as [NodeState["status"], string | null, undefined, object]));
const DEFS = { node_defs: ["analyst", "reviewer", "writer", "script"].map((id) => ({ id, name: id === "writer" ? "" : id.toUpperCase(), node_type: id === "script" ? "script" : "agent", inputs: [], outputs: [] })) } as unknown as Partial<RunState>;
const run = (nodes: NodeState[], over: Partial<RunState> = {}) => chatRun(nodes, { ...DEFS, ...over });

it("the current node is the one chosen, else the last interactive one at work, then waiting, else the one that needs a look, else the last started", () => {
  const cases: Record<string, [RunState, string | null]> = {
    "chosen, over": [run([node("analyst", "completed", "09:00"), node("reviewer", "running", "09:10")]), "analyst"],
    "chosen, not started": [run([node("analyst", "running", "09:00")]), "writer"],
    "chosen, not in the Run": [run([node("analyst", "completed", "09:00"), node("reviewer", "running", "09:10", false)]), "ghost"],
    "two at work, the last started": [run([node("analyst", "running", "09:00"), node("reviewer", "running", "09:10"), node("writer", "running", "09:05")]), null],
    "started together, the first of the pipeline": [run([node("analyst", "running", "09:00"), node("reviewer", "running", "09:00")]), null],
    "at work goes before waiting": [run([node("analyst", "running", "09:00"), node("reviewer", "awaiting_user", "09:10")]), null],
    "a wait of an interactive node goes before one at work alone": [run([node("analyst", "running", "09:20", false), node("reviewer", "awaiting_user", "09:10")]), null],
    "interactive on an earlier lap only": [run([node("analyst", "running", "09:20", false, 2), node("reviewer", "running", "09:10", true)]), null],
    "none interactive: the one that needs a look": [run([node("analyst", "running", "09:00", false), node("reviewer", "failed", "09:10", false)]), null],
    "all over: the last of the pipeline that started": [run([node("analyst", "completed", "09:30"), node("reviewer", "completed", "09:10"), node("writer", "pending", null)]), null],
    "nothing started: the first": [run([node("analyst", "pending", null), node("reviewer", "pending", null)]), null],
    "laps not kept yet: the one that needs a look": [run([{ ...node("analyst", "running", "09:00"), iterations: undefined } as never, node("reviewer", "failed", "09:10", false)]), null],
    "no node": [chatRun([], { node_defs: [] }), null],
  };
  expect(each(cases, ([state, chosen]) => chatNodeOf(state, chosen))).toEqual({
    "chosen, over": "analyst",
    "chosen, not started": "writer",
    "chosen, not in the Run": "reviewer",
    "two at work, the last started": "reviewer",
    "started together, the first of the pipeline": "analyst",
    "at work goes before waiting": "analyst",
    "a wait of an interactive node goes before one at work alone": "reviewer",
    "interactive on an earlier lap only": "reviewer",
    "none interactive: the one that needs a look": "reviewer",
    "all over: the last of the pipeline that started": "reviewer",
    "nothing started: the first": "analyst",
    "laps not kept yet: the one that needs a look": "reviewer",
    "no node": null,
  });
});

it("a message can go to any agent whose session lives: the one chosen, else the current one, else the first", () => {
  const all = [node("analyst", "awaiting_user", "09:00"), node("reviewer", "completed", "09:10"), node("writer", "running", "09:05", false), node("script", "running", "09:05")];
  expect([liveSessionNodes(run(all)), liveSessionNodes(run(all, { status: "archived" }))]).toEqual([
    [{ id: "analyst", name: "ANALYST" }, { id: "writer", name: "writer" }],
    [],
  ]);
  const live = liveSessionNodes(run(all));
  expect([replyRecipient(live, "analyst", "writer"), replyRecipient(live, "writer", null), replyRecipient(live, "writer", "reviewer"), replyRecipient(live, "reviewer", "ghost"), replyRecipient([], "analyst", "analyst")]).toEqual([
    "writer",
    "writer",
    "writer",
    "analyst",
    null,
  ]);
});

it("the thread has a section per lap that started; one without a date comes last; a Run put away has none that lives (CORE-489)", () => {
  const lines = (state: RunState) => threadSections(state).map((s) => `${s.key} ${s.name} ${s.status} ${hour(s.startedAt)} ${hour(s.completedAt)}${s.interactive ? " interactive" : ""}${s.live ? " live" : ""}`);
  const nodes = [
    ran("analyst", [["completed", null], ["running", "09:20"]]),
    ran("reviewer", [["completed", "09:05", "09:08", { interactive: true }], ["running", "09:20", undefined, { interactive: true }]], { status: "awaiting_user" }),
    ran("writer", [["completed", "09:01", "09:02", { interactive: false }], ["waiting", null]]),
    ran("script", [["completed", "09:00", "09:01"]]),
  ];
  expect(lines(run(nodes))).toEqual([
    "writer/1 writer completed 09:01 09:02",
    "reviewer/1 REVIEWER completed 09:05 09:08 interactive",
    "analyst/2 ANALYST running 09:20 - live",
    "reviewer/2 REVIEWER awaiting_user 09:20 - interactive live",
    "analyst/1 ANALYST completed - -",
  ]);
  expect(lines(run(nodes, { status: "archived" })).filter((l) => l.includes("live"))).toEqual([]);
  // A Run read before its laps were kept: its nodes' own state, the node's own dates for its lap.
  expect(lines(run([ran("analyst", [["completed", "09:00", "09:04"]], { iterations: [] }), ran("reviewer", [["running", null]], { started_at: at("09:06"), completed_at: at("09:07") }), ran("writer", [["pending", null]], { iterations: undefined })]))).toEqual([
    "analyst/1 ANALYST completed 09:00 09:04",
    "reviewer/1 REVIEWER running 09:06 09:07 live",
  ]);
  const untyped = run([node("analyst", "running", "09:00")]);
  delete (untyped.node_defs[0] as { node_type?: string }).node_type;
  expect(threadSections(untyped).map((s) => s.nodeType)).toEqual(["agent"]);
});

it("the section at the reader's eye: the one the line crosses, or the last above it", () => {
  const boxes = [{ key: "a", top: 0, bottom: 100 }, { key: "b", top: 100, bottom: 300 }, { key: "c", top: 310, bottom: 400 }];
  expect(Object.fromEntries([-1, 0, 99, 100, 299, 300, 305, 310, 399, 400, 900].map((line) => [line, sectionAtLine(boxes, line)]))).toEqual({
    "0": "a",
    "99": "a",
    "100": "b",
    "299": "b",
    "300": "b",
    "305": "b",
    "310": "c",
    "399": "c",
    "400": "c",
    "900": "c",
    "-1": "a",
  });
  expect(sectionAtLine([], 10)).toEqual(null);
});

it("what an agent waits for, in what PDO knows of it, and whether only its terminal answers (CORE-488)", () => {
  const since = at("09:55");
  const waits = (awaiting: Partial<NonNullable<NodeState["awaiting"]>> | undefined, last: Parameters<typeof inputNeeded>[1], harness?: string, status: NodeState["status"] = "awaiting_user") => ({ node: { status, harness, awaiting: awaiting && { since, ...awaiting } } as Pick<NodeState, "status" | "awaiting" | "harness">, last });
  const [asked, told, bash, bare, done, choice, empty] = thread(
    says("Ship now?"), says("Go", "prompt"), calls("Bash", "npm publish", { status: "pending" }), calls("Bash", "", { status: "pending" }), calls("Bash", "ls"),
    calls("AskUserQuestion", "", { status: "pending", question: { questions: [{ header: "Ship", question: "Now or later?", multi_select: false, options: [] }] } }),
    calls("AskUserQuestion", "", { status: "pending", question: { questions: [] } }),
  );
  const declared = { cause: "declared" } as const;
  const cases = {
    "at work": waits(declared, asked, undefined, "running"),
    "waiting, no cause given": waits(undefined, asked),
    "its children": waits({ cause: "children_pending" }, asked),
    "Approve": waits({ cause: "completion_not_released" }, asked),
    "a question it declared": waits({ ...declared, message: "Which one?" }, asked),
    "a question it declared, read from another node's thread": waits({ ...declared, message: "Which one?" }, null),
    "a question it asked in its last message": waits(declared, asked),
    "its turn ended": waits({ cause: "turn_ended" }, told),
    "a permission": waits({ ...declared, message: "Which one?" }, bash),
    "a permission for a call without words": waits(declared, bare),
    "a native question": waits(declared, choice),
    "a native question without one": waits(declared, empty),
    "nothing asked, after a call": waits(declared, done),
    "nothing asked, after a person": waits(declared, told),
    "nothing asked, nothing said": waits(declared, undefined),
    "another node's wait": waits(declared, null),
    "a dialog of Claude Code": waits({ cause: "harness_dialog", message: "all of it", dialog: { id: "m", title: "M", hint: "", summary: "trust it?" } }, asked, "claude"),
    "a dialog, no harness named": waits({ cause: "harness_dialog", message: "all of it" }, asked),
    "a dialog without words": waits({ cause: "harness_dialog" }, asked, "copilot"),
    "a dialog of opencode": waits({ cause: "harness_dialog" }, asked, "opencode"),
    "a dialog of pi": waits({ cause: "harness_dialog" }, asked, "pi"),
    "a dialog of another harness": waits({ cause: "harness_dialog" }, asked, "mine"),
  };
  const line = ({ node: waiting, last }: ReturnType<typeof waits>) => {
    const needed = inputNeeded(waiting, last);
    if (!needed) return null;
    const { lead, detail } = inputNeededText(needed, "Reviewer");
    return `${lead} | ${detail} | ${inTerminalOnly(needed) ? "terminal" : "thread"}`;
  };
  expect(each(cases, line)).toEqual({
    "at work": null,
    "waiting, no cause given": null,
    "its children": null,
    "Approve": null,
    "a question it declared": "Reviewer is waiting for your answer | Which one? | thread",
    "a question it declared, read from another node's thread": "Reviewer is waiting for your answer | Which one? | thread",
    "a question it asked in its last message": "Reviewer is waiting for your answer | null | thread",
    "its turn ended": "Reviewer is waiting for your answer | null | thread",
    "a permission": "Reviewer asks your permission in its terminal | to run Bash: npm publish | terminal",
    "a permission for a call without words": "Reviewer asks your permission in its terminal | to run Bash | terminal",
    "a native question": "Reviewer is waiting for your answer | Now or later? | thread",
    "a native question without one": "Reviewer is waiting for your answer | null | thread",
    "nothing asked, after a call": "Reviewer is waiting for you | without a question: its terminal shows where it stopped | terminal",
    "nothing asked, after a person": "Reviewer is waiting for you | without a question: its terminal shows where it stopped | terminal",
    "nothing asked, nothing said": "Reviewer is waiting for you | without a question: its terminal shows where it stopped | terminal",
    "another node's wait": "Reviewer is waiting for you | its thread shows what for | thread",
    "a dialog of Claude Code": "Claude Code is asking you in Reviewer's terminal | trust it? | terminal",
    "a dialog, no harness named": "Claude Code is asking you in Reviewer's terminal | all of it | terminal",
    "a dialog without words": "Copilot CLI is asking you in Reviewer's terminal | null | terminal",
    "a dialog of opencode": "opencode is asking you in Reviewer's terminal | null | terminal",
    "a dialog of pi": "pi is asking you in Reviewer's terminal | null | terminal",
    "a dialog of another harness": "mine is asking you in Reviewer's terminal | null | terminal",
  });
});

it("the agent's turn: since the last word given to it, over once it has said its own for 30 s", () => {
  const [brief, reply, call, undated, silent] = thread(says("Go", "prompt", { at: at("09:00") }), says("Done", "agent", { at: at("09:10") }), calls("Bash", "ls"), says("Again", "prompt"), says("Hm"));
  expect([workingSince([brief, reply, call], at("08:00")), workingSince([brief, reply, undated], at("08:00")), workingSince([reply, call], at("08:00")), workingSince([], null)].map(hour)).toEqual([
    "09:00",
    "09:00",
    "08:00",
    "-",
  ]);
  const now = Date.parse(at("09:10"));
  expect([quietSince(reply, now + 29_999), quietSince(reply, now + 30_000), quietSince(brief, now + 60_000), quietSince(call, now + 60_000), quietSince(silent, now + 60_000), quietSince(undefined, now), quietSince({ ...reply, at: "soon" } as typeof reply, now)].map(hour)).toEqual([
    "-",
    "09:10",
    "-",
    "-",
    "-",
    "-",
    "-",
  ]);
  expect(["planner/iter-1/live/costs.md", "live/costs.md", "planner/alive/costs.md", "live/a/live/b.md", "costs.md"].map(liveFileLabel)).toEqual([
    "live/costs.md",
    "live/costs.md",
    "costs.md",
    "live/b.md",
    "costs.md",
  ]);
  expect([writtenAt(new Date(2026, 11, 1, 9, 5).toISOString()), writtenAt(new Date(2026, 11, 1, 19, 45).toISOString()), writtenAt(null), writtenAt("soon")]).toEqual([
    "09:05",
    "19:45",
    null,
    null,
  ]);
});

it("a draft that could not cross to the terminal, or back, says why and stays (CORE-488)", () => {
  const refused = (error?: unknown) => new ApiError("Conflict", { status: 409, body: { error, message: "the daemon says" } });
  const causes = { "someone else has it": refused("not_pilot"), "a harness PDO cannot type into": refused("input_not_supported"), "no input on screen": refused("input_unreadable"), "another refusal": refused("odd"), "a refusal without a reason": refused(3), "no answer": new Error("offline"), "not an error": "gone" };
  expect(each(causes, (cause) => [draft.draftKeptMessage(cause), draft.inputKeptMessage(cause)])).toEqual({
    "someone else has it": ["Someone else has the terminal: your draft stays in the reply box", "Someone else has the terminal: its input stays there"],
    "a harness PDO cannot type into": [
      "PDO cannot type into this harness's input: your draft stays in the reply box",
      "PDO cannot read this harness's input: your text stays in the terminal",
    ],
    "no input on screen": [
      "The terminal shows no input right now: your draft stays in the reply box",
      "The terminal shows no input right now: your text stays there",
    ],
    "another refusal": ["Your draft stays in the reply box: the daemon says", "Your text stays in the terminal: the daemon says"],
    "a refusal without a reason": ["Your draft stays in the reply box: the daemon says", "Your text stays in the terminal: the daemon says"],
    "no answer": ["Your draft stays in the reply box: offline", "Your text stays in the terminal: offline"],
    "not an error": ["Your draft stays in the reply box: gone", "Your text stays in the terminal: gone"],
  });
  expect([draft.draftAfterTerminal("", "typed"), draft.draftAfterTerminal(" ", "typed"), draft.draftAfterTerminal("kept", ""), draft.draftAfterTerminal("kept", "typed")]).toEqual([
    "typed",
    "typed",
    "kept",
    "kept\ntyped",
  ]);
});

it("a chart is drawn when every series has a finite value per label, a pie a share to show, a scatter numbers on both sides (CORE-470)", () => {
  const spec = (over: Partial<ChartSpec>, ...values: number[][]): ChartSpec => ({ kind: "line", labels: ["1", "2"], series: values.map((v, i) => ({ name: `s${i}`, values: v })), ...over });
  const many = (n: number) => Array.from({ length: n }, (_, i) => String(i));
  const specs = {
    "two lines": spec({}, [1, 2], [3, 4]), "six series": spec({}, ...many(6).map(() => [1, 2])), "seven series": spec({}, ...many(7).map(() => [1, 2])),
    "no series": spec({}), "no label": spec({ labels: [] }, []), "a value short": spec({}, [1, 2], [1]), "a value too many": spec({}, [1, 2, 3]), "not finite": spec({}, [1, Infinity]),
    "negative bars": spec({ kind: "bar" }, [-1, 2]),
    "a pie": spec({ kind: "pie" }, [0, 2]), "a pie of 8": spec({ kind: "pie", labels: many(8) }, many(8).map(() => 1)), "a pie of 9": spec({ kind: "pie", labels: many(9) }, many(9).map(() => 1)),
    "a negative slice": spec({ kind: "pie" }, [-1, 2]), "a pie of nothing": spec({ kind: "pie" }, [0, 0]), "a pie reads its first series only": spec({ kind: "pie" }, [1, 2], [-1, 0]),
    "a scatter": spec({ kind: "scatter", labels: ["-1", "2.5"] }, [3, 4]), "a scatter of words": spec({ kind: "scatter", labels: ["a", "2"] }, [3, 4]), "a scatter with a blank": spec({ kind: "scatter", labels: [" ", "2"] }, [3, 4]),
  };
  expect(each(specs, isDrawable)).toEqual({
    "two lines": true,
    "six series": true,
    "seven series": false,
    "no series": false,
    "no label": false,
    "a value short": false,
    "a value too many": false,
    "not finite": false,
    "negative bars": true,
    "a pie": true,
    "a pie of 8": true,
    "a pie of 9": false,
    "a negative slice": false,
    "a pie of nothing": false,
    "a pie reads its first series only": true,
    "a scatter": true,
    "a scatter of words": false,
    "a scatter with a blank": false,
  });
});

it("a message is cut at its openui blocks; any other fence, or one never closed, stays text", () => {
  const cut = (text: string) => splitInjectedBlocks(text).map((s) => [s.kind, s.kind === "block" ? s.source : s.text]);
  const block = "```openui\nroot = A()\n```";
  expect(each({ "text alone": "hello", "text around": `Before\n${block}\nAfter`, "two blocks": `${block}\n\n${block.replace("A", "B")}`, "spaces on the fences": "```openui \t\r\nroot = A()\r\n```  ", empty: "```openui\n```", "of two lines": "```openui\na = 1\nroot = A(a)\n```", "never closed": "```openui\nroot = A(", "another fence": "```js\nalert(1)\n```", "not at the start of a line": ` ${block}`, nothing: "" }, cut)).toEqual({
    "text alone": [["text", "hello"]],
    "text around": [["text", "Before\n"], ["block", "root = A()"], ["text", "\nAfter"]],
    "two blocks": [["block", "root = A()"], ["block", "root = B()"]],
    "spaces on the fences": [["block", "root = A()"]],
    "empty": [["block", ""]],
    "of two lines": [["block", "a = 1\nroot = A(a)"]],
    "never closed": [["text", "```openui\nroot = A("]],
    "another fence": [["text", "```js\nalert(1)\n```"]],
    "not at the start of a line": [["text", " ```openui\nroot = A()\n```"]],
    "nothing": [],
  });
  expect([hasInjectedBlock(`a\n${block}`), hasInjectedBlock("```openui\nroot = A("), hasInjectedBlock("# Title")]).toEqual([true, false, false]);
  const parts = threadParts(splitInjectedBlocks(`One\n${block}\nTwo\n${block.replace("A", "B")}\nThree\n${block}\n${block}`), (source) => source.includes("A"));
  expect(parts.map((p) => (p.kind === "component" ? p.source : p.segments.map((s) => (s.kind === "block" ? s.source : s.text))))).toEqual([
    ["One\n"],
    "root = A()",
    ["\nTwo\n", "root = B()", "\nThree\n"],
    "root = A()",
    "root = A()",
  ]);
});

it("a live artifact is a component when a markdown file holds a block PDO draws, of its kind when it is alone in it (CORE-490)", () => {
  const one = '```openui\nroot = Table(["A"], [["x"]], "Results")\n```';
  const cases: Record<string, Parameters<typeof classifyLive>> = {
    "a block alone": ["markdown", one], "under a frontmatter": ["markdown", `---\ntitle: x\n---\n${one}`], "with text around": ["markdown", `Context.\n\n${one}`], "two blocks": ["markdown", `${one}\n\n${one}`],
    "text alone": ["markdown", "# Progress"], "a block PDO does not draw": ["markdown", "```openui\nroot = Nope(1)\n```"], "one it draws beside one it does not": ["markdown", `${one}\n\n\`\`\`openui\nroot = Nope(1)\n\`\`\``],
    "another type": ["html", one], "an image, not read": ["image", null], "not read yet": ["markdown", null],
  };
  expect(each(cases, ([type, text]) => [classifyLive(type, text), liveTypeLabel(type, classifyLive(type, text))])).toEqual({
    "a block alone": [
      { component: true, only: "root = Table([\"A\"], [[\"x\"]], \"Results\")", head: { kind: "Table", title: "Results" } },
      "component · table",
    ],
    "under a frontmatter": [
      { component: true, only: "root = Table([\"A\"], [[\"x\"]], \"Results\")", head: { kind: "Table", title: "Results" } },
      "component · table",
    ],
    "with text around": [{ component: true, only: null, head: null }, "component"],
    "two blocks": [{ component: true, only: null, head: null }, "component"],
    "text alone": [{ component: false }, "markdown"],
    "a block PDO does not draw": [{ component: false }, "markdown"],
    "one it draws beside one it does not": [{ component: true, only: null, head: null }, "component"],
    "another type": [{ component: false }, "html"],
    "an image, not read": [{ component: false }, "image"],
    "not read yet": [null, "markdown"],
  });
});

it("a diagram's question starts the answer, on one line, under what is already written", () => {
  expect([askAboutText("  Billing \n API "), withPrefill(" ", "About X: "), withPrefill("Hello \n\n", "About X: ")]).toEqual([
    "About Billing API: ",
    "About X: ",
    "Hello\nAbout X: ",
  ]);
});

it("Approve is for an interactive lap, never for one that is not known", () => {
  expect([{ interactive: true }, { interactive: false }, {}, undefined].map((lap) => chatApproveShown(lap))).toEqual([true, false, false, false]);
});
