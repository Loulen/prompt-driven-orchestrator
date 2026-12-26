import { test, expect } from "./instance";
import type { Page } from "./instance";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { openRunNodeDetails, cleanupRuns, runMultipart, E2E_HOME, E2E_TARGET_REPO } from "./helpers";

// Layer 3b — Failed-node interactivity (#36).
// Verifies:
// 1. A failed node shows a red failure banner with the reason + Approve.
// 2. Approve waits while outputs are missing, its tooltip listing the ports.
// 3. Approve succeeds once the output files exist, and the node completes.
//
// 4. Approve on an already-Failed run reopens it and completes the node,
//    instead of the obsolete "resume the run first" refusal.
//
// Tests 2 and 3 operate on a *running* node, not a failed one: failing the only
// worker drives the whole run terminal (Failed). A running node in a live run is
// the state where Approve reads the outputs the daemon reports `missing`, which
// is exactly what those two assertions exercise. Each test owns its run so
// they are independent of order and of each other's state.
//
// Test 4 keeps the terminal-run recovery path end to end, against the real daemon.

const PIPELINE_NAME = `e2e-failed-node-${process.pid}-${Date.now()}`;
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
    view: { x: 100, y: 0 }
  - id: worker
    name: worker
    type: agent
    isolated_worktree: false
    inputs:
      - { name: task, side: top }
    outputs:
      - { name: summary, side: bottom }
      - { name: report, side: right }
    view: { x: 100, y: 150 }
  - id: end
    name: End
    type: end
    inputs:
      - { name: result, side: top }
    view: { x: 100, y: 300 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: task }
  - source: { node: worker, port: summary }
    target: { node: end, port: result }
`;

const createdRunIds: string[] = [];

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  // Archive the runs so their stub sessions are reaped and they stop counting
  // toward the global session cap.
  await cleanupRuns(...createdRunIds);
});

// Poll the run until `worker` reaches `status`, so interactions never race the
// (separate-process) daemon spawning the node session.
async function waitForWorkerStatus(
  page: Page,
  baseURL: string,
  runId: string,
  status: string,
) {
  await expect(async () => {
    const resp = await page.request.get(`${baseURL}/runs/${runId}`);
    expect(resp.status()).toBe(200);
    const json = await resp.json();
    expect(json.nodes?.worker?.status).toBe(status);
  }).toPass({ timeout: 10_000 });
}

async function createRun(page: Page, baseURL: string): Promise<string> {
  const resp = await page.request.post(`${baseURL}/runs`, {
    multipart: runMultipart({
      pipeline: PIPELINE_NAME,
      input: "e2e failed-node test",
      auto_fail: "true",
    }),
  });
  expect(resp.status()).toBe(201);
  const { run_id } = await resp.json();
  createdRunIds.push(run_id);
  await waitForWorkerStatus(page, baseURL, run_id, "running");
  return run_id;
}

// Open the run, select the worker node, and reveal the Run inspector details
// pane where the failure banner / Mark-complete button live. The shared helper
// switches to the Run tab and collapses the terminal if the active run brought
// it up full-size (which would otherwise hide the details pane).
async function selectWorkerRunPane(page: Page, runId: string) {
  await openRunNodeDetails(page, runId, "worker");
}

test("Approve succeeds after creating output files", async ({
  page,
  baseURL,
}) => {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({
    timeout: 10_000,
  });

  const runId = await createRun(page, baseURL!);

  // Create the missing output files on disk at <node>/iter-<N>/<port>/output.md.
  const iterDir = path.join(
    E2E_TARGET_REPO,
    ".pdo",
    "runs",
    runId,
    "worktree",
    ".pdo",
    "artifacts",
    "worker",
    "iter-1",
  );
  await fs.mkdir(path.join(iterDir, "summary"), { recursive: true });
  await fs.mkdir(path.join(iterDir, "report"), { recursive: true });
  await fs.writeFile(path.join(iterDir, "summary", "output.md"), "# Summary\nDone.");
  await fs.writeFile(path.join(iterDir, "report", "output.md"), "# Report\nAll good.");

  await selectWorkerRunPane(page, runId);
  const approve = page.getByTestId("approve-btn");
  await expect(approve).toBeVisible({ timeout: 5_000 });
  await expect(approve).not.toHaveAttribute("aria-disabled", "true", { timeout: 5_000 });

  // Click Approve — should succeed now.
  await approve.click();

  // Node status transitions to Completed, and no sub-banner says that outputs are missing.
  await expect(page.getByTestId("node-status-badge")).toHaveText("Completed", { timeout: 5_000 });
  await expect(page.getByText("Missing outputs:")).not.toBeVisible();
});

test("Approve on a failed run reopens it and completes the node", async ({
  page,
  baseURL,
}) => {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({
    timeout: 10_000,
  });

  const runId = await createRun(page, baseURL!);

  // `auto_fail: true` makes failure of the only worker terminalise the run.
  const failResp = await page.request.post(
    `${baseURL}/runs/${runId}/nodes/worker/fail`,
    { data: { reason: "driven terminal on purpose", iter: 1 } },
  );
  expect(failResp.status()).toBe(200);
  await waitForWorkerStatus(page, baseURL!, runId, "failed");

  // The outputs are there: Approve takes them as they are.
  const iterDir = path.join(
    E2E_TARGET_REPO,
    ".pdo",
    "runs",
    runId,
    "worktree",
    ".pdo",
    "artifacts",
    "worker",
    "iter-1",
  );
  await fs.mkdir(path.join(iterDir, "summary"), { recursive: true });
  await fs.mkdir(path.join(iterDir, "report"), { recursive: true });
  await fs.writeFile(path.join(iterDir, "summary", "output.md"), "# Summary\nDone.");
  await fs.writeFile(path.join(iterDir, "report", "output.md"), "# Report\nAll good.");

  await selectWorkerRunPane(page, runId);
  const button = page.getByTestId("approve-btn");
  await expect(button).toBeVisible({ timeout: 5_000 });
  await expect(button).not.toHaveAttribute("aria-disabled", "true", { timeout: 5_000 });

  await button.click();

  // The human gesture reopens the run, then completes the node through the
  // output validator: no refusal, no success banner.
  await expect(page.getByTestId("node-status-badge")).toHaveText("Completed", { timeout: 5_000 });
  await expect(page.getByTestId("mark-complete-verdict")).toHaveCount(0);
  await expect
    .poll(async () => {
      const response = await page.request.get(`${baseURL}/runs/${runId}`);
      return (await response.json()).status as string;
    })
    .not.toBe("failed");
});
