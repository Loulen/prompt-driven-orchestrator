// The build environment of the steps of `make test`, about `PDO_SKIP_FRONTEND_BUILD`
// (crates/pdo/build.rs, source 2: the Rust compiles without the UI, a debug
// placeholder page instead). Pure: each helper returns `{ env, note }`, a copy of
// the input env and the one line to print (or null), never touching the input.

const SKIP = "PDO_SKIP_FRONTEND_BUILD";
// The steps that need or install the frontend's dependencies (lib/plan.mjs).
const FRONTEND_STEPS = new Set(["frontend deps", "typecheck", "lint", "vitest"]);

const isSet = (value) => value !== undefined && value !== "";

/**
 * UNIT and INTEGRATION: a plan without a frontend step builds the Rust without the UI,
 * so a worktree without `frontend/node_modules` still compiles. A value the
 * caller set is kept as is.
 */
function partialBuildEnv(plan, env) {
  const copy = { ...env };
  const frontend = plan.steps.some((step) => FRONTEND_STEPS.has(step.name));
  if (!plan.steps.length || frontend || isSet(env[SKIP])) return { env: copy, note: null };
  copy[SKIP] = "1";
  return {
    env: copy,
    note: `    build: ${SKIP}=1 (no frontend step): the Rust builds without the UI, a debug placeholder page instead`,
  };
}

/**
 * FULL: an inherited skip is removed, since FULL installs the frontend
 * dependencies and its smoke step checks the built UI (the E2E step sets its own).
 * `PDO_FRONTEND_DIST` is kept: it embeds a real UI.
 */
function fullBuildEnv(env) {
  const { [SKIP]: inherited, ...rest } = env;
  return {
    env: rest,
    note: isSet(inherited)
      ? `    build: ${SKIP} removed: the smoke step checks the built UI (FULL installs the frontend dependencies)`
      : null,
  };
}

/** The env of the steps of `plan` at `level`, and the line to print about it. */
export function buildEnv(level, plan, env) {
  return level === "FULL" ? fullBuildEnv(env) : partialBuildEnv(plan, env);
}
