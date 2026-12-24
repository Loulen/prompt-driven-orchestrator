import { test, expect } from "./instance";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { confirmSaveVersion, openPipelineForEdit, E2E_HOME } from "./helpers";

// Layer 3b — UI witness for Bug E (#17). Without the daemon-side fix, edits
// would be wiped by the broadcast/reload cycle: the daemon's PUT triggers a
// watcher event, the frontend reloads from disk, and any keystrokes typed
// between the save and the broadcast are erased.

const PIPELINE_NAME = `e2e-edit-self-write-${process.pid}-${Date.now()}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059), not in the
// repo: a file seeded under `<repo>/.pdo/pipelines` never reaches the list.
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);
/** A file the test writes last, to know that the watcher is done with the ones before. */
const AFTER = `e2e-written-after-${process.pid}-${Date.now()}`;
const AFTER_PATH = path.join(PIPELINE_DIR, `${AFTER}.yaml`);
const PROMPTS_DIR = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.prompts`);

// `prompt_file` follows the convention save_pipeline writes to (`<id>.prompts/<node>.md`)
// so the GET roundtrip can read back what the PUT wrote.
// Post-refonte schema (ADR-0011): every pipeline needs exactly one `start`
// (zero inputs, one `user_prompt` output) and one `end` (one `result` input,
// zero outputs), and each node carries a `name`. A seed missing these is
// rejected by the daemon parser (400 "missing field"), so the GET that opens
// the tab silently fails and no edit canvas ever appears.
const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - { name: user_prompt, side: right }
    view: { x: 0, y: 100 }
  - id: alpha
    name: alpha
    type: agent
    isolated_worktree: false
    prompt_file: ${PIPELINE_NAME}.prompts/alpha.md
    inputs:
      - { name: in, side: left }
    outputs:
      - { name: out, side: right }
    view: { x: 200, y: 100 }
  - id: beta
    name: beta
    type: agent
    isolated_worktree: false
    prompt_file: ${PIPELINE_NAME}.prompts/beta.md
    inputs:
      - { name: in, side: left }
    outputs:
      - { name: out, side: right }
    view: { x: 400, y: 100 }
  - id: end
    name: End
    type: end
    inputs:
      - { name: result, side: left }
    view: { x: 600, y: 100 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: alpha, port: in }
  - source: { node: alpha, port: out }
    target: { node: beta, port: in }
  - source: { node: beta, port: out }
    target: { node: end, port: result }
`;

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await fs.rm(AFTER_PATH, { force: true });
  await fs.rm(PROMPTS_DIR, { recursive: true, force: true });
});

test("post-save keystrokes survive the broadcast cycle (#17)", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });

  await openPipelineForEdit(page, PIPELINE_NAME);
  await page.getByText("alpha", { exact: true }).first().click();

  const promptArea = page.getByTestId("node-prompt-input");
  await expect(promptArea).toBeVisible();

  // First edit + explicit save (auto-save removed in #35).
  await promptArea.fill("MARKER_A");
  await page.getByTestId("save-button").click();
  await confirmSaveVersion(page);

  // Second edit, in the danger window between the daemon's write and what its watcher would say.
  await promptArea.fill("MARKER_A_then_MARKER_B");

  // Explicit save again. The watcher says what it saw in the order it saw it: once the page lists a
  // file written after the save, whatever it had to say of the save has been said.
  await page.getByTestId("save-button").click();
  await confirmSaveVersion(page);
  await fs.writeFile(AFTER_PATH, SEED_YAML.replace(`name: ${PIPELINE_NAME}`, `name: ${AFTER}`));
  await expect(page.getByText(AFTER)).toBeVisible();

  await expect(promptArea).toHaveValue("MARKER_A_then_MARKER_B");

  // Persistence: the explicit save flushed MARKER_B to disk.
  await page.reload();
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  await openPipelineForEdit(page, PIPELINE_NAME);
  await page.getByText("alpha", { exact: true }).first().click();

  const reloaded = page.getByTestId("node-prompt-input");
  await expect(reloaded).toHaveValue("MARKER_A_then_MARKER_B");
});
