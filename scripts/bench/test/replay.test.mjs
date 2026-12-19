// The replay of a Run: its iterations, the `make scoped` passes read from a
// transcript, the base of each diff, the table. Pure.

import assert from "node:assert/strict";
import { test } from "node:test";
import { checkPasses, diffArgs, iterationBase, iterations, renderReplay, replayCommit, testLine } from "../lib/replay.mjs";

const WT = "cd /home/u/worktree";
const OUT = "/tmp/claude-1000/session/tasks/b1.output";
const bash = (index, at, summary, output_bytes = 680) => ({ kind: "tool", index, name: "Bash", summary, status: "ok", output_bytes, at });
const notify = (index, at, command, tail = "completed (exit code 0)") => ({
  kind: "message",
  index,
  speaker: "prompt",
  at,
  text: `<task-notification> <task-id>b1</task-id> <output-file>${OUT}</output-file> <status>completed</status> <summary>Background command "${command}" ${tail}</summary> </task-notification>`,
});

test("a background pass: from the call that launched it to its notification, its exit code read", () => {
  const entries = [
    bash(1, "2026-12-07T16:26:05Z", `${WT}; git add -A ':!.pdo/arti…`),
    bash(2, "2026-12-07T16:30:00Z", `${WT}; git add -A &amp;&amp; git statu…`),
    notify(3, "2026-12-07T17:12:56Z", `${WT}; git add -A ':!.pdo/artifacts' &amp;&amp; make scoped &gt; /tmp/s.log 2&gt;&amp;1`, "failed (exit code 2)"),
  ];
  const [pass, ...rest] = checkPasses(entries);
  assert.equal(rest.length, 0);
  assert.equal(pass.start, "2026-12-07T16:26:05Z");
  assert.equal(pass.seconds, 46 * 60 + 51);
  assert.equal(pass.status, "exit 2");
  assert.match(pass.command, /&& make scoped > \/tmp\/s.log/);
});

test("of two calls with the same first line, the one whose output can quote the output file launched it", () => {
  const heredoc = `${WT}; python3 - <<'EOF'`;
  const entries = [
    bash(63, "2026-12-07T20:38:02Z", heredoc, 878),
    bash(74, "2026-12-07T20:41:50Z", heredoc, 31),
    notify(77, "2026-12-07T21:14:51Z", `${heredoc}\nprint(1)\nEOF\nmake scoped BASE=HEAD 2&gt;&amp;1 | tail -40`),
  ];
  assert.deepEqual(checkPasses(entries).map((p) => p.start), ["2026-12-07T20:38:02Z"]);
});

test("a launch never notified, stopped by TaskStop while the same command reruns, ends at the stop", () => {
  const call = `${WT}; cargo fmt --all; make s…`;
  const entries = [
    bash(38, "2026-12-07T19:31:09Z", call),
    bash(54, "2026-12-07T19:52:14Z", call),
    { kind: "tool", index: 55, name: "TaskStop", summary: "bkc3vkoqh", at: "2026-12-07T19:52:16Z" },
    notify(65, "2026-12-07T20:18:32Z", `${WT}; cargo fmt --all; make scoped BASE=HEAD &gt; /tmp/s3.log`),
  ];
  const passes = checkPasses(entries);
  assert.deepEqual(passes.map((p) => [p.start, p.end, p.status]), [
    ["2026-12-07T19:31:09Z", "2026-12-07T19:52:16Z", "stopped"],
    ["2026-12-07T19:52:14Z", "2026-12-07T20:18:32Z", "exit 0"],
  ]);
});

test("a dry run, another command or a foreground call is no pass", () => {
  const entries = [
    bash(40, "2026-12-07T18:41:34Z", `${WT}; make scoped BASE=HEAD DRY_RUN=1`),
    notify(41, "2026-12-07T18:42:00Z", `${WT}; make scoped BASE=HEAD DRY_RUN=1`),
    bash(42, "2026-12-07T18:43:00Z", `${WT}; cargo nextest run -p x`),
    notify(43, "2026-12-07T18:50:00Z", `${WT}; cargo nextest run -p x`),
  ];
  assert.deepEqual(checkPasses(entries), []);
});

test("the iterations of the node with the most of them, in order", () => {
  const ref = (node, iter, kind, sha) => ({ id: `node:${node}:${iter}:${kind}`, kind, node_id: node, iter, sha });
  const refs = [
    { id: "fork", kind: "fork", sha: "f0" },
    ref("impl", 2, "before", "a1"),
    ref("impl", 2, "after", "a2"),
    ref("impl", 1, "before", "f0"),
    ref("impl", 1, "after", "a1"),
    ref("test", 1, "before", "a2"),
    ref("test", 1, "after", "a3"),
  ];
  assert.deepEqual(iterations(refs), [
    { node: "impl", iter: 1, before: "f0", after: "a1" },
    { node: "impl", iter: 2, before: "a1", after: "a2" },
  ]);
  assert.equal(iterations(refs, "test")[0].after, "a3");
});

test("an iteration that merged its integration branch is compared with it; otherwise with its start", () => {
  assert.equal(iterationBase({ before: "b", merges: [] }), "b");
  assert.equal(iterationBase({ before: "b", merges: [{ sha: "m2", secondParent: "i2" }, { sha: "m1", secondParent: "i1" }] }), "i2");
});

test("the commands: the diff without the overlay, a commit that passes the contract rule, UNIT from scratch", () => {
  assert.deepEqual(diffArgs("a", "b").slice(-3), [".", ":(exclude)scripts/gates", ":(exclude)scripts/release/lib/contract.mjs"]);
  assert.match(replayCommit("it's 1"), /-m 'its 1' -m 'Contract: unchanged \(/);
  assert.equal(testLine("UNIT", "o1"), "SCOPE=UNIT BASE=o1 FRESH=1 node scripts/gates/test.mjs");
});

test("the table: then and now per iteration, the total, INTEGRATION once per ticket", () => {
  const p = (seconds, status = "exit 0") => ({ seconds, status });
  const md = renderReplay({
    runId: "r1",
    rows: [
      { iter: 1, passes: [p(2700), p(1800)], unit: { seconds: 300, outcome: "ok" } },
      { iter: 2, passes: [p(1200, "stopped")], unit: { seconds: 120, outcome: "ok" } },
    ],
    integration: { seconds: 900, outcome: "ok" },
    machine: { cpus: 4, os: "Linux" },
  });
  assert.match(md, /\| 1 \| 2: 45 min 00 s, 30 min 00 s \| 1 h 15 min \| 5 min 00 s \(ok\) \| 10 min 00 s \|/);
  assert.match(md, /\| 2 \| 1 \(1 stopped\): 20 min 00 s \| 20 min 00 s \| 2 min 00 s \(ok\) \| 2 min 00 s \|/);
  assert.match(md, /\| \*\*Total\*\* \| 3 \| \*\*1 h 35 min\*\* \| \*\*7 min 00 s\*\* \| \*\*12 min 00 s\*\* \|/);
  assert.match(md, /INTEGRATION`? 15 min 00 s \(ok\)\. Now, implementer and tester: 22 min 00 s against 1 h 35 min then\./);
});

test("read only (DRY_RUN=1): the time then, nothing now", () => {
  const md = renderReplay({ runId: "r1", rows: [{ iter: 1, passes: [{ seconds: 60, status: "exit 0" }] }], integration: null, machine: { cpus: 4, os: "Linux" } });
  assert.match(md, /\| \*\*Total\*\* \| 1 \| \*\*1 min 00 s\*\* \| - \| - \|/);
  assert.match(md, /not measured/);
});

test("a foreground call never notified is no stopped pass, even with a TaskStop after it", () => {
  const call = `${WT}; make scoped BASE=HEAD > /tmp/s.log`;
  const entries = [
    bash(10, "2026-12-07T19:00:00Z", call, 12),
    { kind: "tool", index: 11, name: "TaskStop", summary: "other", at: "2026-12-07T19:30:00Z" },
    bash(12, "2026-12-07T19:31:00Z", call),
    notify(13, "2026-12-07T19:50:00Z", call),
  ];
  assert.deepEqual(checkPasses(entries).map((p) => p.status), ["exit 0"]);
});

test("an iteration skipped now (full disk) is said, and left out of the totals now", () => {
  const md = renderReplay({
    runId: "r1",
    rows: [
      { iter: 1, passes: [{ seconds: 600, status: "exit 0" }], unit: { seconds: 60, outcome: "ok" } },
      { iter: 2, passes: [{ seconds: 600, status: "exit 0" }], unit: { skipped: "3 GB free, 10 needed" } },
    ],
    integration: { skipped: "3 GB free, 10 needed" },
    machine: { cpus: 4, os: "Linux" },
  });
  assert.match(md, /\| 2 \| 1: 10 min 00 s \| 10 min 00 s \| skipped: 3 GB free, 10 needed \| - \|/);
  assert.match(md, /\| \*\*Total\*\* \| 2 \| \*\*20 min 00 s\*\* \| \*\*1 min 00 s\*\* \| \*\*1 min 00 s\*\* \|/);
  assert.match(md, /Iteration\(s\) 2 not measured now/);
  assert.match(md, /INTEGRATION on the final SHA: skipped: 3 GB free/);
});
