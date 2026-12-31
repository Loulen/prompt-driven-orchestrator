import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { cleanupRuns, E2E_HOME, E2E_TARGET_REPO, pickPipeline } from "./helpers";

// Layer 3b — New Run and a surface under the top bar (Settings, Stats, the Marketplace)
// open together: the last one opened is in front, takes the clicks and Escape, and the
// Run launched from there shows. jsdom applies neither `inert` nor the stacking, so this
// can only be pinned here.

const PIPELINE_NAME = `e2e-new-run-over-${process.pid}-${Date.now()}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059).
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);

// Start → End only: nothing spawns, the run completes on its own.
const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - { name: user_prompt, side: bottom }
    view: { x: 100, y: 0 }
  - id: end
    name: End
    type: end
    inputs:
      - { name: result, side: top }
    view: { x: 100, y: 200 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: end, port: result }
`;

const SURFACES = [
  { name: "Settings", icon: "open-settings", surface: "settings-surface" },
  { name: "Stats", icon: "open-stats", surface: "stats-modal" },
  { name: "Marketplace", icon: "open-marketplace", surface: "marketplace-surface" },
] as const;

const createdRunIds: string[] = [];

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await cleanupRuns(...createdRunIds);
});

async function openApp(page: Page) {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
}

/** Fill New Run and launch it; the id of the Run created. */
async function launch(page: Page): Promise<string> {
  await page.getByTestId("target-repo-input").fill(E2E_TARGET_REPO);
  await pickPipeline(page, PIPELINE_NAME);
  await page.getByPlaceholder(/free-text prompt/i).fill("e2e new run over a surface");
  const [response] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/runs") && r.request().method() === "POST"),
    page.getByTestId("launch-button").click(),
  ]);
  const { run_id: runId } = (await response.json()) as { run_id: string };
  createdRunIds.push(runId);
  return runId;
}

const newRun = (page: Page) => page.getByTestId("new-run-modal");

/** Type a Run name of one's own. Retried: the instance settings, landing late, turn the auto-naming on. */
async function typeRunName(page: Page, name: string) {
  const field = page.getByTestId("run-name-input");
  await expect(async () => {
    await page.getByTestId("auto-name-checkbox").uncheck({ timeout: 1_000 });
    await field.fill(name, { timeout: 1_000 });
    await expect(field).toHaveValue(name, { timeout: 500 });
  }).toPass({ timeout: 10_000 });
}

for (const { name, icon, surface } of SURFACES) {
  test(`New Run over ${name}: usable, Escape closes it alone, and the Run launched shows`, async ({ page }) => {
    await openApp(page);
    await page.getByTestId(icon).click();
    await expect(page.getByTestId(surface)).toBeVisible();

    // A real click: Playwright refuses it when something lies over the button.
    await page.getByTestId("topbar-new-run").click();
    await page.getByTestId("new-run-cancel").click();
    await expect(newRun(page)).toHaveCount(0);
    await expect(page.getByTestId(surface)).toBeVisible();

    await page.getByTestId("topbar-new-run").click();
    await expect(newRun(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(newRun(page)).toHaveCount(0);
    await expect(page.getByTestId(surface)).toBeVisible();

    await page.getByTestId("topbar-new-run").click();
    const runId = await launch(page);
    await expect(newRun(page)).toHaveCount(0);
    await expect(page.getByTestId(surface)).toHaveCount(0);
    await expect(page).toHaveURL(new RegExp(`#/runs/${runId}`));
  });
}

test("a Run launched over unsaved Settings: kept, Settings stays; discarded, the Run shows", async ({ page }) => {
  await openApp(page);
  await page.getByTestId("open-settings").click();
  const ttl = page.getByTestId("setting-reaper-ttl");
  const before = await ttl.inputValue();
  const typed = before === "4321" ? "4322" : "4321";
  await ttl.fill(typed);

  await page.getByTestId("topbar-new-run").click();
  const kept = await launch(page);
  await page.getByTestId("settings-confirm-keep").click();
  await expect(ttl).toHaveValue(typed);
  await expect(page).not.toHaveURL(new RegExp(kept));

  await page.getByTestId("topbar-new-run").click();
  const shown = await launch(page);
  await page.getByTestId("settings-confirm-discard").click();
  await expect(page.getByTestId("settings-surface")).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`#/runs/${shown}`));
  // The first one was created all the same: it is in the list.
  await expect(page.locator(`[data-run-row="${kept}"]`)).toBeVisible();
});

test("« Manage staging profiles » over New Run: closed by Escape, its ✕ or the gear, it gives New Run back", async ({ page }) => {
  await openApp(page);
  await page.getByTestId("topbar-new-run").click();
  await typeRunName(page, "typed before Settings");
  const settings = page.getByTestId("settings-surface");

  const closings: [string, () => Promise<void>][] = [
    // At once: the key must not reach New Run, still focused a moment ago.
    ["Escape", () => page.keyboard.press("Escape")],
    ["its ✕", () => settings.getByRole("button", { name: "Close settings" }).click()],
    ["the gear", () => page.getByTestId("open-settings").click()],
  ];
  for (const [how, close] of closings) {
    await test.step(how, async () => {
      await page.getByTestId("new-run-manage-staging-profiles").click();
      await expect(settings).toBeVisible();
      await close();
      await expect(settings).toHaveCount(0);
      await expect(newRun(page)).toBeVisible();
      await expect(page.getByTestId("run-name-input")).toHaveValue("typed before Settings");
      // The focus is back in New Run.
      await expect(newRun(page).locator(":focus")).toHaveCount(1);
    });
  }

  await page.keyboard.press("Escape");
  await expect(newRun(page)).toHaveCount(0);
});
