import { test, expect, type Page, type Route } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { cleanupRuns, runMultipart, E2E_HOME } from "./helpers";

// Layer 3b: archiving a Run from its row (CORE-773). A finished Run leaves in
// one click, without a dialog: its row waits (a spinner, « archiving »), the
// status bar counts the operation, then a message says the end and « Show »
// opens Archived. A failure gives the row back with the daemon's message. A
// live Run keeps the confirmation of « Stop and archive », on the kit's
// ConfirmDialog with `closeOnConfirm` (CORE-378).
//
// The archive command is held in the browser (`page.route`) until the spec
// has looked at the waiting row, then let through to the real daemon.

const PIPELINE_NAME = `e2e-archive-confirm-${process.pid}-${Date.now()}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059).
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);
const LIVE_NAME = `${PIPELINE_NAME}-live`;
const LIVE_PATH = path.join(PIPELINE_DIR, `${LIVE_NAME}.yaml`);
// Start wired straight to End: the Run completes as soon as it starts.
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

// The daemon's agent stub sleeps: this Run stays live until it is stopped.
const LIVE_YAML = `name: ${LIVE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
    view: { x: 0, y: 100 }
  - id: sleeper
    name: Sleeper
    type: agent
    isolated_worktree: false
    prompt_file: ${LIVE_NAME}.prompts/sleeper.md
    inputs:
      - name: in
    outputs:
      - name: out
    view: { x: 150, y: 100 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
    view: { x: 300, y: 100 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: sleeper, port: in }
  - source: { node: sleeper, port: out }
    target: { node: end, port: result }
`;

const createdRunIds: string[] = [];

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
  await fs.writeFile(LIVE_PATH, LIVE_YAML);
  await fs.mkdir(path.join(PIPELINE_DIR, `${LIVE_NAME}.prompts`), { recursive: true });
  await fs.writeFile(path.join(PIPELINE_DIR, `${LIVE_NAME}.prompts`, "sleeper.md"), "Wait.\n");
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await fs.rm(LIVE_PATH, { force: true });
  await fs.rm(path.join(PIPELINE_DIR, `${LIVE_NAME}.prompts`), { recursive: true, force: true });
  await cleanupRuns(...createdRunIds);
});

async function runStatus(page: Page, baseURL: string, runId: string): Promise<string> {
  const resp = await page.request.get(`${baseURL}/runs/${runId}`);
  expect(resp.status()).toBe(200);
  return (await resp.json()).status;
}

/** A completed Run, made through the API. */
async function completedRun(page: Page, baseURL: string): Promise<string> {
  const resp = await page.request.post(`${baseURL}/runs`, {
    multipart: runMultipart({ pipeline: PIPELINE_NAME, input: "archive me" }),
  });
  expect(resp.status()).toBe(201);
  const { run_id } = await resp.json();
  createdRunIds.push(run_id);
  await expect.poll(() => runStatus(page, baseURL, run_id), { timeout: 10_000 }).toBe("completed");
  return run_id;
}

function rowOf(page: Page, runId: string) {
  return page.locator(`[data-run-row="${runId}"]`);
}

/** Hover the row of `runId` and hand back its Archive button. */
async function archiveButton(page: Page, runId: string) {
  const row = rowOf(page, runId);
  await expect(row).toBeVisible({ timeout: 10_000 });
  await row.hover();
  const button = row.getByTestId("archive-run-button");
  await expect(button).toBeVisible();
  return button;
}

/** The archive command of `runId`, held until the returned function lets it go. */
async function holdArchive(page: Page, runId: string): Promise<() => Promise<void>> {
  let held: Route | undefined;
  let arrived!: () => void;
  const reached = new Promise<void>((res) => (arrived = res));
  await page.route(`**/runs/${runId}/commands`, async (route) => {
    if (route.request().method() !== "POST") return route.continue();
    held = route;
    arrived();
  });
  return async () => {
    await reached;
    await held!.continue();
  };
}

test("one click archives a finished Run: its row waits, a message says the end, « Show » opens Archived", async ({ page, baseURL }) => {
  await page.goto("/");
  await expect(page.getByLabel(/^Daemon: connected/)).toBeVisible({ timeout: 10_000 });
  const runId = await completedRun(page, baseURL!);
  const row = rowOf(page, runId);

  const button = await archiveButton(page, runId);
  const release = await holdArchive(page, runId);
  await button.click();

  // No dialog; the row waits and the status bar counts the operation.
  await expect(row).toHaveAttribute("data-archiving", "true");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(row.getByTestId("run-archiving")).toHaveText("archiving");
  await expect(page.getByTestId("daemon-ops-ring")).toBeVisible();
  // Hovered still: the spinner shows in place of the ring, the button spins at full strength.
  await expect(row.getByTestId("run-archiving-spinner")).toBeVisible();
  await expect(row.locator(".lp-lead .lp-mark__box")).toBeHidden();
  await expect(button).toHaveAttribute("aria-busy", "true");
  await expect(button).toHaveCSS("opacity", "1");

  await release();
  await expect(page.getByTestId("toast-success")).toContainText("1 run archived");
  await expect.poll(() => runStatus(page, baseURL!, runId), { timeout: 10_000 }).toBe("archived");
  await expect(row).toHaveCount(0, { timeout: 10_000 });
  await expect(page.getByTestId("toast-success")).toHaveCount(1);

  await page.getByRole("button", { name: "Show" }).click();
  await expect(page.getByTestId("run-archived-chevron")).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByTestId("run-archived-section")).toBeInViewport();
  await expect(row).toBeVisible({ timeout: 10_000 });
});

test("a failed archive gives the row back and says the daemon's message in a toast", async ({ page, baseURL }) => {
  await page.goto("/");
  await expect(page.getByLabel(/^Daemon: connected/)).toBeVisible({ timeout: 10_000 });
  const runId = await completedRun(page, baseURL!);

  const button = await archiveButton(page, runId);
  await page.route(`**/runs/${runId}/commands`, (route) =>
    route.request().method() === "POST"
      ? route.fulfill({
          status: 409,
          contentType: "application/json",
          body: JSON.stringify({ error: "worktree is locked by another git process" }),
        })
      : route.continue(),
  );
  await button.click();

  await expect(page.getByTestId("toast-error")).toContainText("worktree is locked by another git process");
  const row = rowOf(page, runId);
  await expect(row).not.toHaveAttribute("data-archiving");
  await expect(row.getByTestId("run-status-dot")).toBeAttached();
  expect(await runStatus(page, baseURL!, runId)).toBe("completed");
});

test("« Stop and archive » asks for the Run's id, closes as it is sent, then says the end", async ({ page, baseURL }) => {
  await page.goto("/");
  await expect(page.getByLabel(/^Daemon: connected/)).toBeVisible({ timeout: 10_000 });
  const resp = await page.request.post(`${baseURL}/runs`, {
    multipart: runMultipart({ pipeline: LIVE_NAME, input: "stop me" }),
  });
  expect(resp.status()).toBe(201);
  const { run_id: runId } = await resp.json();
  createdRunIds.push(runId);
  await expect.poll(() => runStatus(page, baseURL!, runId), { timeout: 10_000 }).toBe("running");

  const row = rowOf(page, runId);
  await expect(row).toBeVisible({ timeout: 10_000 });
  await row.hover();
  await row.getByTestId("run-row-menu").click();
  await expect(page.getByTestId("run-menu-cleanup")).toHaveText(/Stop and archive/);
  await page.getByTestId("run-menu-cleanup").click();
  const dialog = page.getByTestId("cleanup-confirm-modal");
  await expect(dialog).toContainText(runId);
  const confirm = dialog.getByTestId("cleanup-confirm-button");
  await expect(confirm).toBeDisabled();
  await dialog.getByTestId("cleanup-confirm-input").fill(runId.slice(-7));
  await expect(confirm).toBeEnabled({ timeout: 10_000 });

  const release = await holdArchive(page, runId);
  await confirm.click();
  await expect(dialog).toBeHidden();
  await expect(row).toHaveAttribute("data-archiving", "true");
  await release();
  await expect(page.getByTestId("toast-success")).toContainText("1 run archived", { timeout: 15_000 });
  await expect.poll(() => runStatus(page, baseURL!, runId), { timeout: 10_000 }).toBe("archived");
});
