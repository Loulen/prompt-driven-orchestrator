// The markdown of `make bench-gates PAIRS=…`: per diff, one row per kind of check,
// one column per ref (before / after the verification levels).

import { ROWS } from "./diffs.mjs";
import { formatDuration, mdRow } from "./table.mjs";

/** What the tightened plan no longer checks during a ticket, and where it is caught (the spec on verifying for less time). */
export const TRADE_OFF = [
  "What a ticket no longer checks, and where it is caught:",
  "- UNIT tests the touched crates alone, not their dependents: INTEGRATION adds them, once per ticket on its final SHA.",
  "- UNIT runs no `cargo check`, clippy, exported types check (`types-check`) nor doctests: INTEGRATION runs them, once per ticket.",
  "- UNIT runs `vitest related` on the touched front files, not the whole suite: FULL runs it whole.",
  "- An embedded Markdown file (CHANGELOG, docs) no longer runs the tests of the crate that embeds it at UNIT: the structural checks cover it, INTEGRATION runs that crate.",
  "- No E2E during a ticket (before, `make e2e` ran once per story too): FULL runs it, by the CI of the PR to `main`, before any merge to `main`.",
];

/** One cell: the duration, the outcome and the load when the check started; `-` when the ref has no such check. */
function cell(result) {
  if (!result) return "-";
  if (result.skipped) return `skipped: ${result.skipped}`;
  return `\`${result.command}\`: ${formatDuration(result.seconds)} (${result.outcome}, load ${result.load.toFixed(1)})`;
}

/** The time of a diff on a ref, the narrow check (with its failing pass) through the ticket check: the loop of an implementer and its tester. */
export function ticketSeconds(diff) {
  const rows = diff.measures.filter((m) => ["prior", "narrow", "ticket"].includes(m.row) && !m.skipped);
  return rows.length ? rows.reduce((sum, m) => sum + m.seconds, 0) : null;
}

/** The table of several diff benches (`{ ref, sha, diffs: [{ name, measures: [{ row, … }] }] }`). */
export function renderDiffTable(benches, machine) {
  const names = [...new Set(benches.flatMap((b) => b.diffs.map((d) => d.name)))];
  const head = ["Diff", "Check", ...benches.map((b) => `\`${b.ref}\` (${b.sha.slice(0, 8)})`)];
  const lines = [mdRow(head), mdRow(head.map(() => "---"))];
  for (const name of names) {
    const diffOf = (b) => b.diffs.find((d) => d.name === name);
    for (const row of ROWS) {
      const cells = benches.map((b) => diffOf(b)?.measures.find((m) => m.row === row.id));
      if (cells.every((c) => !c)) continue;
      lines.push(mdRow([name, row.label, ...cells.map(cell)]));
    }
    const totals = benches.map((b) => {
      const seconds = diffOf(b) ? ticketSeconds(diffOf(b)) : null;
      return seconds === null ? "-" : `**${formatDuration(seconds)}**`;
    });
    lines.push(mdRow([name, "**Implementer and tester** (narrow checks + once per ticket)", ...totals]));
  }
  const notes = [
    `Machine: ${machine.cpus} CPUs, ${machine.os}; no sccache (each ref has its own target/).`,
    ...benches.map(
      (b) =>
        `\`${b.ref}\` (${b.sha.slice(0, 8)}): ${b.startedAt} -> ${b.finishedAt}, warm-up ${formatDuration(b.warmUpSeconds)} (not counted), load ${b.loadStart.toFixed(1)} -> ${b.loadEnd.toFixed(1)}.`,
    ),
    "Each ref starts from the same warm-up (front deps, `cargo build --workspace --all-targets`, the test binaries); each diff is committed on the ref, the base of the diff.",
    "Rerun on the same SHA: `make gate` checks everything again; `make test` remembers a green SHA (target/make-test) and reruns nothing.",
    "Load: the 1-minute load average when the check started (other Runs compile on the same machine).",
  ];
  return `${lines.join("\n")}\n\n${notes.join("\n")}\n\n${TRADE_OFF.join("\n")}\n`;
}
