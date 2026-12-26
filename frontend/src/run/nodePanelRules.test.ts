import { describe, expect, it } from "vitest";
import type { LastResume } from "../shared/generated/LastResume";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import type { RunState } from "../shared/generated/RunState";
import type { SetAside } from "../shared/generated/SetAside";
import type { SetAsidePhase } from "../shared/generated/SetAsidePhase";
import type { TranscriptEntry } from "../shared/generated/TranscriptEntry";
import { ApiError } from "../shared/http/client";
import { calls, says, thread } from "../test/nodePanel";
import { table } from "../test/table";
import { activityCount, activityDigest, activityState, formAnswer, hasUnanswered, liveFormAnswer, needsTerminal, promptMarkdown, threadItems, type ToolEntry } from "./model/conversation";
import { displayedDurations, iterationDurations, type IterationTiming, nodeIterationTimings } from "./model/iterationDuration";
import { liveDisplayPath, newestUpdate } from "./model/liveArtifacts";
import { answeredPreview, clickOption, NO_PICK, questionCardState, typeOther } from "./model/nativeQuestion";
import { importBlockedReason, notPilotRefusal, stageImportFiles } from "./model/nodeImport";
import * as format from "./model/nodeDetailFormat";
import { nodePlayKind } from "./model/nodePlay";
import * as status from "./model/nodeStatus";
import { childCostKnown, childCostText, countChildren, landingNode, totalChildren, type RunChildEntry } from "./model/orchestration";
import { proposedAnswers, replyOffered } from "./model/reply";
import * as aside from "./model/setAside";
import { withSetAsideRows } from "./model/setAsideThread";
import { formatBytes, mergeCounts, olderPage, refreshFrom, type TranscriptView } from "./model/transcript";

/** The rules of a node's panel that a scenario only reaches by their corners, or that the canvas, the Runs list and the chat read too. */

const T = (clock: string) => `2026-12-01T${clock}Z`;

describe("the time of an iteration", () => {
  it("is Active and Waiting, their sum the Total, whatever the clocks say", () => {
    const now = Date.parse(T("10:10:00"));
    table<Partial<IterationTiming>, [number, number, number] | null>(
      {
        "over, without a wait": [{ completed_at: T("10:04:00") }, [240, 240, 0]],
        "over, with closed waits": [{ completed_at: T("10:04:00"), waited_ms: 60_000 }, [240, 180, 60]],
        "at work": [{ status: "running", waited_ms: 60_000 }, [600, 540, 60]],
        "in a wait, on top of a closed one": [{ status: "awaiting_user", waited_ms: 60_000, open_wait_since: T("10:08:00") }, [600, 420, 180]],
        "parked on its children, no wait open": [{ status: "awaiting_user", waited_ms: 60_000 }, [600, 540, 60]],
        "a wait that would begin later than now": [{ status: "awaiting_user", open_wait_since: T("10:11:00") }, [600, 600, 0]],
        "more waits than time": [{ completed_at: T("10:04:00"), waited_ms: 900_000 }, [240, 0, 240]],
        "waits below zero": [{ completed_at: T("10:04:00"), waited_ms: -5 }, [240, 240, 0]],
        "a wait whose date cannot be read": [{ status: "running", open_wait_since: "?" }, [600, 600, 0]],
        "an end before its start": [{ completed_at: T("09:59:00") }, [0, 0, 0]],
        "never started": [{ started_at: null, status: "running" }, null],
        "a start that cannot be read": [{ started_at: "?", status: "running" }, null],
        "stopped without an end": [{ status: "stopped" }, null],
        "an end that cannot be read": [{ completed_at: "?" }, null],
      },
      (over) => {
        const d = iterationDurations({ status: "completed", started_at: T("10:00:00"), completed_at: null, ...over }, now);
        return d && [d.total / 1000, d.active / 1000, d.waiting / 1000];
      },
    );
  });

  it("is said in whole seconds that still add up, the figure at rest standing still", () => {
    const shown = ([total, active, open]: [number, number, boolean]) => {
      const d = displayedDurations({ total, active, waiting: total - active }, open);
      return [d.total, d.active, d.waiting].map((ms) => ms / 1000);
    };
    table<[number, number, boolean], number[]>(
      {
        "each fraction lost would lose a second": [[198_600, 135_700, false], [199, 136, 63]],
        "at work, as Stats › Performance rounds it": [[174_783, 84_408, false], [175, 85, 90]],
        "at work: Waiting stands": [[199_600, 136_700, false], [200, 137, 63]],
        "at work, the same fractions as in a wait": [[199_400, 135_600, false], [199, 135, 64]],
        "in a wait: Active stands": [[198_600, 135_400, true], [199, 135, 64]],
        "in a wait, 400 ms later": [[199_000, 135_400, true], [199, 135, 64]],
        "all of it active": [[400, 400, true], [0, 0, 0]],
        "rounded over the Total": [[1_400, 1_400, true], [1, 1, 0]],
        "a wait rounded over the Total": [[700, 0, false], [1, 0, 1]],
      },
      shown,
    );
  });
});

it("the lap of a node back in the queue waits, whatever its row says (CORE-527)", () => {
  const node = { iter: 2, started_at: T("10:00:00"), completed_at: null, iterations: [{ iter: 1, status: "completed", started_at: T("09:00:00") }, { iter: 2, status: "running", started_at: null }] };
  const read = (status: string) => nodeIterationTimings({ ...node, status } as never).map((it) => `${it.iter} ${it.status} ${it.started_at}`);
  expect([read("running"), read("waiting")]).toEqual([
    ["1 completed 2026-12-01T09:00:00Z", "2 running 2026-12-01T10:00:00Z"],
    ["1 completed 2026-12-01T09:00:00Z", "2 waiting 2026-12-01T10:00:00Z"],
  ]);
});

it("the lap in progress is read even when it has no row: its launch failed, or it waits for its first start (CORE-684)", () => {
  const done = { iter: 1, status: "completed", started_at: T("09:00:00"), completed_at: T("09:01:00") };
  const died = { iter: 2, status: "interrupted", started_at: T("09:02:00"), completed_at: null };
  /** On its second lap, the node keeps the dates of the first. */
  const read = (status: string, ...iterations: object[]) => nodeIterationTimings({ ...done, status, iter: 2, iterations } as never);
  expect({ interrupted: read("interrupted", done), waiting: read("waiting", done), pending: read("pending", done), "died at work": read("interrupted", done, died) }).toEqual({
    interrupted: [done, { iter: 2, status: "interrupted", started_at: null, completed_at: null }],
    waiting: [done, { iter: 2, status: "waiting", started_at: null, completed_at: null }],
    pending: [done],
    "died at work": [done, died],
  });
});

describe("the end of a session", () => {
  it("is told from the cause its Runner gave (CORE-405)", () => {
    const told = (reason: string | null) => [status.abnormalSessionEnd(reason), status.exitedCleanly(reason)];
    table<string | null, [string | null, boolean]>(
      {
        "no cause": [null, [null, false]],
        "ended by itself": ["session ended with exit code 0", [null, true]],
        "code 0 then a word": ["ended with exit code 0, before the end", [null, true]],
        "code 01 is no 0": ["ended with exit code 01", ["exit code 01", false]],
        "in error": ["session ended with exit code 137", ["exit code 137", false]],
        "below zero": ["session ended with exit code -1", ["exit code -1", false]],
        killed: ["was killed by signal 9", ["killed by signal 9", false]],
        "its status unknown": ["session ended, its exit status unknown", ["exit status unknown", false]],
        "its status not read": ["closed before its exit status could be read", ["exit status not read", false]],
        "found gone": ["tmux session is gone", [null, false]],
      },
      told as (reason: string | null) => [string | null, boolean],
    );
  });

  it("names a retry Relaunch when an interrupted node lost its Runner, else as its surface does (CORE-492)", () => {
    table<[NodeStatus, string | null], string>(
      {
        "a lost Runner": [["interrupted", "runner_lost: aws-1 is gone"], "Relaunch"],
        "another interruption": [["interrupted", "session died"], "Reopen"],
        "no cause": [["interrupted", null], "Reopen"],
        "the words further on": [["interrupted", "the runner_lost: x"], "Reopen"],
        "failed since": [["failed", "runner_lost: aws-1 is gone"], "Reopen"],
      },
      ([node, reason]) => status.retryVerb(node, reason, "Reopen"),
    );
  });
});

describe("a call of the agent", () => {
  it("is said with its file as a reader knows it, whole in the tooltip (CORE-482)", () => {
    const tool = (name: string, summary: string) => [calls(name, summary) as ToolEntry];
    table<ToolEntry[], string[]>(
      {
        "a file": [tool("Read", "/home/me/shop/src/cart.ts"), ["Read cart.ts", "Read /home/me/shop/src/cart.ts"]],
        "a live file": [tool("Write", "/w/impl/iter-1/live/architecture.md"), ["Write live/architecture.md", "Write /w/impl/iter-1/live/architecture.md"]],
        "a folder": [tool("Edit", "/home/me/src/"), ["Edit src", "Edit /home/me/src/"]],
        "the root": [tool("NotebookEdit", "/"), ["NotebookEdit /", "NotebookEdit /"]],
        "a path with a space": [tool("MultiEdit", "/my files/a.ts"), ["MultiEdit /my files/a.ts", "MultiEdit /my files/a.ts"]],
        "a relative one": [tool("Read", "src/cart.ts"), ["Read src/cart.ts", "Read src/cart.ts"]],
        "a command": [tool("Bash", "/usr/bin/env"), ["Bash /usr/bin/env", "Bash /usr/bin/env"]],
        "no detail": [tool("Bash", ""), ["Bash", "Bash"]],
        "one after the other": [[...tool("Bash", "ls"), ...tool("Read", "/a/README.md")], ["Bash ls, Read README.md", "Bash ls, Read /a/README.md"]],
      },
      (tools) => [activityDigest(tools), activityDigest(tools, true)],
    );
    table<number, string>({ one: [1, "1 action"], several: [3, "3 actions"] }, activityCount);
  });

  it("left without an answer by an iteration that ended is not done; beside a failed one, the cross stays (CORE-662)", () => {
    type Status = "ok" | "error" | "pending";
    table<[Status[], boolean], [string, boolean]>(
      {
        "at work": [[["ok", "pending"], true], ["running", false]],
        "all answered": [[["ok", "ok"], false], ["done", false]],
        "one failed": [[["error", "ok"], false], ["error", false]],
        "one unanswered": [[["ok", "pending"], false], ["unanswered", true]],
        "one failed, one unanswered": [[["error", "pending"], false], ["error", true]],
      },
      ([went, live]) => {
        const tools = went.map((status) => calls("Bash", "ls", { status }) as ToolEntry);
        return [activityState(tools, live), hasUnanswered(tools, live)];
      },
    );
  });

  it("reads claude's bash mode as code, whatever the code holds", () => {
    table<string, string>(
      {
        "a command": ["<bash-input>ls</bash-input>", "```sh\n! ls\n```"],
        "its output": ["<bash-stdout>a.ts</bash-stdout><bash-stderr></bash-stderr>", "```text\na.ts\n```"],
        "its fences": ["<bash-stdout>```\nx\n```` y</bash-stdout><bash-stderr></bash-stderr>", "`````text\n```\nx\n```` y\n`````"],
        "a silent one": ["<bash-stdout></bash-stdout><bash-stderr></bash-stderr>", "*The command printed nothing*"],
        "a message": ["Use `euros`", "Use `euros`"],
        "a message that quotes one": ["Type <bash-input>ls</bash-input>", "Type <bash-input>ls</bash-input>"],
      },
      promptMarkdown,
    );
  });

  it("holds the live read of a transcript no longer than a page (CORE-81)", () => {
    const view = (entries: TranscriptEntry[]) => refreshFrom({ entries } as TranscriptView, 50);
    const many = (n: number) => Array.from({ length: n }, () => says("x"));
    const pending = calls("Bash", "", { status: "pending" });
    table<TranscriptEntry[], number>(
      {
        "nothing read": [[], 0],
        "nothing runs": [thread(...many(3)), 3],
        "a call runs": [thread(says("x"), pending, says("x"), pending), 1],
        "its session died in it, long ago": [thread(pending, ...many(50)), 51],
        "a later one runs": [thread(pending, ...many(50), pending, says("x")), 51],
      },
      view,
    );
  });
});

it("a transcript is read back to its start, and no further", () => {
  const view = (first: number) => ({ entries: [{ index: first }], total: 60 }) as unknown as TranscriptView;
  expect([olderPage(view(55), 50), olderPage(view(20), 50), olderPage(view(0), 50)]).toEqual([{ after: 5, limit: 50 }, { after: 0, limit: 20 }, null]);
});

it("each row of a thread has a key of its own, PDO's words and the answer beside them read without the lines between", () => {
  const asked = (n: number) => calls("AskUserQuestion", `${n}`, { question: { questions: [] } } as never);
  // An answer right under its mark is whole.
  expect(threadItems(thread(says("[pdo-runtime] Back.\n[pdo-answer]\neuros", "prompt")), false).map((item) => "text" in item && item.text)).toEqual(["Back.", "euros"]);
  const resumed = (n: number) => says(`[pdo-runtime]  Back at work. \n\n[pdo-answer]\n\n euros ${n} \n`, "prompt");
  const items = threadItems(thread(asked(1), asked(2), resumed(1), resumed(2), says("[pdo-runtime] Go on. \n", "prompt")), false);
  expect(new Set(items.map((item) => item.key)).size).toBe(7);
  expect(items.map((item) => ("text" in item ? item.text : item.kind))).toEqual(["question", "question", "Back at work.", "euros 1", "Back at work.", "euros 2", "Go on."]);
});

it("only the terminal answers a dialog, on the lap at work", () => {
  const blocked = calls("Bash", "ls", { status: "pending" } as never) as TranscriptEntry;
  const leads = (iter: number, status = "awaiting_user") => needsTerminal({ status, iter: 2, awaiting: undefined } as never, iter, blocked);
  expect([leads(2), leads(1), leads(2, "running")]).toEqual([true, false, false]);
});

it("a live read past what the reader loaded brings the counts alone", () => {
  const entries = thread(says("x"));
  const loaded = { available: true, harness: "claude", entries, total: 1, messages: 1, toolCalls: 0 } as TranscriptView;
  const page = { available: true, harness: null, entries: thread(says("y"), says("z")), total: 9, messages: 5, tool_calls: 4 } as never;
  expect(mergeCounts(loaded, page)).toEqual({ available: true, harness: "claude", entries, total: 9, messages: 5, toolCalls: 4 });
});

describe("the Réponse of a form (CORE-468, CORE-482)", () => {
  const form = "Form reply: colour = red";
  const prompt = (text: string, at?: string) => says(text, "prompt", { at });
  it("is the one that follows its message, before the agent speaks again", () => {
    table<TranscriptEntry[], string | null>(
      {
        "none yet": [[], null],
        "right after": [[prompt(form)], form],
        "past the calls and another message": [[calls("Bash"), prompt("Wait"), prompt(`\n ${form}`)], `\n ${form}`],
        "after the agent spoke again": [[says("So?"), prompt(form)], null],
        "a message that only quotes it": [[prompt(`I sent « ${form} »`)], null],
      },
      (after) => {
        const items = threadItems(thread(says("Which?"), ...after), false);
        return formAnswer(items, 0)?.trimEnd() ?? null;
      },
    );
  });

  it("is, for a live artifact, the last one sent since it was written", () => {
    const items = threadItems(thread(prompt(form, T("10:00:00")), says(form, "agent", { at: T("10:03:00") }), prompt("Form reply: colour = blue", T("10:02:00")), prompt("Thanks", T("10:04:00")), prompt("Form reply: no date")), false);
    table<string | null, string | null>(
      {
        "written before both": [T("09:00:00"), "Form reply: colour = blue"],
        "written as it was sent": [T("10:02:00"), "Form reply: colour = blue"],
        "written since": [T("10:02:01"), null],
        "never written": [null, null],
        "a date that cannot be read": ["?", null],
      },
      (written) => liveFormAnswer(items, written),
    );
    // The answer may be the first row read.
    expect(liveFormAnswer(items.slice(0, 1), T("09:00:00"))).toBe(form);
  });
});

describe("a Run set aside, on each surface (ADR-0133)", () => {
  const since = new Date(2026, 11, 1, 9, 5).toISOString();
  const runs: Record<string, SetAside> = {
    "set aside": { since, phase: "set_aside", runner_name: "aws-1", runner: "id-1" },
    "a Runner without a name": { since, phase: "set_aside", runner: "id-1" },
    "a Runner forgotten": { since: "soon", phase: "set_aside" },
    "in line": { since, phase: "waiting", queue_rank: 1, answers: [{ node_id: "impl", iter: 1, text: "x" }] } as unknown as SetAside,
    "in line, second": { since, phase: "waiting", queue_rank: 2, waits_because: "aws-2 drains" },
    "in line, third": { since, phase: "waiting", queue_rank: 3 },
    "in line, eleventh": { since, phase: "waiting", queue_rank: 11, answers: [] },
    "no rank known": { since, phase: "waiting" },
    resuming: { since, phase: "resuming", resuming_on: "aws-2" },
    "resuming somewhere": { since, phase: "resuming" },
  };
  it("says where it stands above the canvas, in the Runs list and on its card", () => {
    const said = Object.fromEntries(Object.entries(runs).map(([name, run]) => {
      const line = aside.setAsideCanvasLine(run, 2)!;
      return [name, [`${line.icon} ${line.tone}`, line.text, line.title, aside.setAsideListLine(run), aside.setAsideCardTip(run)]];
    }));
    expect(said).toEqual({
      "set aside": [
        "moon skipped",
        "Set aside since 09:05 · 2 nodes await you · it takes no place; an answer resumes it",
        "Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.",
        "set aside · awaits you · no place taken",
        "Set aside at 09:05 · its place on aws-1 given back · an answer resumes it",
      ],
      "a Runner without a name": [
        "moon skipped",
        "Set aside since 09:05 · 2 nodes await you · it takes no place; an answer resumes it",
        "Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.",
        "set aside · awaits you · no place taken",
        "Set aside at 09:05 · its place on id-1 given back · an answer resumes it",
      ],
      "a Runner forgotten": [
        "moon skipped",
        "Set aside since soon · 2 nodes await you · it takes no place; an answer resumes it",
        "Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.",
        "set aside · awaits you · no place taken",
        "Set aside at soon · its place on its Runner given back · an answer resumes it",
      ],
      "in line": [
        "hourglass skipped",
        "Waiting for a Runner to resume · 1st in line · your answer is kept",
        "Every Runner that carries it is full. It resumes first, ahead of the new Runs.",
        "waiting for a Runner to resume · 1st",
        "Set aside at 09:05 · its place on its Runner given back · an answer resumes it",
      ],
      "in line, second": [
        "hourglass skipped",
        "Waiting for a Runner to resume · 2nd in line",
        "Aws-2 drains. It resumes first, ahead of the new Runs.",
        "waiting for a Runner to resume · 2nd",
        "Set aside at 09:05 · its place on its Runner given back · an answer resumes it",
      ],
      "in line, third": [
        "hourglass skipped",
        "Waiting for a Runner to resume · 3rd in line",
        "Every Runner that carries it is full. It resumes first, ahead of the new Runs.",
        "waiting for a Runner to resume · 3rd",
        "Set aside at 09:05 · its place on its Runner given back · an answer resumes it",
      ],
      "in line, eleventh": [
        "hourglass skipped",
        "Waiting for a Runner to resume · 11th in line",
        "Every Runner that carries it is full. It resumes first, ahead of the new Runs.",
        "waiting for a Runner to resume · 11th",
        "Set aside at 09:05 · its place on its Runner given back · an answer resumes it",
      ],
      "no rank known": [
        "hourglass skipped",
        "Waiting for a Runner to resume",
        "Every Runner that carries it is full. It resumes first, ahead of the new Runs.",
        "waiting for a Runner to resume",
        "Set aside at 09:05 · its place on its Runner given back · an answer resumes it",
      ],
      "resuming": [
        "spinner running",
        "Resuming on aws-2…",
        "Its conversation and its files come back, in about 20 s.",
        "resuming on aws-2…",
        "Set aside at 09:05 · its place on its Runner given back · an answer resumes it",
      ],
      "resuming somewhere": [
        "spinner running",
        "Resuming on a Runner…",
        "Its conversation and its files come back, in about 20 s.",
        "resuming on a Runner…",
        "Set aside at 09:05 · its place on its Runner given back · an answer resumes it",
      ],
    });
    expect([aside.setAsideCanvasLine(null, 1), aside.setAsideCanvasLine(runs["set aside"], 0)?.text, aside.setAsidePhase({}), aside.setAsidePhase({ set_aside: runs.resuming })]).toEqual([
      null,
      "Set aside since 09:05 · 1 node awaits you · it takes no place; an answer resumes it",
      null,
      "resuming",
    ]);
  });

  it("keeps each answer for its own node; one may be given to a session that is stopped, on its lap alone", () => {
    const kept = { since, phase: "set_aside", answers: [{ node_id: "impl", iter: 1, text: "euros" }] } as unknown as SetAside;
    expect([aside.setAsideThread(kept, "impl", 1).answer, aside.setAsideThread(kept, "impl", 2).answer, aside.setAsideThread(kept, "test", 1).answer]).toEqual(["euros", null, null]);
    const offered = (set_aside: boolean, iter: number, live = false) => replyOffered({ node: { iter: 2, set_aside } as never, iter, live, isScript: false });
    expect([offered(true, 2), offered(true, 1), offered(false, 2), offered(false, 2, true)]).toEqual([true, false, false, true]);
  });

  it("marks a node until its Run is on its way back", () => {
    table<[boolean | undefined, SetAsidePhase | null], boolean>(
      {
        "set aside": [[true, "set_aside"], true],
        "in line": [[true, "waiting"], true],
        resuming: [[true, "resuming"], false],
        "on its Runner": [[true, null], false],
        "another node of the Run": [[undefined, "set_aside"], false],
      },
      ([set_aside, phase]) => aside.nodeShowsSetAside({ set_aside }, phase && { since, phase }),
    );
  });

  it("says once where it resumed, for the nodes that did", () => {
    const back = { at: since, runner_name: "aws-2", from_name: "aws-1", took_ms: 17_600, nodes: ["impl"] };
    table<object | null, string | null>(
      {
        never: [null, null],
        "without a list of nodes": [{ at: since, nodes: [] }, "resumed on its Runner at 09:05 · its conversation and its files came back"],
        "another node": [{ ...back, nodes: ["test"] }, null],
        "in no time": [{ ...back, from_name: "aws-2", took_ms: 0 }, "resumed on aws-2 at 09:05 · 1 s · its conversation and its files came back"],
        "from another": [back, "resumed on aws-2 at 09:05 (was on aws-1) · 18 s · its conversation and its files came back"],
      },
      (last) => aside.resumedLine(last as LastResume, "impl"),
    );
  });
  it("says it in the thread after the answer that resumed it, else after PDO's last line, else at the end", () => {
    const row = (kind: string, key: string) => ({ kind, key, index: 0, text: key }) as never;
    const last = { at: since, nodes: ["impl"] } as unknown as LastResume;
    const rows = (...items: never[]) => withSetAsideRows(items, { iter: 2, nodeIter: 2, nodeId: "impl", lastResume: last } as never).map((item) => item.key);
    const [said, pdo, answer] = [row("message", "m"), row("runtime", "pdo"), row("message", "x+answer")];
    expect([rows(said, pdo, said), rows(said), rows(pdo, answer, said), rows()]).toEqual([["m", "pdo", "resumed", "m"], ["m", "resumed"], ["pdo", "x+answer", "resumed", "m"], ["resumed"]]);
  });

});

describe("a question asked by the harness", () => {
  const question = { multi_select: true, options: [{ label: "A", preview: "a" }, { label: "B", preview: "b" }, { label: "C" }] } as never;
  it("keeps the picks in the order of its options, and shows the preview of the one answered", () => {
    const picks = [2, 0, 1, 2].reduce((pick, option) => clickOption(question, pick, option), NO_PICK);
    expect([picks.choices, ["A", "B", "C", "of my own", undefined].map((answer) => answeredPreview(question, answer))]).toEqual([[0, 1], ["a", "b", null, null, null]]);
  });

  it("takes one option alone, or words in its place; several of them, and words beside", () => {
    const [one, several] = [{ ...(question as object), multi_select: false } as never, question];
    const three = [2, 0, 1].reduce((pick, option) => clickOption(several, pick, option), NO_PICK);
    expect([three, typeOther(several, three, "mine"), clickOption(one, { choices: [2], other: "mine" }, 1), typeOther(one, { choices: [1], other: "" }, "mine"), typeOther(one, { choices: [1], other: "" }, "  ")]).toEqual([
      { choices: [0, 1, 2], other: "" },
      { choices: [0, 1, 2], other: "mine" },
      { choices: [1], other: "" },
      { choices: [], other: "mine" },
      { choices: [1], other: "  " },
    ]);
  });

  it("is answered in its card while PDO holds the wait, a wait without its cause included", () => {
    const state = (awaiting: object | undefined) => questionCardState({ status: "pending" } as never, { status: "awaiting_user", iter: 1, awaiting } as never, 1, true);
    expect([state(undefined), state({}), state({ cause: "declared" }), state({ cause: "harness_dialog" })]).toEqual(["open", "open", "open", "terminal"]);
    // Set aside, on the lap at work alone; a node gone from the Run holds no question.
    const held = (iter: number) => questionCardState({ status: "pending" } as never, { status: "awaiting_user", iter: 2, set_aside: true } as never, iter, true);
    expect([held(2), held(1), questionCardState({ status: "pending" } as never, undefined, 1, true)]).toEqual(["set_aside", "closed", "closed"]);
  });

  it("proposes no answer without an option", () => {
    const proposed = (awaiting: object) => proposedAnswers({ status: "awaiting_user", awaiting: { cause: "declared", since: "09:05", ...awaiting } } as never);
    expect([proposed({}), proposed({ options: [] }), proposed({ options: ["yes"] })]).toEqual([null, null, { options: ["yes"], multi: false, since: "09:05" }]);
  });
});

describe("the runs a node created", () => {
  const child = (status: string, stalled?: boolean) => ({ run_id: "c", pipeline_name: "p", status, stalled }) as RunChildEntry;
  it("are each counted once, in one of four colours (#723, #783)", () => {
    expect([totalChildren({ finished: 1, failed: 2, stale: 4, running: 8 }), totalChildren(countChildren([]))]).toEqual([15, 0]);
    table<RunChildEntry[], number[]>(
      {
        none: [[], [0, 0, 0, 0]],
        over: [["completed", "halted", "skipped", "archived"].map((s) => child(s)), [4, 0, 0, 0]],
        failed: [[child("failed"), child("failed", true)], [0, 2, 0, 0]],
        "without progress": [[child("running", true), child("awaiting_user", true), child("completed", true)], [1, 0, 2, 0]],
        "at work": [["running", "awaiting_user", "paused"].map((s) => child(s)), [0, 0, 0, 3]],
      },
      (children) => {
        const { finished, failed, stale, running } = countChildren(children);
        return [finished, failed, stale, running];
      },
    );
  });

  it("cost what could be counted, never $0 for want of a figure", () => {
    const slice = (over: object) => ({ harness: "claude", usd: 0.5, form: "derived", partial: false, unpriced_models: [], ...over });
    table<object | undefined, [string, number | null]>(
      {
        "no cost": [undefined, ["—", null]],
        "nothing ran": [{ usd: 0, partial: false }, ["—", null]],
        "ran for nothing": [{ usd: 0, partial: false, by_harness: [slice({ usd: 0 })] }, ["~$0.0000", 0]],
        "an estimate": [{ usd: 0.5, partial: false, by_harness: [slice({})] }, ["~$0.5000", 0.5]],
        "a figure of the harness": [{ usd: 1.5, partial: false, by_harness: [slice({ usd: 1.5, form: "reported", reported_in_usd: true })] }, ["$1.50", 1.5]],
        "a harness without a price": [{ usd: 1.5, partial: false, uncosted_harnesses: ["aider"] }, ["—", null]],
      },
      (cost) => [childCostText(cost as RunChildEntry["cost"]), childCostKnown(cost as RunChildEntry["cost"])],
    );
  });
});

it("a Run opens on the node that needs someone, else the failed one, else the one at work", () => {
  const run = (nodes: Record<string, NodeStatus>) => ({ node_defs: Object.keys(nodes).map((id) => ({ id })), nodes: Object.fromEntries(Object.entries(nodes).map(([id, s]) => [id, { status: s }])) }) as unknown as RunState;
  table<Record<string, NodeStatus>, string | null>(
    {
      "one waits": [{ a: "running", b: "failed", c: "awaiting_user", d: "awaiting_user" }, "c"],
      "one failed": [{ a: "running", b: "failed" }, "b"],
      "one works": [{ a: "completed", b: "running" }, "b"],
      "all is over": [{ a: "completed", b: "pending", c: "stale" }, null],
    },
    (nodes) => landingNode(run(nodes)),
  );
});

describe("a file", () => {
  it("is named by its size, its extension, its date", () => {
    table<number, [string, string]>(
      { "0": [0, ["0 B", "0 B"]], "999": [999, ["999 B", "999 B"]], "1000": [1000, ["1000 B", "1.0 kB"]], "1024": [1024, ["1.0 KB", "1.0 kB"]], "a million": [1_000_000, ["976.6 KB", "1.0 MB"]], "a mebibyte": [1_048_576, ["1.0 MB", "1.0 MB"]] },
      (n) => [format.formatSize(n), formatBytes(n)],
    );
    table<string | undefined, [string, string]>(
      {
        "a picture": ["shots/Cart.PNG", ["image", "PNG"]],
        "a text": ["notes.yml", ["text", "YML"]],
        "neither": ["data.parquet", ["none", "PARQ"]],
        "a hidden file": [".env", ["none", "FILE"]],
        "a dot at the end": ["file.", ["none", "FILE"]],
        "no extension": ["Makefile", ["none", "FILE"]],
        "no file": [undefined, ["none", "FILE"]],
      },
      (path) => [format.filesPreviewKind(path), format.fileBadge(path ?? "")],
    );
    table<{ exists: boolean; modified_at?: string }[], string | undefined>(
      {
        none: [[], undefined],
        "the newest, whatever the order": [[{ exists: true, modified_at: T("10:02:00") }, { exists: true, modified_at: T("10:03:00") }, { exists: true, modified_at: T("10:01:00") }], T("10:03:00")],
        "but a missing one or a date that cannot be read": [[{ exists: false, modified_at: T("10:09:00") }, { exists: true, modified_at: "?" }, { exists: true }, { exists: true, modified_at: T("10:01:00") }], T("10:01:00")],
      },
      format.newestWritten,
    );
  });

  it("the agent keeps up to date is named from its live folder, and dates its section", () => {
    table<string, string>({ live: ["impl/iter-1/live/progress.md", "live/progress.md"], nested: ["impl/live/x/live/a.md", "live/a.md"], elsewhere: ["notes/a.md", "notes/a.md"] }, liveDisplayPath);
    const update = (...dates: (string | null)[]) => newestUpdate(dates.map((updated_at) => ({ updated_at })) as never);
    table<(string | null)[], string | null>({ none: [[], null], "not one produced": [[null], null], newest: [[T("10:01:00"), T("10:04:00"), "?", T("10:02:00")], T("10:04:00")] }, (dates) => update(...dates));
  });

  it("chosen again under the same name replaces the first, in its place", () => {
    const file = (name: string, text: string) => ({ name, text }) as unknown as File;
    table<[File[], File[]], unknown>(
      {
        "new ones": [[[file("a", "1")], [file("b", "1"), file("c", "1")]], ["a1", "b1", "c1"]],
        "one again": [[[file("a", "1"), file("b", "1")], [file("a", "2"), file("a", "3")]], ["a3", "b1"]],
      },
      ([before, incoming]) => stageImportFiles(before, incoming).map((f) => f.name + (f as unknown as { text: string }).text),
    );
  });
});

it("a node status the panel does not attach a terminal to says what it waits for", () => {
  const node = (over: object) => ({ status: "completed", iter: 2, iterations: [], ...over }) as never;
  const all: NodeStatus[] = ["pending", "waiting", "completed", "skipped", "failed", "stopped", "stale", "interrupted", "running", "awaiting_user"];
  const said = Object.fromEntries(all.map((s) => [s, [status.terminalPlaceholder(node({ status: s })), status.terminalPlaceholder(node({ status: s, failure_reason: "why", skip_reason: "the else branch" })), status.terminalShown({ status: s, iter: 2 }, 2), status.terminalShown({ status: s, iter: 2 }, 1)]]));
  expect(said).toEqual({
    "pending": ["Not started yet", "Not started yet", false, false],
    "waiting": ["Waiting for a free session slot", "Waiting for a free session slot", false, true],
    "completed": ["Session ended.", "Session ended.", true, true],
    "skipped": ["Skipped: branch not taken", "Skipped: the else branch", true, true],
    "failed": ["Failed: unknown reason", "Failed: why", true, true],
    "stopped": ["Stopped: user stopped", "Stopped: why", true, true],
    "stale": ["Agent idle — outputs incomplete", "Agent idle — outputs incomplete", true, true],
    "interrupted": ["Interrupted: session died — reopen or retry", "Interrupted: why", true, true],
    "running": ["Connecting...", "Connecting...", true, true],
    "awaiting_user": ["Waiting for user interaction...", "Waiting for user interaction...", true, true],
  });
  table<[object, number], NodeStatus>(
    {
      "its row": [[{ iterations: [{ iter: 1, status: "failed" }, { iter: 2, status: "completed" }] }, 1], "failed"],
      "no row": [[{ status: "running" }, 2], "running"],
      "the current one, for a slot": [[{ status: "waiting", iterations: [{ iter: 2, status: "running" }] }, 2], "waiting"],
      "an older one meanwhile": [[{ status: "waiting", iterations: [{ iter: 1, status: "failed" }] }, 1], "failed"],
    },
    ([over, iter]) => status.iterationStatusOnShow(node(over), iter),
  );
  // When it started, for the terminal to see it start again (CORE-653).
  const first = { iter: 1, status: "completed", started_at: "11:40" };
  table<[object, number], string | null>(
    {
      "an older one": [[{ started_at: "11:49", iterations: [first, { iter: 2, status: "running", started_at: "11:49" }] }, 1], "11:40"],
      "the current one, whose row lacks it": [[{ started_at: "11:49", iterations: [first, { iter: 2, status: "running", started_at: null }] }, 2], "11:49"],
      "no row": [[{ started_at: "11:49", iterations: [] }, 2], null],
    },
    ([over, iter]) => status.iterationStartOnShow(node(over), iter),
  );
});

it("another browser at the terminal is told from any other refusal of the same number", () => {
  const refused = (status: number, body: object | null) => notPilotRefusal(new ApiError("no", { status, body }));
  expect([refused(409, { error: "not_pilot", pilot: { kind: "human", name: "alice" } }), refused(409, { error: "not_pilot" }), refused(409, { error: "no_session" }), refused(409, null), refused(500, { error: "not_pilot" }), notPilotRefusal(new Error("no"))]).toEqual([
    { pilot: { kind: "human", name: "alice" } },
    { pilot: null },
    null,
    null,
    null,
    null,
  ]);
});

it("▶ is for a node one may launch: skipped, or on demand and not started, on a Run that is not put away (ADR-0086)", () => {
  const kind = (runStatus: string | null, status: string, onDemand = false) => nodePlayKind({ runStatus, status, onDemand } as never);
  expect([kind("running", "skipped"), kind("completed", "pending", true), kind("running", "pending"), kind("running", "completed", true), kind("archived", "skipped"), kind("archived", "pending", true), kind(null, "skipped")]).toEqual(["retry", "start", null, null, null, null, null]);
});

it("files go in the session of the iteration at work alone, and the panel says why not elsewhere", () => {
  const why = (isArchived: boolean, selectedIter: number, status: string) => importBlockedReason({ isArchived, selectedIter, currentIter: 2, status: status as never })?.split(":")[0] ?? null;
  expect([why(true, 2, "running"), why(false, 1, "running"), why(false, 2, "completed"), why(false, 2, "running"), why(false, 2, "awaiting_user")]).toEqual([
    "This Run is archived",
    "Only the current iteration (iter 2) has a live session",
    "This node has no live session",
    null,
    null,
  ]);
});
