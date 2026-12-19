import assert from "node:assert/strict";
import { test } from "node:test";
import { chooseBase, pickBase, planTest } from "../lib/plan.mjs";

// A slice of the real workspace: kernel <- workspace <- skill, kernel <- platform,
// and the daemon on top of everything (tidy only as a dev-dependency).
const CRATES = [
  { name: "pdo-kernel", dir: "crates/pdo-kernel", deps: [], lib: true },
  { name: "pdo-workspace", dir: "crates/pdo-workspace", deps: ["pdo-kernel"], lib: true },
  { name: "pdo-skill", dir: "crates/pdo-skill", deps: ["pdo-kernel", "pdo-workspace"], lib: true },
  { name: "pdo-platform", dir: "crates/pdo-platform", deps: ["pdo-kernel"], lib: true },
  { name: "pdo-daemon", dir: "crates/pdo", deps: ["pdo-skill", "pdo-platform", "tidy"], lib: false },
  { name: "tidy", dir: "crates/tidy", deps: [], lib: true },
];
const CONTRACT = ["crates/pdo-extension-api/src/", "frontend/src/shared/extensions/"];
const CI_STEPS = [
  { job: "rust", command: "cargo nextest run --workspace" },
  { job: "rust", command: "cargo fmt --all --check" },
  { job: "frontend", command: "cd frontend && pnpm run typecheck" },
  { job: "e2e", command: "cd frontend && pnpm run e2e" },
];

const plan = (changed, extra = {}) =>
  planTest({
    changed,
    crates: CRATES,
    embeds: {},
    typeFiles: [],
    scriptSuites: ["scripts/release"],
    contractPaths: CONTRACT,
    contractCheck: "node scripts/gates/contract.mjs abc",
    ciSteps: CI_STEPS,
    frontendInstalled: true,
    ...extra,
  });
const unit = (changed, extra) => plan(changed, { level: "UNIT", ...extra });
const integration = (changed, extra) => plan(changed, { level: "INTEGRATION", ...extra });
const full = (changed, extra) => plan(changed, { level: "FULL", ...extra });
const names = (p) => p.steps.map((s) => s.name);
const step = (p, name) => p.steps.find((s) => s.name === name);

test("UNIT is the default level; an unknown level is refused", () => {
  assert.deepEqual(names(plan(["crates/pdo-skill/src/a.rs"])), names(unit(["crates/pdo-skill/src/a.rs"])));
  assert.throws(() => plan([], { level: "SCOPED" }), /SCOPE=SCOPED: one of UNIT, INTEGRATION, FULL/);
});

test("every level starts with the format and the structural checks, the cheapest steps", () => {
  for (const p of [unit(["crates/pdo-kernel/src/a.rs"]), integration(["crates/pdo-kernel/src/a.rs"]), full(["crates/pdo-kernel/src/a.rs"])]) {
    assert.deepEqual(names(p).slice(0, 2), ["fmt", "tidy"]);
    assert.equal(step(p, "fmt").command, "cargo fmt --all --check");
    assert.equal(step(p, "tidy").command, "cargo test --quiet -p tidy --no-fail-fast");
  }
});

test("UNIT, a crate others depend on: that crate's tests alone, no dependent, no clippy", () => {
  const p = unit(["crates/pdo-kernel/src/domain/id.rs"]);
  assert.deepEqual(names(p), ["fmt", "tidy", "nextest"]);
  assert.equal(step(p, "nextest").command, "cargo nextest run -p pdo-kernel --no-fail-fast");
  assert.match(step(p, "nextest").reason, /pdo-kernel from crates\/pdo-kernel\/src\/domain\/id\.rs/);
});

test("INTEGRATION, the same crate: check, clippy, types-check, then the tests of it and every dependent, doctests", () => {
  const p = integration(["crates/pdo-kernel/src/domain/id.rs"]);
  assert.deepEqual(names(p), ["fmt", "tidy", "check", "clippy", "types-check", "nextest", "doctests"]);
  const all = "-p pdo-daemon -p pdo-kernel -p pdo-platform -p pdo-skill -p pdo-workspace";
  assert.equal(step(p, "check").command, `cargo check ${all} --all-targets`);
  assert.equal(step(p, "clippy").command, `cargo clippy ${all} --all-targets -- -D warnings`);
  assert.equal(step(p, "nextest").command, `cargo nextest run ${all} --no-fail-fast`);
  // pdo-daemon has no library, so no doctest.
  assert.equal(step(p, "doctests").command, "cargo test -p pdo-kernel -p pdo-platform -p pdo-skill -p pdo-workspace --doc");
  assert.doesNotMatch(step(p, "nextest").command, /tidy/);
});

test("UNIT, front only: typecheck and lint, then vitest related on the touched files and the guards; no cargo", () => {
  const p = unit(["frontend/src/features/runs/RunList.tsx", "frontend/src/a.css"]);
  assert.deepEqual(names(p), ["fmt", "tidy", "typecheck", "lint", "vitest"]);
  assert.equal(
    step(p, "vitest").command,
    "cd frontend && pnpm exec vitest related --run src/features/runs/RunList.tsx src/a.css src/designSystem.guards.test.ts",
  );
  assert.ok(p.steps.slice(2).every((s) => !/cargo/.test(s.command)));
});

test("a deleted front file is not handed to vitest related; the typecheck catches its importers", () => {
  const p = unit(["frontend/src/gone.ts", "frontend/src/kept.ts"], { existing: (f) => !f.endsWith("gone.ts") });
  assert.match(step(p, "vitest").command, /related --run src\/kept\.ts src\/designSystem/);
  assert.deepEqual(names(unit(["frontend/src/gone.ts"], { existing: () => false })), ["fmt", "tidy", "typecheck", "lint"]);
});

test("a front config outside frontend/src runs the whole vitest suite", () => {
  const p = unit(["frontend/package.json"]);
  assert.equal(step(p, "vitest").command, "cd frontend && pnpm test");
  assert.match(step(p, "vitest").reason, /the whole suite/);
});

test("an E2E spec is typechecked and linted, never handed to vitest", () => {
  assert.deepEqual(names(unit(["frontend/e2e/run-ledger.ts"])), ["fmt", "tidy", "typecheck", "lint"]);
});

test("a fresh checkout installs the frontend dependencies before the typecheck", () => {
  assert.deepEqual(names(unit(["frontend/src/a.ts"], { frontendInstalled: false })).slice(2, 4), ["frontend deps", "typecheck"]);
});

test("front and Rust together: the typecheck runs before nextest, so a TS error stops before any compilation", () => {
  const p = unit(["frontend/src/a.ts", "crates/pdo-skill/src/b.rs", "scripts/release/lib/level.mjs"]);
  assert.deepEqual(names(p), ["fmt", "tidy", "typecheck", "lint", "scripts/release tests", "vitest", "nextest"]);
});

test("a touched script suite runs its node tests; what no rule covers is named, not run", () => {
  const p = unit(["scripts/release/lib/level.mjs", "Makefile", ".github/workflows/ci.yml"]);
  assert.deepEqual(names(p), ["fmt", "tidy", "scripts/release tests"]);
  assert.match(step(p, "scripts/release tests").command, /--test 'scripts\/release\/test\/\*\.test\.mjs'/);
  assert.deepEqual(p.uncovered, ["Makefile", ".github/workflows/ci.yml"]);
});

test("doc only stops after the structural checks, at every level", () => {
  const docs = ["docs/agents/git-flow.md", "CONTRIBUTING.md", ".agents/skills/implement/SKILL.md", "scripts/release/README.md", "frontend/README.md"];
  for (const p of [unit(docs), integration(docs), full(docs)]) {
    assert.deepEqual(names(p), ["fmt", "tidy"]);
    assert.deepEqual(p.docs, docs);
    assert.deepEqual(p.uncovered, []);
  }
});

test("an embedded Markdown file (the CHANGELOG) no longer runs the tests of the crate embedding it at UNIT", () => {
  const embeds = { "CHANGELOG.md": ["pdo-platform"], "docs/reference/x.md": ["pdo-skill"] };
  const p = unit(["CHANGELOG.md", "docs/reference/x.md"], { embeds });
  assert.deepEqual(names(p), ["fmt", "tidy"]);
  assert.deepEqual(p.docs, ["CHANGELOG.md", "docs/reference/x.md"]);
});

test("from INTEGRATION on, an embedded Markdown file runs the embedding crate's tests, not its dependents' nor clippy", () => {
  const embeds = { "CHANGELOG.md": ["pdo-kernel"] };
  const p = integration(["CHANGELOG.md"], { embeds });
  assert.deepEqual(names(p), ["fmt", "tidy", "nextest", "doctests"]);
  assert.equal(step(p, "nextest").command, "cargo nextest run -p pdo-kernel --no-fail-fast");
  assert.match(step(p, "nextest").reason, /pdo-kernel embeds CHANGELOG\.md/);
  // Beside a touched crate: the crate's dependents, plus the embedding crate's tests.
  const q = integration(["crates/pdo-skill/src/a.rs", "CHANGELOG.md"], { embeds });
  assert.equal(step(q, "clippy").command, "cargo clippy -p pdo-daemon -p pdo-skill --all-targets -- -D warnings");
  assert.equal(step(q, "nextest").command, "cargo nextest run -p pdo-daemon -p pdo-kernel -p pdo-skill --no-fail-fast");
  assert.ok(names(full(["CHANGELOG.md"], { embeds })).length > 2);
});

test("any other embedded file (a pipeline, a fixture) runs the tests of the crates embedding it", () => {
  const embeds = { ".pdo/pipelines/review-loop.yaml": ["pdo-skill"], "crates/pdo-kernel/tests/fixtures/a.jsonl": ["pdo-platform"] };
  const p = unit([".pdo/pipelines/review-loop.yaml"], { embeds });
  assert.equal(step(p, "nextest").command, "cargo nextest run -p pdo-skill --no-fail-fast");
  assert.match(step(p, "nextest").reason, /pdo-skill from \.pdo\/pipelines\/review-loop\.yaml/);
  // A fixture inside one crate that another crate embeds: both crates' tests.
  const q = unit(["crates/pdo-kernel/tests/fixtures/a.jsonl"], { embeds });
  assert.equal(step(q, "nextest").command, "cargo nextest run -p pdo-kernel -p pdo-platform --no-fail-fast");
});

test("a Markdown file inside a crate (an embedded seed skill) is the crate's own", () => {
  assert.equal(step(unit(["crates/pdo-skill/src/seed/a.md"]), "nextest").command, "cargo nextest run -p pdo-skill --no-fail-fast");
});

test("a workspace manifest: the whole workspace's tests at UNIT, with check, clippy and doctests at INTEGRATION", () => {
  assert.equal(step(unit(["Cargo.lock"]), "nextest").command, "cargo nextest run --workspace --no-fail-fast");
  assert.deepEqual(names(unit(["Cargo.lock"])), ["fmt", "tidy", "nextest"]);
  const p = integration(["Cargo.toml"]);
  assert.deepEqual(names(p), ["fmt", "tidy", "check", "clippy", "types-check", "nextest", "doctests"]);
  assert.equal(step(p, "doctests").command, "cargo test --workspace --doc");
});

test("an edited generated binding: the front at UNIT, types-check added at INTEGRATION", () => {
  assert.deepEqual(names(unit(["frontend/src/shared/generated/RunDetail.ts"])), ["fmt", "tidy", "typecheck", "lint", "vitest"]);
  assert.deepEqual(names(integration(["frontend/src/shared/generated/RunDetail.ts"])), ["fmt", "tidy", "typecheck", "lint", "vitest", "types-check"]);
});

test("FULL: the CI's steps, E2E included, after the structural checks, the format once", () => {
  const p = full(["crates/pdo-skill/src/a.rs"]);
  const commands = p.steps.map((s) => s.command);
  assert.deepEqual(commands.slice(0, 2), ["cargo fmt --all --check", "cargo test --quiet -p tidy --no-fail-fast"]);
  assert.ok(commands.includes("cargo nextest run --workspace --no-fail-fast"));
  assert.equal(commands.at(-1), "cd frontend && pnpm run e2e");
  assert.equal(commands.filter((c) => c === "cargo fmt --all --check").length, 1);
  assert.ok(commands.indexOf("cd frontend && pnpm run typecheck") < commands.indexOf("cargo nextest run --workspace --no-fail-fast"));
});

test("FULL on an empty diff runs everything: it is asked for, not computed", () => {
  assert.ok(names(full([])).length > 2);
  assert.deepEqual(names(unit([])), ["fmt", "tidy"]);
});

test("a diff on the extension contract's surface adds the contract check right after the format, at every level", () => {
  for (const p of [unit(["crates/pdo-extension-api/src/lib.rs"]), full(["frontend/src/shared/extensions/store.ts"])]) {
    assert.deepEqual(names(p).slice(0, 3), ["fmt", "tidy", "contract"]);
    assert.equal(step(p, "contract").command, "node scripts/gates/contract.mjs abc");
  }
  assert.equal(step(unit(["crates/pdo-kernel/src/a.rs"]), "contract"), undefined);
});

test("the base is the nearest branch the current one started from, never one that contains it", () => {
  const base = pickBase([
    { ref: "main", ahead: 3, behind: 40 },
    { ref: "integration/CORE-1-x", ahead: 0, behind: 2 },
    { ref: "feature/CORE-2-y", ahead: 5, behind: 4 },
    { ref: "fp/throwaway", ahead: 1, behind: 0 },
  ]);
  assert.equal(base, "integration/CORE-1-x");
});

test("a branch at the very same commit is a base: only the uncommitted changes remain", () => {
  assert.equal(pickBase([{ ref: "main", ahead: 0, behind: 9 }, { ref: "twin", ahead: 0, behind: 0 }]), "twin");
});

test("between two equally near branches, the one with fewer commits of its own wins", () => {
  assert.equal(
    pickBase([
      { ref: "b-busy", ahead: 7, behind: 2 },
      { ref: "a-quiet", ahead: 1, behind: 2 },
    ]),
    "a-quiet",
  );
  assert.equal(pickBase([]), null);
});

test("the base: BASE= first, then the Run's branche source, local or on origin, then the nearest branch", () => {
  const nearest = () => "main";
  const refExists = (ref) => ["origin/integration/CORE-1-x", "feature/a"].includes(ref);
  assert.deepEqual(chooseBase({ base: "v1.0.0", sourceBranch: "feature/a", refExists, nearest }), { ref: "v1.0.0", why: "BASE=" });
  assert.equal(chooseBase({ sourceBranch: "feature/a", refExists, nearest }).ref, "feature/a");
  const remote = chooseBase({ sourceBranch: "integration/CORE-1-x", refExists, nearest });
  assert.equal(remote.ref, "origin/integration/CORE-1-x");
  assert.match(remote.why, /PDO_SOURCE_BRANCH/);
  const unknown = chooseBase({ sourceBranch: "gone", refExists, nearest });
  assert.equal(unknown.ref, "main");
  assert.match(unknown.why, /PDO_SOURCE_BRANCH=gone is not a branch here/);
  assert.equal(chooseBase({ sourceBranch: "", refExists, nearest }).ref, "main");
  assert.throws(() => chooseBase({ refExists, nearest: () => null }), /set BASE=<ref>/);
});
