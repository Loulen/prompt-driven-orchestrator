// The diffs of `make bench-gates PAIRS=…` and the checks run on each. Pure.

import assert from "node:assert/strict";
import { test } from "node:test";
import { DEFAULT_DIFFS, diffSteps, levelChecks, parseDiffSpecs } from "../lib/diffs.mjs";

const fs = (dirs = {}) => ({ isDir: (p) => p in dirs, listDir: (p) => dirs[p] });

test("a pair is one diff between two commits; a triple, a failing change then its fix", () => {
  const [pair, triple] = parseDiffSpecs("abc..def a1..b2..c3", fs());
  assert.deepEqual(pair, { name: "abc..def", patches: [{ kind: "range", from: "abc", to: "def" }] });
  assert.deepEqual(triple.patches, [
    { kind: "range", from: "a1", to: "b2" },
    { kind: "range", from: "b2", to: "c3" },
  ]);
});

test("a patch file is one diff; a folder, its patches in name order", () => {
  const diffs = parseDiffSpecs("d/1-x.patch d/4-fix", fs({ "d/4-fix": ["d/4-fix/1-fails.patch", "d/4-fix/2-fixes.patch"] }));
  assert.deepEqual(diffs[0], { name: "1-x", patches: [{ kind: "file", path: "d/1-x.patch" }] });
  assert.equal(diffs[1].name, "4-fix");
  assert.deepEqual(diffs[1].patches.map((p) => p.path), ["d/4-fix/1-fails.patch", "d/4-fix/2-fixes.patch"]);
});

test("a token that is none of them is refused, an empty PAIRS too", () => {
  assert.throws(() => parseDiffSpecs("HEAD", fs()), /neither/);
  assert.throws(() => parseDiffSpecs("a..", fs()), /expected/);
  assert.throws(() => parseDiffSpecs("  ", fs()), /no diff/);
});

test("the default is the four fixed diffs", () => {
  assert.equal(DEFAULT_DIFFS.length, 4);
  assert.match(DEFAULT_DIFFS.join(" "), /harness-field.*front-only.*changelog-doc.*one-line-fix/);
});

test("before the levels: `make scoped` against the ref, then `make gate` twice, no E2E", () => {
  const checks = levelChecks({ levels: false, base: "48d07f9f", e2ePort: 5400 });
  assert.deepEqual(checks.map((c) => [c.row, c.command]), [
    ["narrow", "make scoped BASE=48d07f9f"],
    ["ticket", "make gate"],
    ["again", "make gate"],
  ]);
});

test("after: UNIT, INTEGRATION, then FULL twice on the same SHA, its E2E on the port given", () => {
  const checks = levelChecks({ levels: true, base: "4d5815b7", e2ePort: 5400 });
  assert.deepEqual(checks.map((c) => c.row), ["narrow", "ticket", "full", "again"]);
  assert.equal(checks[0].command, "make test SCOPE=UNIT BASE=4d5815b7");
  assert.equal(checks[1].command, "make test SCOPE=INTEGRATION BASE=4d5815b7");
  assert.equal(checks[2].command, "make test SCOPE=FULL BASE=4d5815b7 E2E_PORT=5400");
  assert.equal(checks[3].command, checks[2].command);
});

test("a one-patch diff: applied, then every check", () => {
  const checks = levelChecks({ levels: true, base: "b", e2ePort: 1 });
  const steps = diffSteps({ name: "x", patches: [{ kind: "file", path: "x.patch" }] }, checks);
  assert.ok(steps[0].apply);
  assert.deepEqual(steps.slice(1).map((s) => s.measure.row), ["narrow", "ticket", "full", "again"]);
});

test("a failing change then its fix: the narrow check on the failure, then every check after the fix", () => {
  const checks = levelChecks({ levels: false, base: "b", e2ePort: 1 });
  const steps = diffSteps({ name: "fix", patches: [{ path: "1" }, { path: "2" }] }, checks);
  assert.deepEqual(
    steps.map((s) => (s.apply ? `apply ${s.apply.path}` : s.measure.row)),
    ["apply 1", "prior", "apply 2", "narrow", "ticket", "again"],
  );
  assert.equal(steps[1].measure.command, "make scoped BASE=b");
});
