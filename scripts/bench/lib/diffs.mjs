// The diffs of `make bench-gates PAIRS=…` and what is measured on each, at a ref
// before the verification levels (`make scoped`, `make gate`) or after them
// (`make test SCOPE=…`). Pure: the bench (lib/diffbench.mjs) runs the steps.

/** The four fixed diffs (scripts/bench/diffs/), the one-line fix a folder of two patches. */
export const DEFAULT_DIFFS = [
  "scripts/bench/diffs/1-harness-field.patch",
  "scripts/bench/diffs/2-front-only.patch",
  "scripts/bench/diffs/3-changelog-doc.patch",
  "scripts/bench/diffs/4-one-line-fix",
];

const baseName = (p) => p.replace(/\/+$/, "").split("/").pop().replace(/\.patch$/, "");

/**
 * The diffs of a `PAIRS=` value: `{ name, patches }`, each patch
 * `{ kind: "range", from, to }` or `{ kind: "file", path }`, applied in order. A token:
 * - `<base>..<head>`: the diff between two commits;
 * - `<base>..<fails>..<fixes>`: a change that fails, then its fix (two patches);
 * - a `.patch` file; a folder: its `.patch` files in name order (the last one is measured).
 */
export function parseDiffSpecs(spec, { isDir, listDir }) {
  const tokens = spec.split(/\s+/).filter(Boolean);
  if (!tokens.length) throw new Error("PAIRS= names no diff");
  return tokens.map((token) => {
    if (token.includes("..") && !token.endsWith(".patch") && !isDir(token)) {
      const refs = token.split("..");
      if (refs.length < 2 || refs.some((r) => !r)) throw new Error(`${token}: expected <base>..<head> or <base>..<fails>..<fixes>`);
      return { name: token, patches: refs.slice(1).map((to, i) => ({ kind: "range", from: refs[i], to })) };
    }
    if (isDir(token)) {
      const files = listDir(token);
      if (!files.length) throw new Error(`${token}: no .patch file in this folder`);
      return { name: baseName(token), patches: files.map((path) => ({ kind: "file", path })) };
    }
    if (!token.endsWith(".patch")) throw new Error(`${token}: neither <base>..<head>, a .patch file nor a folder of them`);
    return { name: baseName(token), patches: [{ kind: "file", path: token }] };
  });
}

/** The rows of the table, one per kind of check, the same before and after. */
export const ROWS = [
  { id: "prior", label: "Narrow check on the failing change (before the fix)" },
  { id: "narrow", label: "Narrow check, while implementing (`make scoped` / UNIT)" },
  { id: "ticket", label: "Once per ticket (`make gate` / INTEGRATION)" },
  { id: "full", label: "Full check, E2E included (FULL)" },
  { id: "again", label: "The same SHA again (`make gate` / FULL)" },
];

/**
 * The checks of one ref, in the order they run: `{ row, command, expect }`.
 * `levels`: the ref's `make test` takes `SCOPE=`. `base`: the ref's SHA, the base of
 * the diff. `e2ePort`: FULL's E2E daemon, off the default port another Run may hold.
 * Before the levels there was no E2E in `make gate` (`make e2e` ran once per story).
 */
export function levelChecks({ levels, base, e2ePort }) {
  if (!levels) {
    return [
      { row: "narrow", command: `make scoped BASE=${base}` },
      { row: "ticket", command: "make gate" },
      { row: "again", command: "make gate" },
    ];
  }
  const full = `make test SCOPE=FULL BASE=${base} E2E_PORT=${e2ePort}`;
  return [
    { row: "narrow", command: `make test SCOPE=UNIT BASE=${base}` },
    { row: "ticket", command: `make test SCOPE=INTEGRATION BASE=${base}` },
    { row: "full", command: full },
    { row: "again", command: full },
  ];
}

/** Commits what is staged, hooks off, so INTEGRATION and FULL find a clean tree. */
export const commitLine = (message) =>
  `git add -A && git -c user.name=bench-gates -c user.email=bench-gates@localhost commit -q --no-verify --allow-empty -m '${message.replace(/'/g, "")}'`;

/**
 * The steps of one diff on a ref: `{ apply }` (a patch, then a commit) or
 * `{ measure: { row, command } }`. Every patch but the last is a change that fails:
 * the narrow check runs on it, then the last patch fixes it and every check runs,
 * the narrow one first (UNIT then reruns from its memory of the failed pass).
 */
export function diffSteps(diff, checks) {
  const steps = [];
  const narrow = checks.find((c) => c.row === "narrow");
  diff.patches.forEach((patch, i) => {
    steps.push({ apply: patch, message: `bench: ${diff.name} (${i + 1}/${diff.patches.length})` });
    if (i < diff.patches.length - 1) steps.push({ measure: { ...narrow, row: "prior" } });
  });
  for (const check of checks) steps.push({ measure: check });
  return steps;
}

/** Puts the worktree back at `sha`: the tracked files, the untracked ones, and `make test`'s memory. */
export const resetLine = (sha) => `git reset -q --hard ${sha} && git clean -fdq && rm -rf target/make-test`;

/**
 * Applies the patch `file`: as written first (a patch without context survives a
 * CHANGELOG moved since, as long as its line numbers hold), else three-way (a
 * patch with the `index` lines of `git diff`).
 */
export const applyLine = (file) => `git apply --unidiff-zero '${file}' || git apply --3way '${file}'`;

/**
 * The untimed warm-up of a fresh worktree, the same on every ref so their caches
 * compare: the front's dependencies, every Rust target, the test binaries, last
 * without the UI as the narrow checks build them (`PDO_SKIP_FRONTEND_BUILD=1` when
 * no front step; crates/pdo/build.rs reruns when it changes). The checks that
 * build the UI (`make gate`, FULL) pay the switch back, on both sides alike.
 */
export const WARM_UP = [
  "cd frontend && pnpm install --frozen-lockfile",
  "cargo build --workspace --all-targets",
  "cargo nextest run --workspace --no-run",
  "PDO_SKIP_FRONTEND_BUILD=1 cargo nextest run --workspace --no-run",
];
