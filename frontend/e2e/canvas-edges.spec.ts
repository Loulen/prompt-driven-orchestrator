import { test, expect, type Page } from "@playwright/test";
import { confirmSaveVersion, openPipelineForEdit, E2E_HOME } from "./helpers";
import * as fs from "node:fs/promises";
import * as path from "node:path";

// Layer 3b — the edges of the canvas (CORE-88): renaming a wired output applies
// on validation only, its edges and the downstream inputs follow, and a broken
// edge is deleted from the canvas. The canvas at any zoom: browser-only/canvas-zoom.

const PIPELINE_NAME = `e2e-rim-zoom-${process.pid}-${Date.now()}`;
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);
const PROMPTS_DIR = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.prompts`);

const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
    view: { x: -300, y: 0 }
  - id: designer
    name: designer
    type: agent
    isolated_worktree: false
    outputs:
      - name: spec
      - name: verdict
    view: { x: 0, y: 0 }
  - id: builder
    name: builder
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
    view: { x: 420, y: -120 }
  - id: reviewer
    name: reviewer
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
    view: { x: 420, y: 160 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
    outputs: []
    view: { x: 800, y: 0 }
edges:
  - source: { node: designer, port: spec }
    target: { node: builder, port: spec }
  - source: { node: designer, port: spec }
    target: { node: reviewer, port: spec }
  - source: { node: start, port: user_prompt }
    target: { node: designer, port: user_prompt }
`;

test.beforeAll(async () => {
  await fs.mkdir(PROMPTS_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
  for (const id of ["designer", "builder", "reviewer"]) {
    await fs.writeFile(path.join(PROMPTS_DIR, `${id}.md`), `Do ${id}.\n`);
  }
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await fs.rm(PROMPTS_DIR, { recursive: true, force: true });
});

async function open(page: Page) {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  await openPipelineForEdit(page, PIPELINE_NAME);
  await expect(page.locator('.react-flow__node[data-id="designer"]')).toBeVisible({ timeout: 5_000 });
}

test("renaming a wired output applies on validation, its edges and inputs follow", async ({ page }) => {
  await open(page);
  await page.locator('.react-flow__node[data-id="designer"]').click();
  // Outside a Run, no « Run » tab: the edition is open at once.
  await expect(page.getByTestId("inspector-tab-run")).toHaveCount(0);

  const field = page.getByTestId("output-port-card-spec").getByLabel("Port name");
  await field.fill("spec-v2");
  // Nothing moves while typing.
  await expect(page.getByTestId("edge-output-label-e-0-spec")).toBeVisible();
  await expect(page.getByTestId("port-rename-pending")).toContainText("2 edges follow");
  // Under the card, as in the design, not in its head.
  await expect(page.getByTestId("output-port-notices-spec").getByTestId("port-rename-pending")).toBeVisible();
  await field.press("Enter");

  await expect(page.getByTestId("edge-output-label-e-0-spec-v2")).toBeVisible();
  await expect(page.getByTestId("edge-output-label-e-1-spec-v2")).toBeVisible();
  // The inspector narrowed the canvas the graph was fitted to: fit it again,
  // or the downstream cards stay under the pane.
  await page.getByRole("button", { name: "Fit view" }).click();
  for (const id of ["builder", "reviewer"]) {
    await page.locator(`.react-flow__node[data-id="${id}"]`).click();
    await expect(page.getByTestId("inspector-pane-edit")).toContainText("spec-v2");
  }

  // A name the node already has is refused, the old one stays.
  await page.locator('.react-flow__node[data-id="designer"]').click();
  const again = page.getByTestId("output-port-card-spec-v2").getByLabel("Port name");
  await again.fill("verdict");
  await again.press("Enter");
  await expect(page.getByTestId("port-rename-refusal")).toContainText("\"verdict\" is taken");
  await again.press("Escape");
  await expect(page.getByTestId("output-port-card-spec-v2")).toBeVisible();
});

test("a broken edge is deleted from the canvas, and its lint goes with the save", async ({ page }) => {
  const name = `${PIPELINE_NAME}-broken`;
  const file = path.join(PIPELINE_DIR, `${name}.yaml`);
  const prompts = path.join(PIPELINE_DIR, `${name}.prompts`);
  await fs.mkdir(prompts, { recursive: true });
  await fs.writeFile(
    file,
    SEED_YAML.replace(`name: ${PIPELINE_NAME}`, `name: ${name}`) +
      `  - source: { node: reviewer, port: draft }\n    target: { node: end, port: result }\n`,
  );
  for (const id of ["designer", "builder", "reviewer"]) {
    await fs.writeFile(path.join(prompts, `${id}.md`), `Do ${id}.\n`);
  }
  try {
    await page.goto("/");
    await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
    await openPipelineForEdit(page, name);
    const lint = page.getByTestId("lint-banner").getByText(/port 'draft'/);
    await expect(lint).toHaveCount(1);

    await expect(page.getByTestId("edge-broken-label-e-3")).toContainText("draft · port absent");
    await page.getByTestId("edge-broken-delete-e-3").click();
    await expect(page.getByTestId("edge-broken-label-e-3")).toHaveCount(0);
    await page.getByTestId("save-button").click();
    await confirmSaveVersion(page);

    await expect(lint).toHaveCount(0);
    expect(await fs.readFile(file, "utf8")).not.toContain("draft");
  } finally {
    await fs.rm(file, { force: true });
    await fs.rm(prompts, { recursive: true, force: true });
  }
});
