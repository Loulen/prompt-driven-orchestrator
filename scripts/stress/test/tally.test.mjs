import { test } from "node:test";
import assert from "node:assert/strict";
import { outcomes, report, summary, tally } from "../lib/tally.mjs";

const RUN = `
        PASS [   2.001s] (  1/148) pdo-daemon::it a::passes
        FAIL [   7.059s] ( 40/148) pdo-daemon::it a::fails
   LEAK-FAIL [  13.200s] ( 41/148) pdo-daemon::it a::fails_and_leaks
        LEAK [   1.000s] ( 42/148) pdo-runner adapters::leaks
     TIMEOUT [ 120.000s] ( 43/148) pdo-daemon::it a::hangs
     SIGSEGV [   0.500s] ( 44/148) pdo-daemon::it a::crashes
------------
     Summary [ 198.847s] 148 tests run: 143 passed, 5 failed
        FAIL [   7.059s] ( 40/148) pdo-daemon::it a::fails
`;

test("one run: each failed test once, the leaks apart", () => {
  const { failed, leaked } = outcomes(RUN);
  assert.deepEqual(
    [...failed].sort(),
    ["pdo-daemon::it a::crashes", "pdo-daemon::it a::fails", "pdo-daemon::it a::fails_and_leaks", "pdo-daemon::it a::hangs"],
  );
  assert.deepEqual([...leaked].sort(), ["pdo-daemon::it a::fails_and_leaks", "pdo-runner adapters::leaks"]);
});

test("colours are no obstacle", () => {
  const { failed } = outcomes("\u001b[31;1m        FAIL\u001b[0m [   1.000s] (  1/2) pdo-daemon::it a::b\n");
  assert.deepEqual([...failed], ["pdo-daemon::it a::b"]);
});

test("several runs: counted per test, the most failing first", () => {
  const runs = [
    outcomes("        FAIL [ 1.0s] (1/2) k::it a::x\n        FAIL [ 1.0s] (2/2) k::it a::y\n"),
    outcomes("        FAIL [ 1.0s] (1/2) k::it a::y\n"),
    outcomes(""),
  ];
  const rows = tally(runs);
  assert.deepEqual(rows, [
    { test: "k::it a::y", failed: 2, leaked: 0 },
    { test: "k::it a::x", failed: 1, leaked: 0 },
  ]);
  assert.match(report(rows, 3), /\| 2\/3 \| 0\/3 \| k::it a::y \|/);
  assert.equal(report([], 3), "No test failed or leaked in 3 run(s).");
});

test("the Summary line says how many tests ran; none without it", () => {
  assert.deepEqual(summary(RUN), { run: 148 });
  assert.deepEqual(summary("     Summary [   0.010s] 1 test run: 1 passed, 3 skipped\n"), { run: 1 });
  assert.equal(summary("error: no tests to run\n"), null);
});
