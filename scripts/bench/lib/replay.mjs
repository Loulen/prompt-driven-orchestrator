// `make bench-replay RUN=<id>`: a real Run's implementer iterations, the time its
// `make scoped` passes took then (read from the node's transcript) against one UNIT
// pass now on the same diff, then INTEGRATION once on the ticket's final SHA. Pure:
// bench-replay.mjs reads the daemon and runs the checks.

import { formatDuration, mdRow } from "./table.mjs";

/** The new `make test` laid over an older commit (its plan, its contract check). */
export const OVERLAY = ["scripts/gates", "scripts/release/lib/contract.mjs"];

/**
 * The implementer iterations of a Run, from its refs (`GET /runs/<id>/refs`):
 * `[{ node, iter, before, after }]`, by iteration. `node`: the node id to keep;
 * else the node with the most iterations.
 */
export function iterations(refs, node) {
  const byKey = new Map();
  for (const r of refs) {
    if (!r.node_id || !["before", "after"].includes(r.kind)) continue;
    const key = `${r.node_id}:${r.iter}`;
    byKey.set(key, { ...(byKey.get(key) ?? { node: r.node_id, iter: r.iter }), [r.kind]: r.sha });
  }
  const all = [...byKey.values()].filter((i) => i.before && i.after);
  const counts = new Map();
  for (const i of all) counts.set(i.node, (counts.get(i.node) ?? 0) + 1);
  const chosen = node ?? [...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];
  return all.filter((i) => i.node === chosen).sort((a, b) => a.iter - b.iter);
}

const unescape = (s) => s.replace(/&gt;/g, ">").replace(/&lt;/g, "<").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
const NOTIFICATION = /<summary>Background command "([\s\S]*)" (completed|failed|was stopped)(?: \(exit code (\d+)\))?[^<]*<\/summary>/;
const OUTPUT_FILE = /<output-file>([^<]*)<\/output-file>/;
const isCheck = (command, pattern) => pattern.test(command) && !/DRY_RUN=1/.test(command);
// A tool call's summary: its first line, cut with « … » past a length.
const prefixOf = (summary) => summary.split("\n")[0].replace(/…$/, "");
// A background launch answers with the path of its output file: a shorter output is a foreground call.
const quotes = (launch, outputFile) => (launch.output_bytes ?? Infinity) >= outputFile.length;
const seconds = (from, to) => (Date.parse(to) - Date.parse(from)) / 1000;

/**
 * The passes of a check (`pattern`, `make scoped` by default) in one node's
 * transcript entries: `[{ start, end, seconds, status, command }]`. A background pass
 * starts at the Bash call whose summary begins its command and whose output can
 * quote its output file, and ends at its notification (`exit N`); a launch of the same command never notified, then
 * stopped by a `TaskStop`, ends there (`stopped`). Foreground calls and dry runs are
 * not passes.
 */
export function checkPasses(entries, pattern = /make scoped/) {
  const done = [];
  for (const e of entries) {
    if (e.kind !== "message" || !e.text?.includes("<task-notification>")) continue;
    const m = NOTIFICATION.exec(e.text);
    if (!m) continue;
    const command = unescape(m[1]);
    const outputFile = OUTPUT_FILE.exec(e.text)?.[1] ?? "";
    if (isCheck(command, pattern)) done.push({ at: e.at, index: e.index, command, outputFile, status: m[3] !== undefined ? `exit ${m[3]}` : m[2] });
  }
  const launches = entries.filter((e) => e.kind === "tool" && e.name === "Bash" && e.summary);
  const used = new Set();
  const passes = [];
  for (const d of done) {
    const launch = launches
      .filter((l) => l.index < d.index && !used.has(l.index) && d.command.startsWith(prefixOf(l.summary)) && quotes(l, d.outputFile))
      .at(-1);
    if (!launch) continue;
    used.add(launch.index);
    passes.push({ start: launch.at, end: d.at, seconds: seconds(launch.at, d.at), status: d.status, command: d.command });
  }
  const stops = entries.filter((e) => e.kind === "tool" && e.name === "TaskStop");
  const usedStops = new Set();
  for (const l of launches) {
    if (used.has(l.index) || !done.some((d) => d.command.startsWith(prefixOf(l.summary)) && quotes(l, d.outputFile))) continue;
    const stop = stops.find((s) => s.index > l.index && !usedStops.has(s.index));
    if (!stop) continue;
    usedStops.add(stop.index);
    passes.push({ start: l.at, end: stop.at, seconds: seconds(l.at, stop.at), status: "stopped", command: prefixOf(l.summary) });
  }
  return passes.sort((a, b) => Date.parse(a.start) - Date.parse(b.start));
}

/**
 * The base of an iteration's diff: what its passes compared against. An iteration
 * that merged its integration branch checked the diff since that branch (the newest
 * merge's second parent, `merges` newest first); otherwise since its start.
 */
export const iterationBase = ({ before, merges }) => merges[0]?.secondParent ?? before;

/** Commits what is staged; a contract change passes the rule this Run predates (scripts/gates/contract.mjs). */
export const replayCommit = (message) =>
  `git add -A && git -c user.name=bench-replay -c user.email=bench-replay@localhost commit -q --no-verify --allow-empty -m '${message.replace(/'/g, "")}' -m 'Contract: unchanged (bench replay: the rule postdates this Run)'`;

/** The diff of an iteration, without the overlaid files. */
export const diffArgs = (from, to) => ["diff", "--binary", from, to, "--", ".", ...OVERLAY.map((p) => `:(exclude)${p}`)];

/** `make test` run straight on an older commit, whose Makefile has no levels. */
export const testLine = (level, base) => `SCOPE=${level} BASE=${base} FRESH=1 node scripts/gates/test.mjs`;

// A check skipped (a full disk) counts for nothing: its cell says so, the totals leave it out.
const ran = (m) => m && !m.skipped;
const cellNow = (m) => (!m ? "-" : m.skipped ? `skipped: ${m.skipped}` : `${formatDuration(m.seconds)} (${m.outcome})`);

/**
 * The replay table: one row per iteration (passes then, their time, one UNIT pass now,
 * the same number of complete UNIT passes as an upper bound), a total, then
 * INTEGRATION once per ticket. `rows`: `[{ iter, passes, unit }]`; `integration`: a measure or null.
 */
export function renderReplay({ runId, rows, integration, machine }) {
  const head = ["Iteration", "`make scoped` passes then", "Time then", "UNIT now, one pass", "UNIT now, as many passes (upper bound)"];
  const lines = [mdRow(head), mdRow(head.map(() => "---"))];
  let then = 0;
  let now = 0;
  let bound = 0;
  for (const r of rows) {
    const t = r.passes.reduce((s, p) => s + p.seconds, 0);
    const stopped = r.passes.filter((p) => p.status === "stopped").length;
    then += t;
    now += ran(r.unit) ? r.unit.seconds : 0;
    bound += ran(r.unit) ? r.unit.seconds * r.passes.length : 0;
    const count = `${r.passes.length}${stopped ? ` (${stopped} stopped)` : ""}: ${r.passes.map((p) => formatDuration(p.seconds)).join(", ")}`;
    lines.push(mdRow([r.iter, count, formatDuration(t), cellNow(r.unit), ran(r.unit) ? formatDuration(r.unit.seconds * r.passes.length) : "-"]));
  }
  const passCount = rows.reduce((s, r) => s + r.passes.length, 0);
  const measured = rows.some((r) => ran(r.unit));
  const skipped = rows.filter((r) => r.unit?.skipped).map((r) => r.iter);
  const total = (s) => (measured ? `**${formatDuration(s)}**` : "-");
  lines.push(mdRow(["**Total**", `${passCount}`, `**${formatDuration(then)}**`, total(now), total(bound)]));
  const notes = [
    `Run \`${runId}\`. Then: each pass from its launch to its notification (or its stop), read from the implementer's transcript.`,
    "Now: in a throwaway worktree warmed up once, each iteration's diff (since its start, or since the integration branch it merged) committed over the new `make test`, then `make test SCOPE=UNIT FRESH=1`. The intermediate states of the passes were never committed: one complete pass per iteration is measured; the reruns cost less (incremental UNIT, see the one-line fix).",
    ...(skipped.length ? [`Iteration(s) ${skipped.join(", ")} not measured now (skipped), left out of the totals now.`] : []),
    ran(integration)
      ? `Once per ticket, on the final SHA (the tester): \`make test SCOPE=INTEGRATION\` ${cellNow(integration)}. Now, implementer and tester: ${formatDuration(now + integration.seconds)} against ${formatDuration(then)} then.`
      : `INTEGRATION on the final SHA: ${integration?.skipped ? `skipped: ${integration.skipped}` : "not measured"}.`,
    `Machine: ${machine.cpus} CPUs, ${machine.os}.`,
  ];
  return `${lines.join("\n")}\n\n${notes.join("\n")}\n`;
}
