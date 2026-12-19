import assert from "node:assert/strict";
import { test } from "node:test";
import { buildEnv } from "../lib/env.mjs";

const SKIP = "PDO_SKIP_FRONTEND_BUILD";
const step = (name) => ({ name, command: name, reason: "r" });
const rustPlan = { steps: [step("nextest"), step("clippy")] };

test("a plan without a frontend step builds the Rust without the UI, and says so", () => {
  const { env, note } = buildEnv("UNIT", rustPlan, { PATH: "/bin" });
  assert.equal(env[SKIP], "1");
  assert.equal(env.PATH, "/bin");
  assert.match(note, /PDO_SKIP_FRONTEND_BUILD=1/);
});

test("a frontend diff leaves the build as the caller had it", () => {
  for (const names of [["typecheck", "lint", "vitest"], ["frontend deps", "nextest"]]) {
    const input = { PATH: "/bin" };
    const { env, note } = buildEnv("UNIT", { steps: names.map(step) }, input);
    assert.deepEqual(env, input);
    assert.equal(note, null);
  }
});

test("UNIT never overwrites a value the caller set", () => {
  const { env, note } = buildEnv("UNIT", rustPlan, { [SKIP]: "yes" });
  assert.equal(env[SKIP], "yes");
  assert.equal(note, null);
});

test("a plan with no step has nothing to build", () => {
  const { env, note } = buildEnv("UNIT", { steps: [] }, {});
  assert.equal(env[SKIP], undefined);
  assert.equal(note, null);
});

test("FULL removes an inherited skip, keeps the rest, and says so", () => {
  const { env, note } = buildEnv("FULL", null, { [SKIP]: "1", PATH: "/bin", PDO_FRONTEND_DIST: "/abs/dist" });
  assert.equal(SKIP in env, false);
  assert.equal(env.PATH, "/bin");
  assert.equal(env.PDO_FRONTEND_DIST, "/abs/dist");
  assert.match(note, /PDO_SKIP_FRONTEND_BUILD removed/);
});

test("an empty or absent skip counts as unset: no note", () => {
  for (const input of [{ [SKIP]: "" }, {}]) {
    const { env, note } = buildEnv("FULL", null, input);
    assert.equal(SKIP in env, false);
    assert.equal(note, null);
  }
});

test("neither helper mutates its input", () => {
  const input = { [SKIP]: "1", PATH: "/bin" };
  buildEnv("FULL", null, input);
  buildEnv("UNIT", rustPlan, { PATH: "/bin" });
  assert.deepEqual(input, { [SKIP]: "1", PATH: "/bin" });
  const bare = { PATH: "/bin" };
  buildEnv("UNIT", rustPlan, bare);
  assert.deepEqual(bare, { PATH: "/bin" });
});
