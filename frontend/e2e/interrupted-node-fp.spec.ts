import { test, expect } from "./instance";
import type { Page } from "./instance";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { cleanupRuns, runMultipart, showTerminalTab, E2E_HOME, openRun, openNode } from "./helpers";

// FP validation — #598 / ADR-0049: an interactive node whose tmux session dies
// parks `interrupted` (recoverable) and the panel must now offer a way out:
// Play + Reopen banner + a minimized (no "can't find session") terminal, and no
// Mark complete (the daemon does not complete an interrupted node); a Reopen
// revives the session; and an archived run shows none of it.
//
// A real tmux session per node, killed for real, then found dead by the daemon as it starts again
// (its sweep would find it too, but every 30 s only).

const PIPELINE_NAME = `e2e-interrupted-fp-${process.pid}-${Date.now()}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059), not in the
// repo: a file seeded under `<repo>/.pdo/pipelines` never reaches the list.
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);

// A single worker node with a live session. The stale detector only probes
// nodes in `Running` state (`running_nodes`), so this worker must be running
// when its session dies — the reproduce doc's "running" branch. The panel's
// recovery affordances key on `status === "interrupted"` alone (not node type),
// so a running worker turned interrupted exercises the exact fixed code path.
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

// Wide viewport so the right-hand Run inspector (where every affordance lives)
// is fully on screen.
test.use({ viewport: { width: 1600, height: 900 } });

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await cleanupRuns(...createdRunIds);
});

async function waitWorkerStatus(
  page: Page,
  baseURL: string,
  runId: string,
  status: string,
  timeout = 45_000,
) {
  await expect(async () => {
    const resp = await page.request.get(`${baseURL}/runs/${runId}`);
    expect(resp.status()).toBe(200);
    const json = await resp.json();
    expect(json.nodes?.worker?.status).toBe(status);
  }).toPass({ timeout });
}

// An interactive node parks `awaiting_user` (a live, attachable tmux session)
// rather than `running` — that live session is precisely what the stale
// detector later finds dead and turns into `interrupted`.
async function waitWorkerLive(page: Page, baseURL: string, runId: string) {
  await expect(async () => {
    const resp = await page.request.get(`${baseURL}/runs/${runId}`);
    expect(resp.status()).toBe(200);
    const json = await resp.json();
    expect(["running", "awaiting_user"]).toContain(json.nodes?.worker?.status);
  }).toPass({ timeout: 45_000 });
}

async function createRun(page: Page, baseURL: string): Promise<string> {
  const resp = await page.request.post(`${baseURL}/runs`, {
    multipart: runMultipart({ pipeline: PIPELINE_NAME, input: "e2e interrupted-node FP" }),
  });
  expect(resp.status()).toBe(201);
  const { run_id } = await resp.json();
  createdRunIds.push(run_id);
  await waitWorkerLive(page, baseURL, run_id);
  return run_id;
}

// Select a run in the left panel, its worker node, and switch to the Run tab.
async function openWorker(page: Page, runId: string) {
  // The row itself: the run id also shows in the hidden `<title>` of a status
  // mark (« session_died: tmux session pdo-<run>… »), which a text match finds.
  await openRun(page, runId);
  await openNode(page, "worker");
  await showTerminalTab(page);
  const runTab = page.getByTestId("inspector-tab-run");
  if (await runTab.count()) await runTab.click({ timeout: 5_000 });
}

test("interrupted node offers Play + Reopen, revives on Reopen, and hides all of it when archived", async ({
  page,
  baseURL,
  instance,
}) => {
  // Two runs: one to exercise the recovery affordances (+ Reopen), one to leave
  // archived-while-interrupted for the archived variant.
  const recoverRun = await createRun(page, baseURL!);
  const archiveRun = await createRun(page, baseURL!);

  for (const runId of [recoverRun, archiveRun]) {
    instance.tmux("kill-session", "-t", `pdo-${runId}-worker-iter-1`);
  }
  await instance.restart();
  await waitWorkerStatus(page, baseURL!, recoverRun, "interrupted");
  await waitWorkerStatus(page, baseURL!, archiveRun, "interrupted");
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible();

  // ---- Step 1: the interrupted panel shows every recovery affordance --------
  await openWorker(page, recoverRun);
  const banner = page.getByTestId("interrupted-banner");
  await expect(banner).toBeVisible({ timeout: 8_000 });
  await expect(banner).toContainText("Session died");
  // A session killed establishes nothing of its work (CORE-405): no promise.
  await expect(banner).not.toContainText("presumed intact");
  await expect(page.getByTestId("interrupted-reopen-btn")).toBeVisible();
  await expect(page.getByTestId("play-retry-btn")).toBeVisible();
  await expect(page.getByTestId("play-retry-btn")).toHaveAccessibleName("Retry");
  // The daemon does not complete an interrupted node (it re-drives on Reopen):
  // Approve is not offered on it (`isMarkCompletable`).
  await expect(page.getByTestId("approve-btn")).toHaveCount(0);
  await expect(page.getByTestId("terminal-minimized")).toBeVisible();
  await expect(page.getByTestId("tmux-terminal")).toHaveCount(0);
  await expect(page.getByText(/can't find session/i)).toHaveCount(0);

  // ---- Step 2: Reopen revives the session, terminal flips back to split -----
  await page.getByTestId("interrupted-reopen-btn").click();
  await waitWorkerLive(page, baseURL!, recoverRun);
  await expect(page.getByTestId("tmux-terminal")).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId("interrupted-banner")).toHaveCount(0);

  // ---- Step 3: archived run shows none of the affordances -------------------
  await page.request.post(`${baseURL}/runs/${archiveRun}/commands`, {
    data: { kind: "cleanup_run", force: true },
    headers: { "Content-Type": "application/json" },
  });
  // Reload so the canvas starts empty: otherwise the previous (live) run's
  // `worker` node lingers on the canvas and `getByText("worker")` can select it
  // before the canvas switches to the archived run — a stale-selection race.
  await page.reload();
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 15_000 });
  // Archived runs live in a collapsed "Archived" section — expand it if the run
  // row isn't already on screen, then select the archived run's worker node.
  const archivedToggle = page.getByTestId("run-archived-chevron");
  await expect(archivedToggle).toBeVisible({ timeout: 8_000 });
  const archivedRow = page.locator(`[data-run-row="${archiveRun}"]`);
  if (!(await archivedRow.isVisible().catch(() => false))) {
    await archivedToggle.click();
    await expect(archivedRow).toBeVisible({ timeout: 5_000 });
  }
  await openWorker(page, archiveRun);
  await expect(page.getByTestId("terminal-minimized")).toBeVisible({ timeout: 8_000 });
  await expect(page.getByTestId("node-controls")).toHaveCount(0);
  await expect(page.getByTestId("interrupted-reopen-btn")).toHaveCount(0);
  await expect(page.getByTestId("play-retry-btn")).toHaveCount(0);
  await expect(page.getByTestId("approve-btn")).toHaveCount(0);
});
