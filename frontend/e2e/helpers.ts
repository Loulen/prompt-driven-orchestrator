import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { type Page, expect } from "@playwright/test";

import { e2eHome, e2ePort } from "./e2e-home";

/**
 * The repository a layer-3b Run or Trigger must name (#470, ADR-0033).
 *
 * `target_repo` is **required** at every write boundary: the daemon's own working
 * directory is no longer an implicit Run target. The e2e daemon runs with
 * `cwd: ".."` (playwright.config), so naming the workspace root here reproduces
 * exactly what these specs relied on before — now stated instead of defaulted.
 *
 * Use `runBody` / `runMultipart` below rather than pasting this into each spec: a
 * literal per call site is how the omission crept in in the first place.
 */
export const E2E_TARGET_REPO = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
);

/**
 * A `POST /runs` JSON body with `target_repo` filled in (#470). Pass the fields
 * the spec actually cares about; override `target_repo` explicitly when the test
 * is *about* pointing a Run at another repo.
 */
export function runBody(fields: Record<string, unknown>): Record<string, unknown> {
  return { target_repo: E2E_TARGET_REPO, ...fields };
}

/**
 * Same as {@link runBody} for the multipart form of `POST /runs` — every value
 * must be a string there.
 */
export function runMultipart(fields: Record<string, string>): Record<string, string> {
  return { target_repo: E2E_TARGET_REPO, ...fields };
}

/**
 * Open a repo/user pipeline into the edit canvas via the post-refonte
 * UnifiedLeftPanel: switch to the Pipelines tab, then click the entry by name.
 *
 * Replaces the pre-canvas-refonte `[data-testid='edit-toggle']` flow, which no
 * longer exists — pipelines are opened from the Pipelines tab now (#146, renamed by #651).
 */
export async function openPipelineForEdit(page: Page, name: string): Promise<void> {
  await page.getByRole("tab", { name: "Pipelines" }).click();
  await page.getByText(name).first().click({ timeout: 5_000 });
}

/**
 * ADR-0088: the Save of a shared draft opens the « Save… » window; confirm it
 * as the next version under its default title.
 */
export async function confirmSaveVersion(page: Page): Promise<void> {
  const modal = page.getByTestId("save-version-modal");
  await expect(modal).toBeVisible();
  await page.getByTestId("save-version-confirm").click();
  await expect(modal).toHaveCount(0);
}

/**
 * Choose a pipeline in the New Run form by its id — the YAML file stem (#822).
 *
 * The field is the app's own dropdown menu now, not a `<select>`, so there is no
 * `selectOption` to call: open the trigger, click the row. Addressing the row by id
 * rather than by label is the point of the change — a native `<option>` could not
 * carry a selector, which is why a tour's Projecteur could never aim at one.
 */
export async function pickPipeline(page: Page, pipelineId: string): Promise<void> {
  await page.getByTestId("pipeline-select").click();
  const option = page.getByTestId(`pipeline-select-option-${pipelineId}`);
  // A pipeline created through the API is born a test pipeline, folded behind
  // « Show test pipelines » until somebody validates it.
  const showTests = page.getByTestId("pipeline-select-show-tests");
  if (!(await option.isVisible()) && (await showTests.isVisible())) {
    if ((await showTests.getAttribute("aria-expanded")) !== "true") await showTests.click();
  }
  await option.click();
}

/**
 * Select a run, select one of its nodes, and reveal the **Run inspector**
 * details pane (Inputs/Outputs sections, Approve, the failure banner).
 *
 * Post-refonte the run inspector is split into a Run/Edit tab pair, and for an
 * active run the Run pane auto-expands the live terminal to full height — which
 * hides the details pane below it. So this: clicks the run (by its unique
 * 20-char id prefix, not the shared `YYYYMMDD` date), clicks the node, switches
 * to the Run tab when present, and collapses the terminal if it came up
 * full-size (`terminal-fullsize`) so the details pane is on screen.
 */
export async function openRunNodeDetails(
  page: Page,
  runId: string,
  nodeName: string,
): Promise<void> {
  // Click at the label's top-left, not its center: hovering the row reveals up
  // to four action icons (rename/pause/retry-all/open-session/cleanup, #110 +
  // #316) that shift layout mid-click — a center click can land on the rename
  // pencil, opening the inline rename input instead of selecting the run.
  await page
    .getByText(runId.slice(0, 20))
    .first()
    .click({ timeout: 5_000, position: { x: 5, y: 5 } });
  await page.waitForTimeout(500);
  const node = page.getByText(nodeName, { exact: true }).first();
  await expect(node).toBeVisible({ timeout: 5_000 });
  await node.click();

  const runPane = page.getByTestId("inspector-pane-run");
  const runTab = page.getByTestId("inspector-tab-run");
  if (await runTab.count()) {
    await runTab.click({ timeout: 5_000 });
  }
  await showTerminalTab(page);

  // An active run opens with the terminal expanded to full height, which hides
  // the details pane (Inputs/Outputs + Approve) below it. Wait for the run
  // pane to render, then — if the details pane isn't present — toggle the
  // terminal's expand button once to reveal it.
  await runPane
    .getByTestId("tmux-terminal")
    .waitFor({ state: "visible", timeout: 5_000 })
    .catch(() => {});
  if ((await runPane.getByTestId("details-pane").count()) === 0) {
    const expand = runPane.getByTestId("term-expand");
    if (await expand.count()) {
      await expand.first().click();
    }
  }
  await expect(runPane.getByTestId("details-pane")).toBeVisible({ timeout: 5_000 });
}

/**
 * CORE-363: a node's panel opens on the Actor's mode — the Terminal by
 * default. The specs drive the terminal: bring its tab forward should the
 * panel show the Conversation (an Apparence the daemon kept from an earlier
 * run).
 */
export async function showTerminalTab(page: Page): Promise<void> {
  const tab = page.getByTestId("session-tab-terminal").first();
  await tab.waitFor({ state: "visible", timeout: 5_000 }).catch(() => {});
  if ((await tab.count()) && (await tab.getAttribute("aria-selected")) !== "true") await tab.click();
}

/** baseURL of the e2e daemon, mirroring playwright.config's PDO_E2E_PORT. */
export const E2E_BASE_URL = `http://127.0.0.1:${e2ePort()}`;

/**
 * The e2e daemon's home (CORE-589): its pipeline registry is
 * `E2E_HOME/.pdo/pipelines`, its folder explorer opens there. Never the real
 * home, which the suite must not write into.
 */
export const E2E_HOME = e2eHome(e2ePort());

/**
 * Archive one or more runs and reap their node + manager tmux sessions
 * (`cleanup_run`).
 *
 * A run whose stub node stays `running` (the e2e `sleep` stub) never reaches a
 * terminal state, so its sessions are not reaped on transition and its node
 * keeps consuming a global admission slot (admission::count_live_node_sessions).
 * Across a full suite that piles up live sessions — eventually throttling later
 * specs into `waiting` and stressing the shared tmux server. Calling this from
 * `afterAll` keeps each spec's footprint near zero.
 *
 * Uses `fetch` (not a Page fixture) so it works in `afterAll`, where no page is
 * available. Best-effort: never throws. The guarantee is the run ledger
 * (`run-ledger.ts`, CORE-341): after the suite it reaps every Run a spec left
 * behind and fails on any leftover branch or worktree. This helper still frees
 * the admission slots mid-suite, and records each id in the ledger so the
 * teardown checks its git leftovers too.
 */
export async function cleanupRuns(
  ...runIds: (string | undefined)[]
): Promise<void> {
  for (const runId of runIds) {
    if (!runId) continue;
    try {
      await recordInLedger(runId);
      // Archive: marks the run terminal (frees its admission slot) + reaps its
      // node/manager tmux sessions.
      await fetch(`${E2E_BASE_URL}/runs/${runId}/commands`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ kind: "cleanup_run", force: true }),
      });
      // Forget: drop the archived run from the runs list entirely, so a spec's
      // runs leave no residue that could perturb another spec's run-list
      // selectors. Requires the run to be Archived first (the call above).
      await fetch(`${E2E_BASE_URL}/runs/${runId}`, { method: "DELETE" });
    } catch {
      // best-effort teardown
    }
  }
}

/**
 * Tell the run ledger (`run-ledger.ts`) a spec reaped this Run itself, with its
 * pipeline: the Run is gone from `GET /runs` by the teardown, which still
 * checks its git leftovers and must name it.
 */
async function recordInLedger(runId: string): Promise<void> {
  const ledger = process.env.PDO_E2E_RUN_LEDGER;
  if (!ledger) return;
  let pipeline = "";
  try {
    const resp = await fetch(`${E2E_BASE_URL}/runs/${runId}`);
    if (resp.ok) pipeline = ((await resp.json()) as { pipeline_name?: string }).pipeline_name ?? "";
  } catch {
    // The id alone still widens the teardown's git check.
  }
  try {
    fs.appendFileSync(ledger, `${runId}\t${pipeline}\n`);
  } catch {
    // The ledger only widens the teardown's git check; never fail a spec on it.
  }
}
