import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as os from "node:os";
import * as path from "node:path";
import { execFileSync } from "node:child_process";
import { cleanupRuns, E2E_HOME } from "./helpers";

// Layer 4 (e2e) per ADR 0004 — proves #336 end-to-end in a browser: the Runs
// header's funnel (CORE-110) opens one row per filter (Project / Pipeline /
// Launched by / Date) with AND semantics, an "All" default ("Anyone" for Launched by), a "By hand" launch
// option; the funnel counts the filters in force and a cross clears them.
// Filtering also drives the #258 grouped/flat flip.

const TAG = `${process.pid}-${Date.now()}`;
const PIPE_A = `e2e-filter-a-${TAG}`;
const PIPE_B = `e2e-filter-b-${TAG}`;
// Instance pipelines live under the e2e daemon's `E2E_HOME/.pdo/pipelines` (ADR-0059), not in the
// repo: a file seeded under `<repo>/.pdo/pipelines` never reaches the list.
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");

// `prompt_required: false` so a cron-only trigger with no input template is
// accepted at creation (same seed as runs-triggers-by-repo.spec.ts).
function seedYaml(name: string): string {
  return `name: ${name}
version: "1.0"
prompt_required: false
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
    view: { x: 0, y: 100 }
  - id: worker
    name: Worker
    type: agent
    isolated_worktree: false
    prompt_file: ${name}.prompts/worker.md
    inputs:
      - name: task
    outputs:
      - name: result
    view: { x: 200, y: 100 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
    view: { x: 400, y: 100 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: task }
`;
}

let repoA = "";
let repoB = "";
const runIds: string[] = [];
let triggerId = "";
const projectIds: string[] = [];

function gitInit(dir: string) {
  execFileSync("git", ["init", "-b", "main"], { cwd: dir });
  execFileSync("git", ["config", "user.email", "t@t.c"], { cwd: dir });
  execFileSync("git", ["config", "user.name", "t"], { cwd: dir });
  execFileSync("git", ["commit", "--allow-empty", "-m", "init"], { cwd: dir });
}

test.beforeAll(async () => {
  for (const name of [PIPE_A, PIPE_B]) {
    const promptsDir = path.join(PIPELINE_DIR, `${name}.prompts`);
    await fs.mkdir(promptsDir, { recursive: true });
    await fs.writeFile(path.join(PIPELINE_DIR, `${name}.yaml`), seedYaml(name));
    await fs.writeFile(path.join(promptsDir, "worker.md"), "You are a worker.\n");
  }
  repoA = await fs.mkdtemp(path.join(os.tmpdir(), "pdo336-alpha-"));
  repoB = await fs.mkdtemp(path.join(os.tmpdir(), "pdo336-beta-"));
  gitInit(repoA);
  gitInit(repoB);
});

test.afterAll(async () => {
  // Best-effort trigger teardown here (not inline at the end of the test) so a
  // mid-test failure never leaks the trigger into other specs' daemon state.
  if (triggerId) {
    const base = `http://127.0.0.1:${Number(process.env.PDO_E2E_PORT ?? 5273)}`;
    await fetch(`${base}/triggers/${triggerId}`, { method: "DELETE" }).catch(() => {});
  }
  await cleanupRuns(...runIds);
  const base = `http://127.0.0.1:${Number(process.env.PDO_E2E_PORT ?? 5273)}`;
  for (const id of projectIds) {
    await fetch(`${base}/projects/${id}`, { method: "DELETE" }).catch(() => {});
  }
  for (const name of [PIPE_A, PIPE_B]) {
    await fs.rm(path.join(PIPELINE_DIR, `${name}.yaml`), { force: true });
    await fs.rm(path.join(PIPELINE_DIR, `${name}.prompts`), {
      recursive: true,
      force: true,
    });
  }
  if (repoA) await fs.rm(repoA, { recursive: true, force: true });
  if (repoB) await fs.rm(repoB, { recursive: true, force: true });
});

async function seedRun(
  page: Page,
  baseURL: string,
  pipeline: string,
  repo: string,
  name: string,
  triggeredBy?: string,
  projectId?: string,
): Promise<string> {
  const data: Record<string, unknown> = {
    pipeline,
    input: "seed",
    target_repo: repo,
    name,
  };
  if (triggeredBy) data.triggered_by = triggeredBy;
  if (projectId) data.project_id = projectId;
  const resp = await page.request.post(`${baseURL}/runs`, { data });
  expect(resp.status(), `POST /runs ${name}`).toBe(201);
  const { run_id } = (await resp.json()) as { run_id: string };
  runIds.push(run_id);
  return run_id;
}

const AXIS_LABEL = { project: "Project", pipeline: "Pipeline", trigger: "Launched by" } as const;

/**
 * Open the funnel's menu when it is closed, then the list of `axis`, unless it
 * is open already. CORE-377: each axis is a multi-select whose list stays open
 * between choices.
 */
async function openFilter(page: Page, axis: "project" | "pipeline" | "trigger") {
  if (!(await page.getByTestId("run-filter-menu").isVisible())) {
    await page.getByTestId("run-filter-funnel").click();
  }
  const trigger = page.getByTestId(`run-filter-${axis}`).getByRole("button");
  if ((await trigger.getAttribute("aria-expanded")) !== "true") await trigger.click();
  await expect(page.getByRole("listbox", { name: AXIS_LABEL[axis] })).toBeVisible();
}

/** Close the list of `axis`, the menu staying open. */
async function closeFilter(page: Page, axis: "project" | "pipeline" | "trigger") {
  const trigger = page.getByTestId(`run-filter-${axis}`).getByRole("button");
  if ((await trigger.getAttribute("aria-expanded")) === "true") await trigger.click();
  await expect(page.getByRole("listbox", { name: AXIS_LABEL[axis] })).toHaveCount(0);
}

/** Keep the option named `name` alone on `axis`, then close its list. */
async function pickFilter(page: Page, axis: "project" | "pipeline" | "trigger", name: string) {
  await openFilter(page, axis);
  const panel = page.locator(".d-pop").filter({ has: page.getByRole("listbox", { name: AXIS_LABEL[axis] }) });
  const clear = panel.locator(".d-msel__all");
  if (await clear.isEnabled()) await clear.click();
  await page.getByRole("option", { name, exact: true }).click();
  await closeFilter(page, axis);
}

async function visibleRunNames(page: Page): Promise<string[]> {
  return page.getByTestId("run-display-label").allTextContents();
}

test("Runs list filters by project, pipeline and trigger with AND semantics and a clear control", async ({
  page,
  baseURL,
}) => {
  // A real trigger so the Trigger dropdown resolves its id to a name.
  const trigResp = await page.request.post(`${baseURL}/triggers`, {
    // #470: a Trigger is a Run template — it must name its target repo (ADR-0033).
    data: {
      name: `nightly-${TAG}`,
      pipeline_id: PIPE_A,
      cron: "0 0 1 1 *",
      target_repo: repoA,
    },
  });
  expect(trigResp.status()).toBe(201);
  triggerId = ((await trigResp.json()) as { id: string }).id;

  // 2 repos × 2 pipelines, 2 manual runs + 1 triggered run.
  await seedRun(page, baseURL!, PIPE_A, repoA, `alpha-a-${TAG}`);
  await seedRun(page, baseURL!, PIPE_B, repoA, `alpha-b-${TAG}`);
  await seedRun(page, baseURL!, PIPE_A, repoB, `beta-a-${TAG}`, triggerId);

  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });

  // No « Project » button: the Projets are set up in Settings. Other specs'
  // residual runs may coexist on the shared e2e daemon, so assertions use this
  // spec's uniquely-named rows, never absolute counts.
  await expect(page.getByRole("button", { name: "Configure project" })).toHaveCount(0);
  const funnel = page.getByTestId("run-filter-funnel");
  await expect(funnel).toHaveAccessibleName("Filter");
  await expect(page.getByText(`alpha-a-${TAG}`)).toBeVisible();
  await expect(page.getByText(`alpha-b-${TAG}`)).toBeVisible();
  await expect(page.getByText(`beta-a-${TAG}`)).toBeVisible();

  // The funnel opens the rows, each on "All" (« Launched by » on "Anyone").
  await funnel.click();
  for (const axis of ["project", "pipeline"]) {
    await expect(page.getByTestId(`run-filter-${axis}`).getByRole("button")).toHaveText("All");
  }
  await expect(page.getByTestId("run-filter-trigger").getByRole("button")).toHaveText("Anyone");

  // Pipeline filter: only PIPE_A runs remain.
  await pickFilter(page, "pipeline", PIPE_A);
  let names = await visibleRunNames(page);
  expect(names).toContain(`alpha-a-${TAG}`);
  expect(names).toContain(`beta-a-${TAG}`);
  expect(names).not.toContain(`alpha-b-${TAG}`);

  // AND with the Project filter: repoB + PIPE_A ⇒ only the triggered run. A
  // single remaining repo also flips the grouped list flat for these rows.
  await pickFilter(page, "project", path.basename(repoB));
  names = await visibleRunNames(page);
  expect(names).toContain(`beta-a-${TAG}`);
  expect(names).not.toContain(`alpha-a-${TAG}`);
  expect(names).not.toContain(`alpha-b-${TAG}`);
  // The menu stays open between choices; the funnel counts two filters.
  await expect(page.getByTestId("run-filter-menu")).toBeVisible();
  await expect(funnel).toHaveAccessibleName("Filters · 2 active");

  // Trigger filter resolves the trigger id to its NAME in the menu.
  await pickFilter(page, "trigger", `nightly-${TAG}`);
  names = await visibleRunNames(page);
  expect(names).toContain(`beta-a-${TAG}`);

  // Contradictory AND: By hand + repoB + PIPE_A ⇒ zero rows ⇒ empty state.
  await pickFilter(page, "trigger", "By hand");
  await expect(page.getByTestId("run-filter-empty")).toBeVisible();

  // The cross beside the funnel clears everything.
  await page.keyboard.press("Escape");
  await page.getByTestId("run-filter-clear").click();
  await expect(page.getByTestId("run-filter-empty")).toHaveCount(0);
  await expect(funnel).toHaveAccessibleName("Filter");
  await expect(page.getByText(`alpha-a-${TAG}`)).toBeVisible();
  await expect(page.getByText(`alpha-b-${TAG}`)).toBeVisible();
  await expect(page.getByText(`beta-a-${TAG}`)).toBeVisible();
});

// ADR-0087 — the Project axis offers the list's groups: a repo in two Projets
// keeps their Runs apart, and a Run in no Projet is filtered by its repo.
test("the Project filter offers the Projet recorded on each Run, by name", async ({
  page,
  baseURL,
}) => {
  // Before the Projets exist: once two of them hold repoA, a creation must name one
  // (ADR-0106). The Run stays in no Projet, its Projet is never recomputed.
  await seedRun(page, baseURL!, PIPE_A, repoA, `in-none-${TAG}`);
  const ids: Record<string, string> = {};
  for (const name of [`checkout-${TAG}`, `mobile-${TAG}`]) {
    const res = await page.request.post(`${baseURL}/projects`, {
      data: { name, members: [repoA] },
    });
    expect(res.ok()).toBeTruthy();
    ids[name] = ((await res.json()) as { id: string }).id;
    projectIds.push(ids[name]);
  }
  const checkout = ids[`checkout-${TAG}`];
  const mobile = ids[`mobile-${TAG}`];
  await seedRun(page, baseURL!, PIPE_A, repoA, `in-checkout-${TAG}`, undefined, checkout);
  await seedRun(page, baseURL!, PIPE_A, repoA, `in-mobile-${TAG}`, undefined, mobile);

  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  await expect(page.getByText(`in-mobile-${TAG}`)).toBeVisible();

  await openFilter(page, "project");
  await expect(page.getByRole("option", { name: `checkout-${TAG}`, exact: true })).toBeVisible();
  await page.getByRole("option", { name: `mobile-${TAG}`, exact: true }).click();
  await closeFilter(page, "project");
  await expect(page.getByTestId("run-filter-project").getByRole("button")).toHaveText(`mobile-${TAG}`);
  let names = await visibleRunNames(page);
  expect(names).toContain(`in-mobile-${TAG}`);
  expect(names).not.toContain(`in-checkout-${TAG}`);
  expect(names).not.toContain(`in-none-${TAG}`);

  await pickFilter(page, "project", path.basename(repoA));
  names = await visibleRunNames(page);
  expect(names).toContain(`in-none-${TAG}`);
  expect(names).not.toContain(`in-mobile-${TAG}`);
  expect(names).not.toContain(`in-checkout-${TAG}`);
});
