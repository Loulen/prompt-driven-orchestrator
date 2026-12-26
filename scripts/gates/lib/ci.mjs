// FULL's steps come from the CI the repository declares (.github/workflows/ci.yml),
// read rather than copied: a step added to the CI is in `make test SCOPE=FULL` the next
// time it runs. Pure.

import { VITEST, nodeTests } from "./commands.mjs";

const JOB = /^ {2}([\w-]+):\s*$/;
// `- run: x`, or `run: x` under a `- name:` (any key of a step can come first).
const RUN = /^\s*(?:- )?run:\s*(.*)$/;
// What changes how or whether a step runs: FULL cannot replay it with a plain `bash -c`.
const UNREPLAYABLE = /^\s+(working-directory|shell|if|continue-on-error|timeout-minutes):/;
const STEP = /^\s*- /;
const ENV_KEY = /^(\s+)(?:- )?env:\s*$/;
const ENV_ENTRY = /^\s+([A-Za-z_][A-Za-z0-9_]*):\s*(.*?)\s*$/;

const unquote = (value) => value.replace(/^"(.*)"$/, "$1").replace(/^'(.*)'$/, "$1");
const quoted = (value) => (/^[\w./:-]*$/.test(value) ? value : `'${value.replace(/'/g, "'\\''")}'`);

/**
 * The `run:` commands of the workflow `text`, `{ job, command }`, in file order. A step's
 * `env:` mapping of plain values becomes an `export NAME=value; ` prefix. Refuses what a plain
 * `bash -c` from the repository root would not replay: a multi-line `run:`, a step's
 * `working-directory:`, `shell:`, `if:`, `continue-on-error:` or `timeout-minutes:` (an
 * action, `uses:`, may set them: it is never replayed), an
 * `env:` value from an expression, a job's `defaults:` or `env:`.
 */
export function ciRunSteps(text) {
  const steps = [];
  let job = null;
  let inSteps = false;
  let current = null; // { env: [], run: null, refused: null } of the step being read
  let envIndent = null; // the indentation of the open `env:` of the current step
  const flush = () => {
    if (current?.run !== null && current?.run !== undefined) {
      if (current.refused) throw new Error(`job ${current.job}: a step sets ${current.refused}, which FULL does not replay`);
      const prefix = current.env.map(([k, v]) => `export ${k}=${quoted(v)}; `).join("");
      steps.push({ job: current.job, command: `${prefix}${current.run}` });
    }
    current = null;
    envIndent = null;
  };
  for (const line of text.split("\n")) {
    const header = JOB.exec(line);
    if (header) {
      flush();
      job = header[1];
      inSteps = false;
      continue;
    }
    if (job === null) continue;
    const jobKey = /^ {4}(defaults|env):\s*$/.exec(line);
    if (jobKey) throw new Error(`job ${job}: a job-level \`${jobKey[1]}:\` is not replayed by FULL`);
    if (/^ {4}steps:\s*$/.test(line)) {
      inSteps = true;
      continue;
    }
    if (!inSteps || !line.trim() || /^\s*#/.test(line)) continue;
    if (envIndent !== null) {
      const indent = /^\s*/.exec(line)[0].length;
      if (indent > envIndent && !STEP.test(line)) {
        const entry = ENV_ENTRY.exec(line);
        const value = entry && unquote(entry[2]);
        if (!entry || /\$\{\{/.test(value)) throw new Error(`job ${job}: the env entry \`${line.trim()}\` is not replayed by FULL`);
        current.env.push([entry[1], value]);
        continue;
      }
      envIndent = null;
    }
    if (STEP.test(line)) {
      flush();
      current = { job, env: [], run: null, refused: null };
    }
    if (!current) continue;
    const env = ENV_KEY.exec(line);
    if (env) {
      envIndent = env[1].length + (STEP.test(line) ? 2 : 0);
      continue;
    }
    const run = RUN.exec(line);
    if (run) {
      const command = run[1].trim();
      if (/^[|>]/.test(command)) throw new Error(`job ${job}: a multi-line \`run:\` is not replayed by FULL`);
      current.run = command;
    } else if (UNREPLAYABLE.test(line.replace(/^(\s*)- /, "$1  "))) {
      // Refused once the step turns out to run a command: FULL replays no action.
      current.refused ??= line.trim().replace(/^- /, "").split(":")[0];
    }
  }
  flush();
  return steps;
}

// The cost rank of a step, cheapest first; a step no rule knows runs after the
// compilations and before the E2E (`UNKNOWN`). FULL stops at the first failure.
const UNKNOWN = 90;
const RANKS = [
  [/^cargo fmt\b/, 0],
  [/pnpm install\b/, 10],
  [/pnpm run typecheck\b/, 20],
  [/pnpm run lint\b/, 21],
  [/^node .*--test\b/, 30],
  [/pnpm test\b/, 40],
  [/^cargo check\b/, 50],
  [/^cargo clippy\b/, 51],
  [/types-check\b/, 52],
  [/^cargo build (?:-p [\w-]+|--workspace) --examples\b/, 60],
  [/^cargo nextest run\b/, 61],
  [/^cargo test .*--doc\b/, 62],
  [/pnpm run build\b/, 70],
  [/^bash tests\/smoke\.sh\b/, 71],
  [/playwright install\b/, 95],
  [/^cargo build\b/, 96],
  [/pnpm run e2e\b/, 99],
];
const rank = (command) => {
  const bare = command.replace(/^(?:export [A-Za-z_]\w*=\S+; )+/, "");
  return RANKS.find(([re]) => re.test(bare))?.[1] ?? UNKNOWN;
};

const EXTRA = [
  // Not in the CI: the node tests of the scripts. Vitest is a step of the CI's frontend job.
  { name: "scripts tests", command: nodeTests("scripts/*/test/*.test.mjs") },
  { name: "vitest", command: VITEST },
];

// The CI runs a long suite in shards, one runner each (`--partition hash:${{ matrix.shard }}/4`,
// `--shard=${{ matrix.shard }}/4`): FULL drops the shard and runs the whole suite once.
const SHARD = / --(?:partition|shard)[= ]\S*\$\{\{ matrix\.\w+ \}\}\S*/g;
// The Rust jobs of the CI compile without the UI, their runners having no `node_modules`.
// FULL installs them, and its smoke step checks the UI of the binary these steps build.
const RUST_WITHOUT_UI = /^export PDO_SKIP_FRONTEND_BUILD=1; (?=cargo )/;

/** `command` as FULL replays it from a checkout. Refuses an expression it cannot resolve. */
function replay({ job, command }) {
  let replayed = command.replace(SHARD, "").replace(RUST_WITHOUT_UI, "");
  if (replayed.includes("${{")) throw new Error(`job ${job}: the expression in \`${command}\` is not replayed by FULL`);
  if (/^cargo nextest run\b/.test(replayed) && !/--no-fail-fast/.test(replayed)) replayed += " --no-fail-fast";
  return replayed.replace(/(playwright install) --with-deps\b/, "$1");
}

/**
 * FULL's steps: each CI step once (an install both jobs do runs once), a sharded suite
 * whole, nextest
 * listing every failure of its step, plus the script tests, from the cheapest to
 * the most expensive (stable within a rank). `--with-deps` is dropped from the
 * browser install: it installs system packages, the CI's business, not a checkout's.
 * `[{ name, command, reason }]`.
 */
export function fullSteps(ciSteps) {
  const seen = new Set();
  const steps = [];
  for (const { job, command } of ciSteps) {
    const replayed = replay({ job, command });
    if (seen.has(replayed)) continue;
    seen.add(replayed);
    steps.push({ name: replayed, command: replayed, reason: `CI ${job}` });
  }
  for (const extra of EXTRA) {
    if (!seen.has(extra.command)) steps.push({ ...extra, reason: "not in CI" });
  }
  return steps.map((step, i) => ({ step, i })).sort((a, b) => rank(a.step.command) - rank(b.step.command) || a.i - b.i).map(({ step }) => step);
}
