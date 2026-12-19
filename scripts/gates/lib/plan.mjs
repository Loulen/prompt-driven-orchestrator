// The plan of `make test SCOPE=<level>` (ADR draft « trois niveaux de vérification »):
// the changed files -> the steps that check them at that level, each with the reason
// it was kept, from the cheapest to the most expensive (the run stops at the first
// failure). Pure: what it needs from the repository (crate graph, embedded files,
// files declaring a TS type, script suites, the CI's steps) is handed in by test.mjs.
//
// - UNIT: format and structural checks, the extension contract, the front's typecheck
//   and lint, the touched script suites, `vitest related`, the touched crates' tests.
// - INTEGRATION: UNIT, plus `cargo check`, clippy and `types-check`, the tests of the
//   touched crates and of their dependents, their doctests.
// - FULL: every step of the CI, E2E included (lib/ci.mjs), after the same cheap checks.
// A delta of documentation only stops after the structural checks, at any level; a
// Markdown file a crate embeds is documentation at UNIT only.

import { VITEST, listed, nodeTests } from "./commands.mjs";
import { fullSteps } from "./ci.mjs";

export const LEVELS = ["UNIT", "INTEGRATION", "FULL"];

const GENERATED_TS = "frontend/src/shared/generated/";
const FRONT_SOURCES = "frontend/src/";
const FRONT_E2E = "frontend/e2e/";
const FRONT_CODE = /\.(m?[jt]sx?|css)$/;
// Scanned by tests that import nothing they check: `vitest related` never selects them.
export const FRONT_GUARDS = ["src/designSystem.guards.test.ts"];
const WORKSPACE_FILES = new Set(["Cargo.toml", "Cargo.lock", "rust-toolchain", "rust-toolchain.toml"]);

const isDoc = (file) => file.endsWith(".md") || file.startsWith("docs/");

export const STRUCTURAL = [
  { name: "fmt", command: "cargo fmt --all --check", reason: "always: the format" },
  { name: "tidy", command: "cargo test --quiet -p tidy --no-fail-fast", reason: "always: the structural checks of crates/tidy" },
];

/** Every crate that depends on one of `roots`, directly or not, dev-dependencies included, plus the roots. */
function rdeps(roots, crates) {
  const dependents = new Map(crates.map((c) => [c.name, []]));
  for (const crate of crates) for (const dep of crate.deps) dependents.get(dep)?.push(crate.name);
  const seen = new Set(roots);
  const queue = [...roots];
  while (queue.length) {
    for (const next of dependents.get(queue.shift()) ?? []) {
      if (!seen.has(next)) {
        seen.add(next);
        queue.push(next);
      }
    }
  }
  return [...seen].sort();
}

function crateOf(file, crates) {
  return crates.find((c) => file.startsWith(`${c.dir}/`))?.name;
}

const push = (map, key, value) => map.set(key, [...(map.get(key) ?? []), value]);
const flags = (packages) => packages.map((p) => `-p ${p}`).join(" ");

/** The changed files sorted by what they touch. */
function classify({ level, changed, crates, embeds, typeFiles, scriptSuites, contractPaths }) {
  const touched = {
    front: [],
    frontConfig: [],
    generated: [],
    types: [],
    crates: new Map(), // crate -> files (its own, or a file it embeds)
    embeddedDocs: new Map(), // crate -> the Markdown files outside it that it embeds (INTEGRATION, FULL)
    workspace: [],
    scripts: new Map(), // suite -> files
    contract: [],
    docs: [],
    uncovered: [],
  };
  const typeSet = new Set(typeFiles);
  for (const file of changed) {
    if (typeSet.has(file)) touched.types.push(file);
    if (contractPaths.some((p) => file.startsWith(p))) touched.contract.push(file);
    const crate = crateOf(file, crates);
    // A Markdown file outside a crate that a crate embeds (the CHANGELOG, a doc) is left
    // to the structural checks at UNIT; from INTEGRATION on, the embedding crate's own
    // tests read it (not its dependents'). Any other embedded file (a pipeline, a
    // fixture, a Dockerfile) is data to the tests of the crates that embed it.
    const embeddedDoc = file.endsWith(".md") && !crate;
    const embedders = embeddedDoc && level === "UNIT" ? [] : embeds[file] ?? [];
    for (const c of embedders) push(embeddedDoc ? touched.embeddedDocs : touched.crates, c, file);
    if (WORKSPACE_FILES.has(file) || file.startsWith(".cargo/")) touched.workspace.push(file);
    else if (crate) push(touched.crates, crate, file);
    else if (embedders.length) continue;
    else if (isDoc(file)) touched.docs.push(file);
    else if (file.startsWith("frontend/")) {
      if (file.startsWith(FRONT_SOURCES)) touched.front.push(file);
      else touched.frontConfig.push(file);
      if (file.startsWith(GENERATED_TS)) touched.generated.push(file);
    } else if (file.startsWith("scripts/")) {
      const suite = scriptSuites.find((s) => file.startsWith(`${s}/`));
      if (suite) push(touched.scripts, suite, file);
      else touched.uncovered.push(file);
    } else touched.uncovered.push(file);
  }
  return touched;
}

/** `vitest related` on the touched front sources still present, the guards with them; the whole suite on a config change. */
function vitestStep(touched, existing) {
  const all = [...touched.front, ...touched.frontConfig];
  const why = `frontend changed: ${listed(all)}`;
  // The E2E specs are Playwright's (FULL), typechecked and linted here, never vitest's.
  const config = touched.frontConfig.filter((f) => !f.startsWith(FRONT_E2E));
  if (config.length) {
    return { name: "vitest", command: VITEST, reason: `${why}; outside frontend/src (${listed(config)}): the whole suite` };
  }
  const sources = touched.front.filter((f) => FRONT_CODE.test(f) && existing(f)).map((f) => f.slice("frontend/".length));
  if (!sources.length) return null;
  const files = [...new Set([...sources, ...FRONT_GUARDS])];
  return {
    name: "vitest",
    command: `cd frontend && pnpm exec vitest related --run ${files.join(" ")}`,
    reason: `${why}: the tests importing them, and the guards`,
  };
}

/** The Rust steps of UNIT or INTEGRATION. */
function rustSteps(level, touched, crates) {
  const libs = new Set(crates.filter((c) => c.lib !== false).map((c) => c.name));
  if (touched.workspace.length) {
    const why = `workspace manifest changed: ${listed(touched.workspace)}`;
    if (level === "UNIT") return [{ name: "nextest", command: "cargo nextest run --workspace --no-fail-fast", reason: why }];
    return [
      { name: "check", command: "cargo check --workspace --all-targets", reason: why },
      { name: "clippy", command: "cargo clippy --workspace --all-targets -- -D warnings", reason: why },
      { name: "types-check", command: "make --no-print-directory types-check", reason: why },
      { name: "nextest", command: "cargo nextest run --workspace --no-fail-fast", reason: why },
      { name: "doctests", command: "cargo test --workspace --doc", reason: why },
    ];
  }
  if (!touched.crates.size && !touched.embeddedDocs.size) return [];
  const roots = [...touched.crates.keys()].sort();
  const rootsWhy = roots.map((r) => `${r} from ${listed(touched.crates.get(r))}`).join("; ");
  if (level === "UNIT") {
    return [{ name: "nextest", command: `cargo nextest run ${flags(roots)} --no-fail-fast`, reason: `touched: ${rootsWhy}` }];
  }
  const compiled = rdeps(roots, crates);
  const readers = [...touched.embeddedDocs.keys()].sort();
  const tested = [...new Set([...compiled, ...readers])].sort();
  const why = [
    roots.length && `touched: ${rootsWhy} -> with their dependents: ${compiled.join(", ")}`,
    ...readers.map((c) => `${c} embeds ${listed(touched.embeddedDocs.get(c))}`),
  ].filter(Boolean).join("; ");
  const doc = tested.filter((c) => libs.has(c));
  const code = compiled.length
    ? [
        { name: "check", command: `cargo check ${flags(compiled)} --all-targets`, reason: why },
        { name: "clippy", command: `cargo clippy ${flags(compiled)} --all-targets -- -D warnings`, reason: why },
        { name: "types-check", command: "make --no-print-directory types-check", reason: `${why}: a type exported to the front may have changed` },
      ]
    : [];
  return [
    ...code,
    { name: "nextest", command: `cargo nextest run ${flags(tested)} --no-fail-fast`, reason: why },
    ...(doc.length ? [{ name: "doctests", command: `cargo test ${flags(doc)} --doc`, reason: why }] : []),
  ];
}

/**
 * The plan of `make test SCOPE=<level>` for `changed` (repo-relative paths).
 *
 * - `crates`: the workspace members, `{ name, dir, deps, lib }` (deps: workspace crates only;
 *   `lib: false` for a crate without a library, which has no doctests).
 * - `embeds`: `{ path: [crate…] }`, the files outside a crate's folder it embeds (`include_str!`).
 * - `typeFiles`: the changed Rust files that declare a type exported to the front (ts-rs).
 * - `scriptSuites`: the `scripts/<name>` folders that have a `test/` suite.
 * - `contractPaths`: the extension contract's surface; `contractCheck`: the command checking it.
 * - `ciSteps`: the CI's `run:` steps (lib/ci.mjs), for FULL.
 * - `frontendInstalled`, `existing(file)`: whether `frontend/node_modules`, a changed file, exist.
 *
 * Returns `{ steps: [{ name, command, reason }], docs, uncovered }`: `docs` adds nothing
 * beyond the structural checks, `uncovered` is what no rule of the level knows (FULL covers it).
 */
export function planTest({
  level = "UNIT",
  changed,
  crates,
  embeds = {},
  typeFiles = [],
  scriptSuites = [],
  contractPaths = [],
  contractCheck = null,
  ciSteps = [],
  frontendInstalled = true,
  existing = () => true,
}) {
  if (!LEVELS.includes(level)) throw new Error(`SCOPE=${level}: one of ${LEVELS.join(", ")}`);
  const touched = classify({ level, changed, crates, embeds, typeFiles, scriptSuites, contractPaths });
  const steps = [...STRUCTURAL];
  if (touched.contract.length && contractCheck) {
    steps.push({ name: "contract", command: contractCheck, reason: `the extension contract's surface changed: ${listed(touched.contract)}` });
  }
  if (changed.length && touched.docs.length === changed.length) return { steps, docs: touched.docs, uncovered: [] };

  if (level === "FULL") {
    const seen = new Set(steps.map((s) => s.command));
    for (const step of fullSteps(ciSteps)) if (!seen.has(step.command)) steps.push(step);
    return { steps, docs: touched.docs, uncovered: [] };
  }

  const front = [...touched.front, ...touched.frontConfig];
  if (front.length) {
    const why = `frontend changed: ${listed(front)}`;
    if (!frontendInstalled) {
      steps.push({ name: "frontend deps", command: "cd frontend && pnpm install --frozen-lockfile", reason: "frontend/node_modules is missing" });
    }
    steps.push({ name: "typecheck", command: "cd frontend && pnpm run typecheck", reason: why });
    steps.push({ name: "lint", command: "cd frontend && pnpm run lint", reason: why });
  }
  for (const [suite, files] of touched.scripts) {
    steps.push({ name: `${suite} tests`, command: nodeTests(`${suite}/test/*.test.mjs`), reason: `scripts changed: ${listed(files)}` });
  }
  if (front.length) {
    const vitest = vitestStep(touched, existing);
    if (vitest) steps.push(vitest);
  }
  const rust = rustSteps(level, touched, crates);
  if (level === "INTEGRATION" && !rust.length && (touched.types.length || touched.generated.length)) {
    const why = touched.generated.length ? `generated bindings edited: ${listed(touched.generated)}` : `a type exported to the front changed: ${listed(touched.types)}`;
    steps.push({ name: "types-check", command: "make --no-print-directory types-check", reason: why });
  }
  steps.push(...rust);
  return { steps, docs: touched.docs, uncovered: touched.uncovered };
}

/**
 * The default base when neither BASE= nor the Run's branche source names one: among
 * the local branches, `{ ref, ahead, behind }` relative to HEAD
 * (`git for-each-ref --format='%(ahead-behind:HEAD)'`), the one HEAD started from — the
 * nearest (fewest commits of HEAD it lacks). A branch that already contains every commit
 * of HEAD and more (a branch started from this one, or the integration this one was
 * merged into) would hide the work: never a base.
 */
export function pickBase(candidates) {
  const eligible = candidates.filter((c) => !(c.behind === 0 && c.ahead > 0));
  eligible.sort((a, b) => a.behind - b.behind || a.ahead - b.ahead || a.ref.localeCompare(b.ref));
  return eligible[0]?.ref ?? null;
}

/**
 * The base of the diff: `BASE=`, else the Run's branche source (`PDO_SOURCE_BRANCH`,
 * the local branch, else its `origin/` counterpart), else the nearest local branch.
 * `refExists(ref)` and `nearest()` read the repository. `{ ref, why }`.
 */
export function chooseBase({ base, sourceBranch, refExists, nearest }) {
  if (base) return { ref: base, why: "BASE=" };
  if (sourceBranch) {
    for (const ref of [sourceBranch, `origin/${sourceBranch}`]) {
      if (refExists(ref)) return { ref, why: "the branch the Run started from (PDO_SOURCE_BRANCH)" };
    }
  }
  const ref = nearest();
  if (!ref) throw new Error("no branch to diff against: set BASE=<ref>");
  const unknown = sourceBranch ? ` (PDO_SOURCE_BRANCH=${sourceBranch} is not a branch here)` : "";
  return { ref, why: `the nearest local branch this one started from${unknown} (BASE= to change it)` };
}
