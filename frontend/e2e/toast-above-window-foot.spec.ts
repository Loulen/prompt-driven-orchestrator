import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { cleanupRuns, E2E_HOME, E2E_TARGET_REPO, pickPipeline, runMultipart } from "./helpers";

// Layer 3b — CORE-704: while a window is open, the messages sit above its footer
// and never take the clicks meant for its buttons. jsdom lays nothing out, so where
// they really are can only be pinned here. The clicks are by coordinates:
// `locator.click()` would wait for the message to leave and pass without the fix.

const PIPELINE_NAME = `e2e-toast-foot-${process.pid}-${Date.now()}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059).
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);
// Start wired straight to End: nothing spawns, the Run completes on its own.
const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
    view: { x: 0, y: 100 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
    view: { x: 300, y: 100 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: end, port: result }
`;

/** Between the messages and the footer, in CSS px. */
const GAP = 8;

const createdRunIds: string[] = [];

test.use({ viewport: { width: 1440, height: 900 }, permissions: ["clipboard-read", "clipboard-write"] });

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await cleanupRuns(...createdRunIds);
});

const newRun = (page: Page) => page.getByTestId("new-run-modal");
const message = (page: Page) => page.getByTestId("toast-info").filter({ hasText: "Run id copied" });

/** The app at `scale` %, with one Run in its list. */
async function openApp(page: Page, baseURL: string, scale: number): Promise<string> {
  await page.addInitScript((s) => localStorage.setItem("pdo.ui.scale", s), String(scale));
  await page.goto("/");
  await expect(page.getByLabel(/^Daemon: connected/)).toBeVisible({ timeout: 10_000 });
  const response = await page.request.post(`${baseURL}/runs`, {
    multipart: runMultipart({ pipeline: PIPELINE_NAME, input: "copy my id" }),
  });
  expect(response.status()).toBe(201);
  const { run_id: runId } = (await response.json()) as { run_id: string };
  createdRunIds.push(runId);
  return runId;
}

/** Copy the id of `runId` from its row, and keep the message: held as by a pointer
 *  over it, so that a slow machine does not see it leave after its 6 s. */
async function copyRunId(page: Page, runId: string) {
  const row = page.locator(`[data-run-row="${runId}"]`);
  await expect(row).toBeVisible({ timeout: 10_000 });
  await row.hover();
  await row.getByTestId("run-row-menu").click();
  await page.getByTestId("run-menu-copy-id").click();
  await expect(message(page)).toBeVisible();
  await message(page).dispatchEvent("pointerover");
}

const stackBottom = (page: Page) => page.locator(".d-toasts").evaluate((el) => el.getBoundingClientRect().bottom);

/** The room between the messages and the footer of New Run, in screen px. */
const room = async (page: Page) => {
  const foot = await newRun(page)
    .locator(".d-frame__foot")
    .evaluate((el) => el.getBoundingClientRect().top);
  return foot - (await stackBottom(page));
};

for (const scale of [100, 120]) {
  test(`UI scale ${scale} %: Run answers at the first click under a message, New Run expanded`, async ({ page, baseURL }) => {
    const runId = await openApp(page, baseURL!, scale);
    await copyRunId(page, runId);

    await page.getByTestId("topbar-new-run").click();
    await newRun(page).getByTestId("modal-expand").click();
    await page.getByTestId("target-repo-input").fill(E2E_TARGET_REPO);
    await pickPipeline(page, PIPELINE_NAME);
    await page.getByPlaceholder(/free-text prompt/i).fill("e2e run under a message");
    const run = page.getByTestId("launch-button");
    await expect(run).toBeEnabled();

    await expect(message(page)).toBeVisible();
    const box = (await run.boundingBox())!;
    const [launched] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith("/runs") && r.request().method() === "POST", { timeout: 10_000 }),
      page.mouse.click(box.x + box.width / 2, box.y + box.height / 2),
    ]);
    createdRunIds.push(((await launched.json()) as { run_id: string }).run_id);
    await expect(newRun(page)).toHaveCount(0);
  });

  test(`UI scale ${scale} %: a message follows the footer of New Run, then goes back to its place`, async ({ page, baseURL }) => {
    const runId = await openApp(page, baseURL!, scale);
    await copyRunId(page, runId);
    const resting = await stackBottom(page);
    const above = () => expect.poll(async () => Math.abs((await room(page)) - (GAP * scale) / 100)).toBeLessThan(1);

    await page.getByTestId("topbar-new-run").click();
    await expect(newRun(page)).toBeVisible();
    await above();
    const expand = newRun(page).getByTestId("modal-expand");
    await expand.click();
    await expect(newRun(page)).toHaveAttribute("data-maximised", "");
    await above();
    await expand.click();
    await expect(newRun(page)).not.toHaveAttribute("data-maximised");
    await above();

    await page.getByTestId("new-run-cancel").click();
    await expect(newRun(page)).toHaveCount(0);
    await expect(message(page)).toBeVisible();
    await expect.poll(async () => Math.abs((await stackBottom(page)) - resting)).toBeLessThan(1);
  });
}
