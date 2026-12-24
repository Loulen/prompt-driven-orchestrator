import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { ciRunSteps, fullSteps } from "../lib/ci.mjs";
import { VITEST } from "../lib/commands.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const CI = fs.readFileSync(path.join(root, ".github/workflows/ci.yml"), "utf8");

const WORKFLOW = `name: CI
jobs:
  rust:
    steps:
      - uses: actions/checkout@v4
      - run: cd frontend && pnpm install --frozen-lockfile
      # a comment
      - run: cargo nextest run --workspace
      - run: make types-check
  frontend:
    steps:
      - run: cd frontend && pnpm install --frozen-lockfile
      - run: cd frontend && pnpm run lint
  e2e:
    needs: frontend
    steps:
      - run: cd frontend && pnpm exec playwright install --with-deps chromium
      - run: cd frontend && pnpm run e2e
        env:
          PDO_SKIP_FRONTEND_BUILD: "1"
`;

test("every `run:` step of every job, in order, a step's env as exports before it", () => {
  assert.deepEqual(ciRunSteps(WORKFLOW), [
    { job: "rust", command: "cd frontend && pnpm install --frozen-lockfile" },
    { job: "rust", command: "cargo nextest run --workspace" },
    { job: "rust", command: "make types-check" },
    { job: "frontend", command: "cd frontend && pnpm install --frozen-lockfile" },
    { job: "frontend", command: "cd frontend && pnpm run lint" },
    { job: "e2e", command: "cd frontend && pnpm exec playwright install --with-deps chromium" },
    { job: "e2e", command: "export PDO_SKIP_FRONTEND_BUILD=1; cd frontend && pnpm run e2e" },
  ]);
});

test("a step's env before its `run:`, or with several entries, is read too", () => {
  const before = "jobs:\n  rust:\n    steps:\n      - env:\n          A: b c\n          D: 'e'\n        run: cargo test\n      - run: cargo fmt\n";
  assert.deepEqual(ciRunSteps(before).map((s) => s.command), ["export A='b c'; export D=e; cargo test", "cargo fmt"]);
});

test("a step FULL cannot replay faithfully is refused, not guessed", () => {
  const multiline = "jobs:\n  rust:\n    steps:\n      - run: |\n          cargo test\n";
  assert.throws(() => ciRunSteps(multiline), /multi-line `run:`/);
  const workdir = "jobs:\n  rust:\n    steps:\n      - run: cargo test\n        working-directory: crates\n";
  assert.throws(() => ciRunSteps(workdir), /working-directory/);
  const secret = "jobs:\n  rust:\n    steps:\n      - run: cargo test\n        env:\n          A: ${{ secrets.A }}\n";
  assert.throws(() => ciRunSteps(secret), /env entry/);
});

test("a `run:` under a named step is read; a condition or a job default on it is refused", () => {
  const named = "jobs:\n  rust:\n    steps:\n      - name: Test\n        run: cargo test\n      - run: cargo fmt --check\n";
  assert.deepEqual(ciRunSteps(named).map((s) => s.command), ["cargo test", "cargo fmt --check"]);
  const cond = "jobs:\n  rust:\n    steps:\n      - name: Test\n        if: github.event_name == 'push'\n        run: cargo test\n";
  assert.throws(() => ciRunSteps(cond), /sets if/);
  const upload = "jobs:\n  rust:\n    steps:\n      - run: cargo test\n      - uses: actions/upload-artifact@v7\n        if: failure()\n";
  assert.deepEqual(ciRunSteps(upload), [{ job: "rust", command: "cargo test" }]);
  const after = "jobs:\n  rust:\n    steps:\n      - run: cargo test\n        continue-on-error: true\n";
  assert.throws(() => ciRunSteps(after), /continue-on-error/);
  const defaults = "jobs:\n  rust:\n    defaults:\n      run:\n        working-directory: x\n    steps:\n      - run: cargo test\n";
  assert.throws(() => ciRunSteps(defaults), /defaults/);
  const jobEnv = "jobs:\n  rust:\n    env:\n      A: b\n    steps:\n      - run: cargo test\n";
  assert.throws(() => ciRunSteps(jobEnv), /job-level `env:`/);
  const usesWith = "jobs:\n  rust:\n    steps:\n      - uses: a/b@v1\n        with:\n          x: 1\n      - run: cargo test\n";
  assert.deepEqual(ciRunSteps(usesWith).map((s) => s.command), ["cargo test"]);
});

test("FULL runs each CI step once, cheapest first, nextest without fail-fast, the E2E last", () => {
  const steps = fullSteps(ciRunSteps(WORKFLOW));
  assert.deepEqual(
    steps.map((s) => s.command),
    [
      "cd frontend && pnpm install --frozen-lockfile",
      "cd frontend && pnpm run lint",
      "node --disable-warning=ExperimentalWarning --test 'scripts/*/test/*.test.mjs'",
      "cd frontend && pnpm test",
      "make types-check",
      "cargo nextest run --workspace --no-fail-fast",
      "cd frontend && pnpm exec playwright install chromium",
      "export PDO_SKIP_FRONTEND_BUILD=1; cd frontend && pnpm run e2e",
    ],
  );
  assert.deepEqual(steps[3], { name: "vitest", command: VITEST, reason: "not in CI" });
  assert.equal(steps[5].reason, "CI rust");
});

test("a sharded suite is replayed whole, once; any other expression is refused", () => {
  const sharded = `jobs:
  rust:
    strategy:
      matrix:
        shard: [1, 2]
    steps:
      - run: cargo nextest run --workspace --partition hash:\${{ matrix.shard }}/2
        env:
          PDO_SKIP_FRONTEND_BUILD: "1"
  vitest:
    steps:
      - run: cd frontend && pnpm test --shard=\${{ matrix.shard }}/2
  e2e:
    steps:
      - run: cd frontend && pnpm run e2e --shard=\${{ matrix.shard }}/2
        env:
          PDO_SKIP_FRONTEND_BUILD: "1"
`;
  assert.deepEqual(fullSteps(ciRunSteps(sharded)).map((s) => s.command), [
    "node --disable-warning=ExperimentalWarning --test 'scripts/*/test/*.test.mjs'",
    "cd frontend && pnpm test",
    // The smoke step reads the UI of the binary nextest built: the skip is the runner's.
    "cargo nextest run --workspace --no-fail-fast",
    "export PDO_SKIP_FRONTEND_BUILD=1; cd frontend && pnpm run e2e",
  ]);
  const other = "jobs:\n  rust:\n    steps:\n      - run: cargo test --features \${{ matrix.feature }}\n";
  assert.throws(() => fullSteps(ciRunSteps(other)), /expression/);
});

test("on the repository's CI: every declared step, E2E included, each once", () => {
  const commands = fullSteps(ciRunSteps(CI)).map((s) => s.command);
  for (const expected of [
    // The executables the installed-extension tests install: nextest builds no example.
    "cargo build --workspace --examples",
    "cargo nextest run --workspace --no-fail-fast",
    "cargo test --workspace --doc",
    "make types-check",
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo fmt --all --check",
    "bash tests/smoke.sh",
    "cd frontend && pnpm run typecheck",
    "cd frontend && pnpm run lint",
    "cd frontend && pnpm run build",
    "cd frontend && pnpm test",
    "cd frontend && pnpm exec playwright install chromium",
    "export PDO_SKIP_FRONTEND_BUILD=1; cd frontend && pnpm run e2e",
  ]) {
    assert.ok(commands.includes(expected), `missing: ${expected}`);
  }
  assert.equal(new Set(commands).size, commands.length);
  assert.ok(commands.indexOf("cd frontend && pnpm run typecheck") < commands.indexOf("cargo nextest run --workspace --no-fail-fast"));
  assert.ok(commands.indexOf("cargo nextest run --workspace --no-fail-fast") < commands.indexOf("bash tests/smoke.sh"));
  assert.equal(commands.at(-1), "export PDO_SKIP_FRONTEND_BUILD=1; cd frontend && pnpm run e2e");
});

test("on the repository's CI: vitest is a step of its own job, listed once", () => {
  const vitest = fullSteps(ciRunSteps(CI)).filter((s) => s.command === VITEST);
  assert.deepEqual(vitest.map((s) => s.reason), ["CI vitest"]);
});
