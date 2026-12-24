import { test, expect } from "@playwright/test";
import { openPipelineForEdit, E2E_HOME } from "./helpers";
import * as fs from "node:fs/promises";
import * as path from "node:path";

// Layer 5 — review-loop E2E (refs #52, ADR-0011).
//
// Post-canvas-refonte a loop is a named `loops:` region (NOT a `type: loop`
// node): a ≥2-member bounded region draws a translucent box whose header reads
// `↻ max N` while editing and `↻ i/N` during a run. This seeds
// start → implementer → reviewer → end with a reviewer→implementer back-edge
// (verdict ≠ PASS) and a reviewer→end exit (verdict = PASS), wrapped in a
// bounded region over [implementer, reviewer]. It verifies the region renders
// with its counter in edit mode; its laps: journeys/review-loop.

const PIPELINE_NAME = `e2e-loop-review-${process.pid}-${Date.now()}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059), not in the
// repo: a file seeded under `<repo>/.pdo/pipelines` never reaches the list.
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);

const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - { name: user_prompt, side: bottom }
    view: { x: 0, y: 0 }
  - id: impl1
    name: implementer
    type: agent
    isolated_worktree: false
    inputs:
      - { name: in, side: left }
    outputs:
      - { name: out, side: right }
    view: { x: 200, y: 160 }
  - id: reviewer
    name: reviewer
    type: agent
    isolated_worktree: false
    inputs:
      - { name: in, side: left }
    outputs:
      - name: review
        side: right
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL]
    view: { x: 460, y: 160 }
  - id: end
    name: End
    type: end
    inputs:
      - { name: result, side: left }
    view: { x: 720, y: 0 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: impl1, port: in }
  - source: { node: impl1, port: out }
    target: { node: reviewer, port: in }
  - source: { node: reviewer, port: review }
    target: { node: impl1, port: in }
    when:
      verdict: { neq: PASS }
  - source: { node: reviewer, port: review }
    target: { node: end, port: result }
    when:
      verdict: { eq: PASS }
loops:
  - id: review-loop
    kind: bounded
    members: [impl1, reviewer]
    max_iter: 5
`;

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
});

test("loop region renders in edit mode with max-iter counter", async ({
  page,
}) => {
  const consoleErrors: string[] = [];
  page.on("console", (msg) => {
    if (msg.type() === "error") consoleErrors.push(msg.text());
  });

  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({
    timeout: 10_000,
  });

  // Open the template into the edit canvas via the Library tab (post-refonte).
  await openPipelineForEdit(page, PIPELINE_NAME);

  // The bounded region over [implementer, reviewer] renders as a box; its header
  // shows the idle `↻ max 5` counter.
  const region = page.getByTestId("loop-region");
  await expect(region).toBeVisible({ timeout: 5_000 });
  const header = page.getByTestId("loop-region-header");
  await expect(header).toBeVisible({ timeout: 3_000 });
  await expect(header).toContainText("max 5");

  // Members render.
  await expect(page.getByText("implementer", { exact: true }).first()).toBeVisible({
    timeout: 3_000,
  });
  await expect(page.getByText("reviewer", { exact: true }).first()).toBeVisible({
    timeout: 3_000,
  });

  // Ignore transient resource 404s — cross-spec fixture churn (a sibling spec's
  // afterAll deleting its pipeline file while this page's list still references
  // it) surfaces as a network 404, which is harness noise, not a page error.
  expect(consoleErrors.filter((e) => !/Failed to load resource/.test(e))).toEqual([]);
});
