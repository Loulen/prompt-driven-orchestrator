import { test, expect } from "./instance";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { openPipelineForEdit, E2E_HOME } from "./helpers";

// Layer 3b — #24 drag-no-teleport fix.
// Asserts that dragging a node in EditCanvas updates the node's CSS transform
// on intermediate frames (not only at drop), proving xyflow's controlled state
// is wired through onNodesChange.

const PIPELINE_NAME = `e2e-drag-teleport-${process.pid}-${Date.now()}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059): a file seeded
// under `<repo>/.pdo/pipelines` never reaches the list.
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);
const PROMPTS_DIR = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.prompts`);

// Post-refonte schema (ADR-0011): a valid pipeline needs exactly one `start`
// (zero inputs, one `user_prompt` output) and one `end` (one `result` input,
// zero outputs), plus a `name` on every node — otherwise the daemon rejects
// the YAML (400) and the edit canvas never opens. `dragger` is the node under
// test; start/end are placed off to the sides so the drag has clear space.
const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - { name: user_prompt, side: right }
    view: { x: 0, y: 200 }
  - id: dragger
    name: dragger
    type: agent
    isolated_worktree: false
    prompt_file: ${PIPELINE_NAME}.prompts/dragger.md
    inputs:
      - { name: in, side: left }
    outputs:
      - { name: out, side: right }
    view: { x: 200, y: 200 }
  - id: end
    name: End
    type: end
    inputs:
      - { name: result, side: left }
    view: { x: 500, y: 200 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: dragger, port: in }
  - source: { node: dragger, port: out }
    target: { node: end, port: result }
`;

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await fs.rm(PROMPTS_DIR, { recursive: true, force: true });
});

test("node CSS transform updates during drag, not only at drop (#24)", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });

  // Open the test pipeline into the edit canvas
  await openPipelineForEdit(page, PIPELINE_NAME);

  // Wait for the node to render inside the xyflow canvas
  const node = page.locator('.react-flow__node[data-id="dragger"]');
  await expect(node).toBeVisible({ timeout: 5_000 });

  // Capture the initial transform
  const initialTransform = await node.evaluate(
    (el) => getComputedStyle(el).transform || el.style.transform,
  );

  // Perform a slow drag via mouse events so intermediate frames fire
  await node.hover(); // Once it holds still: the canvas may still be fitting its view.
  const box = await node.boundingBox();
  if (!box) throw new Error("Node bounding box not found");

  const startX = box.x + box.width / 2;
  const startY = box.y + box.height / 2;
  const deltaX = 150;
  const deltaY = 80;

  await page.mouse.move(startX, startY);
  await page.mouse.down();

  // Move in small increments and collect intermediate transforms
  const intermediateTransforms: string[] = [];
  const steps = 5;
  for (let i = 1; i <= steps; i++) {
    await page.mouse.move(
      startX + (deltaX * i) / steps,
      startY + (deltaY * i) / steps,
    );
    // As drawn: two frames later, whatever React had to do is done.
    const t = await node.evaluate(
      (el) =>
        new Promise<string>((seen) =>
          requestAnimationFrame(() => requestAnimationFrame(() => seen(getComputedStyle(el).transform || el.style.transform))),
        ),
    );
    intermediateTransforms.push(t);
  }

  await page.mouse.up();

  // The key assertion: the card is somewhere else at each step. Without onNodesChange wired up,
  // xyflow would put it back at its first position on every render (the "teleport" bug).
  expect(new Set([initialTransform, ...intermediateTransforms]).size).toBeGreaterThanOrEqual(steps);

  // Also verify the final position differs from the start
  const finalTransform = await node.evaluate(
    (el) => getComputedStyle(el).transform || el.style.transform,
  );
  expect(finalTransform).not.toEqual(initialTransform);
});
