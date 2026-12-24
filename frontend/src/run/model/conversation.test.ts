import { describe, expect, it } from "vitest";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";
import {
  activityLead,
  formAnswer,
  liveFormAnswer,
  harnessNotice,
  promptMarkdown,
  activityState,
  conversationRefusal,
  needsTerminal,
  shownMode,
  threadItems,
  activityCount,
  activityDigest,
  hasUnanswered,
  type ThreadItem,
  type ToolEntry,
} from "./conversation";

const msg = (index: number, speaker: "prompt" | "agent", text: string): TranscriptEntry => ({ kind: "message", index, speaker, text });
const tool = (index: number, status: ToolEntry["status"] = "ok", name = "Bash"): ToolEntry => ({
  kind: "tool",
  index,
  name,
  summary: `step ${index}`,
  status,
});

describe("the thread of a Conversation", () => {
  it("folds the prompt into the brief, consecutive calls into one activity, and keeps the order", () => {
    const items = threadItems(
      [msg(0, "prompt", "# PDO Runtime Preamble"), tool(1), tool(2), msg(3, "agent", "Read it."), tool(4), msg(5, "prompt", "Go on")],
      true,
    );
    expect(items.map((i) => i.kind)).toEqual(["brief", "activity", "message", "activity", "message"]);
    expect(items[1]).toMatchObject({ kind: "activity", tools: [{ index: 1 }, { index: 2 }] });
    expect(items[2]).toMatchObject({ from: "agent", text: "Read it." });
    expect(items[4]).toMatchObject({ from: "human", text: "Go on" });
  });

  it("reads a runtime line as PDO's, without its prefix", () => {
    const items = threadItems([msg(0, "prompt", "brief"), msg(1, "prompt", "[pdo-runtime] your output is missing")], true);
    expect(items[1]).toEqual({ kind: "runtime", key: "m1", index: 1, text: "your output is missing" });
  });

  it("names no brief while the transcript's start is not loaded", () => {
    const items = threadItems([msg(40, "prompt", "a person's answer")], false);
    expect(items[0]).toMatchObject({ kind: "message", from: "human" });
  });

  it("reads a turn the harness wrote itself as a notice, never a person's", () => {
    const notification =
      "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n<summary>Background command \"sleep 5\" completed (exit code 0)</summary>\n</task-notification>\nRead the output file to retrieve the result: /tmp/x";
    const items = threadItems(
      [
        msg(0, "prompt", "brief"),
        msg(1, "prompt", notification),
        msg(2, "prompt", "<task-notification>\n<status>failed</status>\n</task-notification>"),
        msg(3, "prompt", "[Request interrupted by user]"),
        msg(4, "prompt", "a person typed this"),
      ],
      true,
    );
    expect(items.map((item) => item.kind)).toEqual(["brief", "notice", "notice", "notice", "message"]);
    expect(items[1]).toMatchObject({ text: 'Background command "sleep 5" completed (exit code 0)' });
    expect(items[2]).toMatchObject({ text: "A background task failed" });
    expect(items[3]).toMatchObject({ text: "Interrupted by the user" });
    expect(harnessNotice("<local-command-stdout>Total cost: $0.10</local-command-stdout>")).toBe("Total cost: $0.10");
    expect(harnessNotice("I wrote <task-notification> in the middle")).toBeNull();
  });

  it("reads a command of claude's bash mode as the person's line and its output as a notice, without tags", () => {
    const items = threadItems(
      [
        msg(0, "prompt", "Do it"),
        msg(1, "prompt", "<bash-input>pdo complete</bash-input>"),
        msg(2, "prompt", "<bash-stdout>Node w marked complete.</bash-stdout><bash-stderr></bash-stderr>"),
        msg(3, "prompt", "<bash-stdout></bash-stdout><bash-stderr>boom</bash-stderr>"),
        msg(4, "prompt", "<bash-stdout></bash-stdout><bash-stderr></bash-stderr>"),
      ],
      true,
    );
    expect(items.slice(1)).toMatchObject([
      { kind: "message", from: "human", text: "! pdo complete" },
      { kind: "notice", text: "Node w marked complete." },
      { kind: "notice", text: "boom" },
      { kind: "notice", text: "The command printed nothing" },
    ]);
  });

  it("gives the Transcript tab claude's bash mode as code blocks, without tags", () => {
    expect(promptMarkdown("<bash-input>pdo complete</bash-input>")).toBe("```sh\n! pdo complete\n```");
    expect(promptMarkdown("<bash-stdout>Node w marked complete.</bash-stdout><bash-stderr>warn</bash-stderr>")).toBe(
      "```text\nNode w marked complete.\nwarn\n```",
    );
    expect(promptMarkdown("<bash-stdout>a ``` b</bash-stdout><bash-stderr></bash-stderr>")).toBe("````text\na ``` b\n````");
    expect(promptMarkdown("<bash-stdout></bash-stdout><bash-stderr></bash-stderr>")).toBe("*The command printed nothing*");
    expect(promptMarkdown("Run <bash-input>x</bash-input> later")).toBe("Run <bash-input>x</bash-input> later");
  });

  it("spins an activity on its running step, names it, else the first", () => {
    expect(activityState([tool(1), tool(2, "pending")], true)).toBe("running");
    expect(activityState([tool(1, "error"), tool(2)], false)).toBe("error");
    expect(activityState([tool(1), tool(2)], false)).toBe("done");
    expect(activityLead([tool(1), tool(2, "pending"), tool(3)]).index).toBe(2);
    expect(activityLead([tool(1), tool(2)]).index).toBe(1);
  });

  it("reads a call an ended iteration never answered as unanswered, never as done; a failed one keeps its cross (CORE-662)", () => {
    expect(activityState([tool(1), tool(2, "pending")], false)).toBe("unanswered");
    expect(activityState([tool(1, "error"), tool(2, "pending")], false)).toBe("error");
    expect(hasUnanswered([tool(1, "error"), tool(2, "pending")], false)).toBe(true);
    expect(hasUnanswered([tool(1), tool(2, "pending")], true)).toBe(false);
    expect(hasUnanswered([tool(1, "error"), tool(2)], false)).toBe(false);
  });
});

describe("the panel's mode", () => {
  it("refuses the Conversation to a script node and to a harness PDO does not read, saying why", () => {
    expect(conversationRefusal(true, undefined)).toMatch(/script node/);
    expect(conversationRefusal(false, "opencode")).toMatch(/transcript of opencode/);
    expect(conversationRefusal(false, null)).toMatch(/No agent/);
    expect(conversationRefusal(false, undefined)).toBeNull();
  });

  it("shows Terminal when refused, else the panel's own switch, else the Actor's", () => {
    expect(shownMode("conversation", null, "why")).toBe("terminal");
    expect(shownMode("conversation", "terminal", null)).toBe("terminal");
    expect(shownMode("terminal", null, null)).toBe("terminal");
    expect(shownMode("conversation", null, null)).toBe("conversation");
  });
});

describe("a native question in the thread (CORE-366)", () => {
  const question = (index: number, status: ToolEntry["status"]): ToolEntry => ({
    ...tool(index, status, "AskUserQuestion"),
    question: { questions: [{ header: "", question: "Which?", multi_select: false, options: [{ label: "A", description: "" }] }] },
  });

  it("stands alone as its card, between the activities it splits", () => {
    const items = threadItems([tool(1), question(2, "ok"), tool(3)], false);
    expect(items.map((i) => i.kind)).toEqual(["activity", "question", "activity"]);
    expect(items[1]).toMatchObject({ kind: "question", key: "q2", index: 2 });
  });

  it("is its own answer, never « Open the terminal »", () => {
    const awaiting = { status: "awaiting_user" as const, iter: 2, awaiting: { cause: "declared", since: "" } };
    expect(needsTerminal(awaiting, 2, question(9, "pending"))).toBe(false);
  });
});

describe("Open the terminal", () => {
  const awaiting = (awaitingInfo: { cause: string; message?: string }) => ({
    status: "awaiting_user" as const,
    iter: 2,
    awaiting: { ...awaitingInfo, since: "2026-11-30T10:00:00Z" },
  });

  it("shows while the agent is blocked in a call: a dialog of the TUI", () => {
    expect(needsTerminal(awaiting({ cause: "declared", message: "Pick one" }), 2, tool(9, "pending"))).toBe(true);
  });

  it("shows for a wait that names no question the thread can read", () => {
    expect(needsTerminal(awaiting({ cause: "declared" }), 2, tool(9))).toBe(true);
    expect(needsTerminal(awaiting({ cause: "declared" }), 2, undefined)).toBe(true);
  });

  it("stays away when the question is readable, on another wait, another iteration, or a running node", () => {
    expect(needsTerminal(awaiting({ cause: "declared", message: "Which?" }), 2, tool(9))).toBe(false);
    expect(needsTerminal(awaiting({ cause: "declared" }), 2, msg(9, "agent", "Which one?"))).toBe(false);
    expect(needsTerminal(awaiting({ cause: "completion_not_released" }), 2, tool(9, "pending"))).toBe(false);
    expect(needsTerminal(awaiting({ cause: "declared" }), 1, undefined)).toBe(false);
    expect(needsTerminal({ status: "running", iter: 2 }, 2, tool(9, "pending"))).toBe(false);
  });
});

describe("formAnswer", () => {
  const msg = (from: "agent" | "human", text: string, i: number): ThreadItem => ({ kind: "message", key: `m${i}`, index: i, from, text });
  const act: ThreadItem = { kind: "activity", key: "a", index: 9, tools: [] };
  it("is the form reply that follows, tool rows aside", () => {
    const items = [msg("agent", "form", 0), act, msg("human", "Form reply: env: prod", 1)];
    expect(formAnswer(items, 0)).toBe("Form reply: env: prod");
  });
  it("is null before any reply, or when the agent speaks again first", () => {
    expect(formAnswer([msg("agent", "form", 0)], 0)).toBeNull();
    expect(formAnswer([msg("agent", "form", 0), msg("agent", "more", 1), msg("human", "Form reply: x", 2)], 0)).toBeNull();
  });
  it("ignores a person's other message", () => {
    expect(formAnswer([msg("agent", "form", 0), msg("human", "hello", 1)], 0)).toBeNull();
  });
});

describe("liveFormAnswer (CORE-482)", () => {
  const at = (from: "agent" | "human", text: string, i: number, time: string): ThreadItem => ({ kind: "message", key: `m${i}`, index: i, from, text, at: time });
  it("is the latest form reply sent since the artifact's write", () => {
    const items = [
      at("human", "Form reply: env: staging", 1, "2026-12-07T12:00:00Z"),
      at("human", "Form reply: env: prod", 2, "2026-12-07T12:05:00Z"),
    ];
    expect(liveFormAnswer(items, "2026-12-07T11:59:00Z")).toBe("Form reply: env: prod");
  });
  it("is null once the artifact is written again, or without a readable time", () => {
    const items = [at("human", "Form reply: env: prod", 1, "2026-12-07T12:00:00Z")];
    expect(liveFormAnswer(items, "2026-12-07T12:01:00Z")).toBeNull();
    expect(liveFormAnswer(items, null)).toBeNull();
  });
});

describe("an activity row in the Mode Chat (CORE-482)", () => {
  const call = (index: number, name: string, summary: string) =>
    ({ kind: "tool", index, name, summary, status: "ok" }) as Parameters<typeof activityDigest>[0][number];
  it("counts the calls and names each with its detail", () => {
    expect(activityCount(1)).toBe("1 action");
    expect(activityCount(3)).toBe("3 actions");
    expect(activityDigest([call(1, "Bash", "ls"), call(2, "Read", "README.md"), call(3, "TodoWrite", "")])).toBe(
      "Bash ls, Read README.md, TodoWrite",
    );
  });
  it("shortens an absolute path to what a reader recognises, the tooltip keeps it whole", () => {
    const calls = [
      call(1, "Write", "/tmp/shop/.pdo/runs/2026/worktree/.pdo/artifacts/planner/iter-1/live/architecture.md"),
      call(2, "Read", "/home/me/repo/src/app.ts"),
      call(3, "Bash", "cat /etc/hosts"),
      call(4, "Glob", "/home/me/repo/src"),
    ];
    expect(activityDigest(calls)).toBe("Write live/architecture.md, Read app.ts, Bash cat /etc/hosts, Glob /home/me/repo/src");
    expect(activityDigest(calls, true)).toContain("Read /home/me/repo/src/app.ts");
  });
  it("stamps a row with the time its entry was written", () => {
    const items = threadItems(
      [{ kind: "message", index: 4, speaker: "agent", text: "hi", at: "2026-12-07T12:00:00Z" }],
      false,
    );
    expect(items[0].at).toBe("2026-12-07T12:00:00Z");
  });
});
