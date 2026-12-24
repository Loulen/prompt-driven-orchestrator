import path from "node:path";

import { type Page, expect } from "@playwright/test";

import { e2eHome, e2ePort, e2eRoot } from "./e2e-home";

/** The port of this worker's instance (instance.ts): workers side by side have one each. */
export const E2E_PORT = e2ePort() + Number(process.env.TEST_PARALLEL_INDEX ?? 0);

/** Where this worker's instance answers. */
export const E2E_BASE_URL = `http://127.0.0.1:${E2E_PORT}`;

/**
 * The home of this worker's instance (CORE-589): its pipelines are in `E2E_HOME/.pdo/pipelines`,
 * its folder explorer opens there. Never the real home, which the suite must not write into.
 */
export const E2E_HOME = e2eHome(E2E_PORT);

/**
 * The repository a Run or a Trigger names (`target_repo` is required at every write boundary, #470,
 * ADR-0033): this worker's own, with a README, a `.gitignore` and an `origin`.
 */
export const E2E_TARGET_REPO = path.join(e2eRoot(E2E_PORT), "workspace", "workspace");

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
  await expect(page).toHaveURL(new RegExp(`#/pipelines/.*${name}`));
  await expect(page.locator(".react-flow__node").first()).toBeVisible();
}

/** Opens a Run from its row: its canvas is drawn and its panel shows what the app opened on by itself. */
export async function openRun(page: Page, runId: string): Promise<void> {
  // The label's top left: under the pointer, the rest of the row holds its buttons.
  await page.locator(`[data-run-row="${runId}"]`).click({ position: { x: 5, y: 5 } });
  await expect(page).toHaveURL(new RegExp(`#/runs/${runId}`));
  await expect(page.locator(".react-flow__node").first()).toBeVisible();
  await expect(page.getByTestId("inspector-tab-run").or(page.getByTestId("pipeline-info-panel")).first()).toBeVisible();
}

/**
 * Opens a node of the Run on screen. PDO hides every card for an instant each time it reads the Run
 * again (CORE-710): a click that fell on the background then is given again.
 */
export async function openNode(page: Page, name: string): Promise<void> {
  const opened = page.getByTestId("node-detail-header").getByRole("heading", { name, exact: true });
  await expect(async () => {
    await page.locator(".react-flow").getByText(name, { exact: true }).click({ timeout: 2_000 });
    await expect(opened).toBeVisible({ timeout: 1_000 });
  }).toPass({ timeout: 10_000 });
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
  // The list may still be loading: one or the other says it has come.
  await expect(option.or(showTests).filter({ visible: true }).first()).toBeVisible();
  if (!(await option.isVisible()) && (await showTests.getAttribute("aria-expanded")) !== "true") await showTests.click();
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
  await openRun(page, runId);
  await openNode(page, nodeName);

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

/** One call to the daemon, from a hook, where there is no page. */
const call = (method: string, route: string, body?: unknown): Promise<Response> =>
  fetch(E2E_BASE_URL + route, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });

/**
 * Archive then forget Runs. A node of theirs is still « running » (no agent ends it): its session and
 * its place under the cap go with the Run.
 */
export async function cleanupRuns(...runIds: (string | undefined)[]): Promise<void> {
  for (const runId of runIds) {
    if (!runId) continue;
    await call("POST", `/runs/${runId}/commands`, { kind: "cleanup_run", force: true });
    await call("DELETE", `/runs/${runId}`);
  }
}

/**
 * What a file that made Runs or Triggers ends on (`test.afterAll(leaveNoRun)`): the next file this
 * worker plays finds an instance that has neither, whoever made them.
 */
export async function leaveNoRun(): Promise<void> {
  const read = async (route: string) => (await (await call("GET", route)).json()) as { run_id: string; id: string }[];
  for (const { id } of await read("/triggers")) await call("DELETE", `/triggers/${id}`);
  // A Run launched by another goes first: each pass forgets those nothing holds any more.
  for (let pass = 0; pass < 3; pass++) {
    const runs = [...(await read("/runs")), ...(await read("/runs?archived=only&limit=200"))];
    if (runs.length === 0) return;
    await cleanupRuns(...runs.map((run) => run.run_id));
  }
}
