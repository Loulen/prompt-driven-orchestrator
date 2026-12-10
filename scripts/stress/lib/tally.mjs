// What `make stress` counts: the tests each nextest run saw fail, then how
// many of the runs each test failed in. No retry is configured: a `FLAKY` or
// `TRY n FAIL` line, which retries would print, is not counted.

const ANSI = /\u001b\[[0-9;]*[A-Za-z]/g;
// `FAIL [ 7.059s] ( 40/148) pdo-daemon::it a::b`, `LEAK-FAIL`, `TIMEOUT`, `SIGKILL`, `LEAK`…
const STATUS = /^\s*(FAIL|LEAK-FAIL|LEAK|TIMEOUT|SIG[A-Z]+)\s+\[[^\]]*\](?:\s+\(\s*\d+\/\d+\))?\s+(\S+\s+\S+)\s*$/;

/** `{ failed, leaked }`: the tests one run of nextest names as failed, and as leaking, once each. */
export function outcomes(output) {
  const failed = new Set();
  const leaked = new Set();
  for (const line of output.replace(ANSI, "").split("\n")) {
    const m = STATUS.exec(line);
    if (!m) continue;
    const [, status, test] = m;
    if (status.startsWith("LEAK")) leaked.add(test);
    if (status !== "LEAK") failed.add(test);
  }
  return { failed, leaked };
}

// `Summary [ 198.847s] 148 tests run: 147 passed, 1 failed, 1488 skipped`
const SUMMARY = /^\s*Summary\s+\[[^\]]*\]\s+(\d+)\s+tests?\s+run:/;

/** `{ run }`: how many tests the run's `Summary` line counts; `null` without one. */
export function summary(output) {
  for (const line of output.replace(ANSI, "").split("\n")) {
    const m = SUMMARY.exec(line);
    if (m) return { run: Number(m[1]) };
  }
  return null;
}

/**
 * The tests that failed or leaked in any of `runs` (the `outcomes` of each),
 * most failures first: `{ test, failed, leaked }`, counts out of `runs.length`.
 */
export function tally(runs) {
  const rows = new Map();
  const row = (test) => {
    if (!rows.has(test)) rows.set(test, { test, failed: 0, leaked: 0 });
    return rows.get(test);
  };
  for (const { failed, leaked } of runs) {
    for (const test of failed) row(test).failed += 1;
    for (const test of leaked) row(test).leaked += 1;
  }
  return [...rows.values()].sort((a, b) => b.failed - a.failed || b.leaked - a.leaked || a.test.localeCompare(b.test));
}

/** The table `make stress` prints. */
export function report(rows, runs) {
  if (!rows.length) return `No test failed or leaked in ${runs} run(s).`;
  return [
    `| failed | leaked | test |`,
    `|---|---|---|`,
    ...rows.map((r) => `| ${r.failed}/${runs} | ${r.leaked}/${runs} | ${r.test} |`),
  ].join("\n");
}
