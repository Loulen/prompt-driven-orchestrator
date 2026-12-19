import assert from "node:assert/strict";
import { test } from "node:test";
import { errorLine, failureLines, runSteps, shellExec, verdictLine } from "../lib/run.mjs";

const fakeExec = (results) => async (step) => ({ code: results[step.name]?.code ?? 0, output: results[step.name]?.output ?? "" });

test("the first failed step stops the run; the table gives each step's duration, the rest not run", async () => {
  const lines = [];
  const steps = [
    { name: "typecheck", command: "pnpm run typecheck", reason: "r" },
    { name: "nextest", command: "cargo nextest run", reason: "r" },
    { name: "clippy", command: "cargo clippy", reason: "r" },
  ];
  const ran = [];
  let t = 0;
  const exec = async (step) => {
    ran.push(step.name);
    return fakeExec({ typecheck: { code: 2, output: "src/a.ts(1,1): error TS2322: nope\nerror: tsc failed\n" } })(step);
  };
  const code = await runSteps(steps, { exec, log: (l) => lines.push(l), now: () => (t += 1000) });
  assert.equal(code, 1);
  assert.deepEqual(ran, ["typecheck"]);
  const table = lines.slice(lines.indexOf("\n==> Steps"));
  assert.match(table[1], /^ {4}FAILED {2}\s+1\.0 s {2}typecheck$/);
  assert.match(table[2], /^ {4}not run\s+- {2}nextest$/);
  assert.match(table[3], /^ {4}not run\s+- {2}clippy$/);
  const summary = lines.slice(lines.findIndex((l) => /^stopped at the first failure, 1 of 3 steps run/.test(l))).join("\n");
  assert.match(summary, /2 not run/);
  assert.match(summary, /FAILED typecheck \(exit 2\)/);
  assert.match(summary, /error: tsc failed/);
  assert.equal(lines.at(-1), "GATE: FAILED typecheck");
});

test("a step lists all of its own failures: nextest's lines are all kept", async () => {
  const lines = [];
  const output = "        FAIL [   0.010s] pdo-kernel a\n        FAIL [   0.020s] pdo-kernel b\n";
  const code = await runSteps([{ name: "nextest", command: "cargo nextest run --no-fail-fast" }], {
    exec: fakeExec({ nextest: { code: 100, output } }),
    log: (l) => lines.push(l),
    now: () => 0,
  });
  assert.equal(code, 1);
  assert.ok(lines.some((l) => /pdo-kernel a/.test(l)) && lines.some((l) => /pdo-kernel b/.test(l)));
});

test("every step is announced with its command and reason, then timed", async () => {
  const lines = [];
  let t = 0;
  const now = () => (t += 1500);
  const code = await runSteps([{ name: "lint", command: "pnpm run lint", reason: "frontend changed" }], {
    exec: fakeExec({}),
    log: (l) => lines.push(l),
    now,
  });
  assert.equal(code, 0);
  assert.ok(lines.some((l) => l.includes("[1/1] lint") && l.includes("pnpm run lint")));
  assert.ok(lines.some((l) => l.includes("frontend changed")));
  assert.ok(lines.some((l) => /ok lint in 1\.5 s/.test(l)));
  assert.ok(lines.some((l) => /^all 1 steps passed/.test(l)));
  assert.equal(lines.at(-1), "GATE: OK");
});

test("the verdict line: OK when nothing failed, else the failed step names once each, in run order", () => {
  assert.equal(verdictLine([]), "GATE: OK");
  assert.equal(verdictLine(["nextest", "clippy"]), "GATE: FAILED nextest, clippy");
  assert.equal(verdictLine(["nextest", "nextest", "vitest"]), "GATE: FAILED nextest, vitest");
});

test("the failure lines of the usual tools, colours stripped, capped; the tail otherwise", () => {
  const nextest = "\u001b[31m        FAIL\u001b[0m [   0.01s] pdo-run tests::a\n  PASS b\nerror: test run failed\n";
  assert.deepEqual(failureLines(nextest), ["        FAIL [   0.01s] pdo-run tests::a", "error: test run failed"]);
  const rustc = "warning: unused\nerror[E0308]: mismatched types\n --> src/a.rs:1:1\n";
  assert.deepEqual(failureLines(rustc), ["error[E0308]: mismatched types"]);
  const vitest = " × breaks 3ms\n ✓ ok\n";
  assert.deepEqual(failureLines(vitest), [" × breaks 3ms"]);
  const node = "not ok 2 - a test\n# fail 1\n";
  assert.deepEqual(failureLines(node), ["not ok 2 - a test"]);
  const silent = Array.from({ length: 20 }, (_, i) => `line ${i}`).join("\n");
  assert.deepEqual(failureLines(silent), ["line 15", "line 16", "line 17", "line 18", "line 19"]);
  const many = Array.from({ length: 50 }, (_, i) => `FAIL t${i}`).join("\n");
  assert.equal(failureLines(many).length, 21);
  assert.match(failureLines(many).at(-1), /\+30 more/);
});

test("the error line keeps only the first line of the message, so it stays one line", () => {
  assert.equal(errorLine("Command failed: git merge-base HEAD x\nfatal: bad ref\n"), "GATE: ERROR Command failed: git merge-base HEAD x");
});

test("shellExec hands its env to the step", async () => {
  const { code, output } = await shellExec(process.cwd(), { ...process.env, FOO: "bar" })({ command: "printf %s \"$FOO\"" });
  assert.equal(code, 0);
  assert.equal(output, "bar");
});

test("the steps the memory spares are listed as skipped; each step that ran is reported", async () => {
  const lines = [];
  const heard = [];
  const code = await runSteps([{ name: "nextest", command: "cargo nextest run -p a" }], {
    exec: fakeExec({}),
    log: (l) => lines.push(l),
    now: () => 0,
    skipped: [{ name: "fmt" }],
    onResult: (step, c) => heard.push([step.name, c]),
  });
  assert.equal(code, 0);
  assert.deepEqual(heard, [["nextest", 0]]);
  assert.ok(lines.some((l) => /^ {4}skipped\s+- {2}fmt \(green on the last pass, untouched since\)$/.test(l)));
  assert.ok(lines.some((l) => /^all 1 steps passed in .*, 1 skipped/.test(l)));
});

test("every step spared: the run says there is nothing to rerun, and is green", async () => {
  const lines = [];
  const code = await runSteps([], { exec: fakeExec({}), log: (l) => lines.push(l), now: () => 0, skipped: [{ name: "fmt" }, { name: "tidy" }] });
  assert.equal(code, 0);
  assert.ok(lines.includes("nothing to rerun: the 2 steps were green on the last pass, untouched since"));
  assert.equal(lines.at(-1), "GATE: OK");
});
