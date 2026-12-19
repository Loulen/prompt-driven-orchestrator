// The memory of `make test` (spec « vérifier moins longtemps »), pure: lib/state.mjs reads
// and writes it, test.mjs hands it in.
//
// - UNIT remembers its last pass: the working tree it checked (a git tree id), the
//   toolchain, the merge-base, and the verdict of each step (`ok`, `failed`, `not run`).
//   The next pass reruns the steps that failed or never ran, plus the steps the delta
//   since that tree touches (the plan of that delta), whole; a step green last time and
//   untouched since is skipped.
// - INTEGRATION and FULL remember the SHAs they found green on a clean tree, with the
//   toolchain and the merge-base. The same SHA and merge-base, a clean tree and the same
//   toolchain answer at once; a higher level counts for a lower one (FULL > INTEGRATION > UNIT).
//
// Limits: what git does not see (`frontend/node_modules`, the pnpm or nextest version, the
// environment) does not reset the memory; `FRESH=1` does. Two nodes saving at the same
// moment: the last write wins, the other's memory is lost (a rerun, never a false green).

export const RANK = { UNIT: 0, INTEGRATION: 1, FULL: 2 };
// The green SHAs kept, newest last.
const KEPT = 20;

const short = (sha) => sha.slice(0, 10);

/**
 * Whether `sha` is already green at `level` or above: `{ green, why }`. `green` is the
 * recorded entry (`{ sha, level, toolchain, at }`) or null; `why` says what was found,
 * or why the pass runs.
 */
export function alreadyGreen({ level, sha, dirty, toolchain, greens = [], covers = () => true }) {
  if (dirty.length) {
    const shown = dirty.slice(0, 3).join(", ") + (dirty.length > 3 ? ` (+${dirty.length - 3} more)` : "");
    return { green: null, why: `the tree is not clean (${shown}): the pass runs, its verdict is not recorded for ${short(sha)}` };
  }
  // `covers(mergeBase)`: whether a pass against that merge-base holds for the current diff.
  const onSha = greens.filter((g) => g.sha === sha && RANK[g.level] >= RANK[level] && covers(g.mergeBase));
  const same = onSha.filter((g) => g.toolchain === toolchain).sort((a, b) => RANK[b.level] - RANK[a.level])[0];
  if (same) {
    return { green: same, why: `already green on ${short(sha)} (SCOPE=${same.level}, ${same.at}), clean tree, same toolchain: nothing to run` };
  }
  if (onSha.length) {
    return { green: null, why: `green on ${short(sha)} under another toolchain (${onSha.at(-1).toolchain}; now ${toolchain}): the pass runs` };
  }
  const otherBase = greens.some((g) => g.sha === sha && RANK[g.level] >= RANK[level]);
  if (otherBase) return { green: null, why: `green on ${short(sha)} against another base, (another merge-base): the pass runs` };
  return { green: null, why: `no green pass recorded on ${short(sha)} at SCOPE=${level} or above: the pass runs` };
}

/** `greens` with `entry` added (replacing the same SHA, level, toolchain and merge-base), the last 20 kept. */
export function recordGreen(greens = [], entry) {
  const twin = (g) => g.sha === entry.sha && g.level === entry.level && g.toolchain === entry.toolchain && g.mergeBase === entry.mergeBase;
  const others = greens.filter((g) => !twin(g));
  return [...others, entry].slice(-KEPT);
}

// Steps whose verdict does not follow from the files alone: rerun on any delta. `contract`
// reads the commit messages (the `Contract: unchanged` trailer).
const ALWAYS = new Set(["contract"]);

/**
 * Why the next UNIT pass is a complete one, or null when it can be incremental.
 * `baseKept`: the last pass's merge-base is the current one or one of its ancestors
 * (a merge-base moved back would put files in the diff that pass never checked).
 */
export function completeReason({ last, fresh, toolchain, baseKept, deltaKnown }) {
  if (fresh) return "FRESH=1: a complete pass";
  if (!last) return "no UNIT pass remembered in this worktree: a complete pass";
  if (last.toolchain !== toolchain) return `the toolchain changed since the last pass (${last.toolchain}; now ${toolchain}): a complete pass`;
  if (!baseKept) return `the merge-base moved back since the last pass (${short(last.mergeBase)}): a complete pass`;
  if (!deltaKnown) return "the tree of the last pass is gone from git: a complete pass";
  return null;
}

/**
 * The steps of an incremental UNIT pass. `plan`: the full plan of the diff; `deltaPlan`:
 * the plan of the files changed since the last pass (null when none did); `last`: that
 * pass. A step the delta touches reruns whole, with the full plan's command: the delta's
 * own (`nextest -p <the delta's crates>`) would leave out the crates depending on them. Returns `{ steps, skipped }`: the steps to run, in the plan's order, each with
 * why it reruns, and `{ name, reason }` for each step skipped.
 */
export function incrementalSteps({ plan, deltaPlan, last }) {
  const previous = new Map(last.steps.map((s) => [s.name, s]));
  const steps = [];
  const skipped = [];
  for (const step of plan.steps) {
    const before = previous.get(step.name);
    if (!before) steps.push({ ...step, reason: `new in the plan since the last pass; ${step.reason}` });
    else if (before.verdict === "failed") steps.push({ ...step, reason: `failed on the last pass; ${step.reason}` });
    else if (before.verdict !== "ok") steps.push({ ...step, reason: `not run on the last pass (stopped before it); ${step.reason}` });
    else {
      const touched = deltaPlan?.steps.find((s) => s.name === step.name);
      if (touched) steps.push({ ...step, reason: `changed since the last pass: ${touched.reason}` });
      else if (deltaPlan && ALWAYS.has(step.name)) steps.push({ ...step, reason: `rerun on any change: ${step.reason}` });
      else skipped.push({ name: step.name, reason: "green on the last pass, untouched since" });
    }
  }
  return { steps, skipped };
}

/**
 * The UNIT pass to remember: every step of `plan` with its verdict. `results` maps the
 * name of each step that ran to its exit code; a step skipped (green before) stays `ok`;
 * a step neither run nor skipped is `not run`.
 */
export function unitPass({ tree, toolchain, mergeBase, plan, skipped, results }) {
  const green = new Set(skipped.map((s) => s.name));
  const steps = plan.steps.map((step) => {
    let verdict = "not run";
    if (results.has(step.name)) verdict = results.get(step.name) === 0 ? "ok" : "failed";
    else if (green.has(step.name)) verdict = "ok";
    return { name: step.name, command: step.command, verdict };
  });
  return { tree, toolchain, mergeBase, steps };
}
