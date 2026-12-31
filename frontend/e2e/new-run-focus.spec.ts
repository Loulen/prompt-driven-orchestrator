import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { execFileSync } from "node:child_process";
import { E2E_HOME, pickPipeline } from "./helpers";

// Layer 4 (e2e) per ADR 0004 — CORE-705: in New Run, a menu or a panel picked
// from with the mouse gives the focus back to its field, and Settings opened
// over it to its button, so Ctrl+Enter, Escape and Tab still reach the dialog. Only a real engine loses it: the closing menu
// gets a `mouseleave` that jsdom never fires. No Run is launched here.

const NAME = `e2e-focus-${process.pid}-${Date.now()}`;
const PIPELINE_PATH = path.join(E2E_HOME, ".pdo", "pipelines", `${NAME}.yaml`);
const REPO = path.join(E2E_HOME, NAME);

const SEED_YAML = `name: ${NAME}
version: "1.0"
prompt_required: false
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
    view: { x: 200, y: 100 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: end, port: result }
`;

let projectId = "";
let profileId = "";

test.beforeAll(async ({ request, baseURL }) => {
  await fs.mkdir(path.dirname(PIPELINE_PATH), { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
  await fs.mkdir(REPO, { recursive: true });
  execFileSync("git", ["init", "-b", "main"], { cwd: REPO });
  execFileSync(
    "git",
    ["-c", "user.email=t@t.c", "-c", "user.name=t", "commit", "--allow-empty", "-m", "init"],
    { cwd: REPO },
  );
  const project = await request.post(`${baseURL}/projects`, { data: { name: NAME, members: [REPO] } });
  expect(project.ok()).toBeTruthy();
  projectId = ((await project.json()) as { id: string }).id;
  const profile = await request.post(`${baseURL}/settings/agent-profiles`, {
    data: { name: NAME, harness: "claude" },
  });
  expect(profile.ok()).toBeTruthy();
  profileId = ((await profile.json()) as { id: string }).id;
});

test.afterAll(async ({ request, baseURL }) => {
  if (profileId) await request.delete(`${baseURL}/settings/agent-profiles/${profileId}`);
  if (projectId) await request.delete(`${baseURL}/projects/${projectId}`);
  await fs.rm(PIPELINE_PATH, { force: true });
  await fs.rm(REPO, { recursive: true, force: true });
});

async function openNewRun(page: Page) {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  await page.getByRole("tab", { name: "Runs" }).click();
  await page.getByTestId("new-run-button").click();
  await page.getByTestId("project-combobox").click();
  await page.locator(`[data-testid="project-option"][data-project-id="${projectId}"]`).click();
  await expect(page.getByTestId("pipeline-select")).toBeEnabled({ timeout: 10_000 });
}

test("a pipeline picked with the mouse gives the focus back to its field", async ({ page }) => {
  await openNewRun(page);
  const field = page.getByTestId("pipeline-select");
  const dialog = page.getByTestId("new-run-modal");
  await pickPipeline(page, NAME);
  await expect(page.getByTestId("pipeline-select-menu")).toHaveCount(0);
  await expect(field).toHaveAttribute("data-pipeline-id", NAME);
  await expect(field).toBeFocused();

  // Tab moves on in the form, not to the page behind it.
  await page.keyboard.press("Tab");
  await expect(field).not.toBeFocused();
  await expect(dialog.locator(":focus")).toHaveCount(1);

  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

test("an agent profile picked with the mouse gives the focus back to its field", async ({ page }) => {
  await openNewRun(page);
  const field = page.getByTestId("run-agent-control");
  await field.click();
  await page.getByTestId(`run-agent-control-choice-${profileId}`).click();
  await expect(page.getByTestId("run-agent-control-popover")).toHaveCount(0);
  await expect(field).toHaveAttribute("data-choice", `profile:${profileId}`);
  await expect(field).toBeFocused();

  await page.keyboard.press("Escape");
  await expect(page.getByTestId("new-run-modal")).toHaveCount(0);
});

test("Settings opened over New Run gives the focus back to its button", async ({ page }) => {
  await openNewRun(page);
  const manage = page.getByTestId("new-run-manage-staging-profiles");
  const settings = page.getByTestId("settings-surface");
  const dialog = page.getByTestId("new-run-modal");
  await manage.click();
  await settings.getByRole("button", { name: "Close settings" }).click();
  await expect(settings).toHaveCount(0);
  await expect(manage).toBeFocused();

  // Escape from inside Settings closes Settings alone; the next one, New Run.
  await manage.click();
  await page.getByTestId("settings-category-agents").click();
  await page.keyboard.press("Escape");
  await expect(settings).toHaveCount(0);
  await expect(manage).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

for (const [gesture, landing] of [
  ["Tab", "repo-browse-trigger"],
  ["Shift+Tab", "project-combobox"],
  ["a click", "input-textarea"],
] as const) {
  test(`${gesture} leaves the Repo field, which shows its shortened path again`, async ({ page }) => {
    await openNewRun(page);
    const field = page.getByTestId("target-repo-input");
    await expect(page.getByTestId("repo-valid")).toBeVisible({ timeout: 10_000 });
    await field.click();
    await expect(field).toBeFocused();
    await expect(page.getByTestId("target-repo-path-tail")).toHaveCount(0);

    if (gesture === "a click") await page.getByTestId(landing).click();
    else await page.keyboard.press(gesture);
    await expect(page.getByTestId(landing)).toBeFocused();
    await expect(page.getByTestId("target-repo-path-tail")).toHaveText(`/${NAME}`);
  });
}

for (const gesture of ["Tab", "a click"] as const) {
  test(`${gesture} leaves "Clone into" for the control it aims at`, async ({ page }) => {
    await openNewRun(page);
    await page.getByTestId("target-repo-input").fill("https://example.com/acme/shop-web");
    await page.getByTestId("remote-repo-change").click();
    const folder = page.getByTestId("remote-repo-path");
    await expect(folder).toBeFocused();

    if (gesture === "a click") await page.getByTestId("input-textarea").click();
    else await page.keyboard.press("Tab");
    await expect(folder).toHaveCount(0);
    if (gesture === "a click") await expect(page.getByTestId("input-textarea")).toBeFocused();
    await expect(page.getByTestId("new-run-modal").locator(":focus")).toHaveCount(1);
    await expect(page.getByTestId("auto-name-checkbox")).not.toBeFocused();
  });
}

test('Enter in "Clone into" goes to the Repo field once the repository is known to be already cloned', async ({ page }) => {
  let answer!: () => void;
  const asked = new Promise<void>((resolve) => (answer = resolve));
  await page.route(/clone-target/, async (route) => {
    await asked;
    await route.fulfill({ json: { name: "shop-web", path: `${E2E_HOME}/shop-web`, cloned: true } });
  });
  await openNewRun(page);
  const field = page.getByTestId("target-repo-input");
  await field.fill("https://example.com/acme/shop-web");
  await page.getByTestId("remote-repo-change").click();
  const folder = page.getByTestId("remote-repo-path");
  await expect(folder).toBeFocused();
  // The button's name says the answer is in: the line itself is being edited.
  answer();
  await expect(page.getByTestId("clone-launch-button")).toHaveText("Launch");

  await page.keyboard.press("Enter");
  await expect(folder).toHaveCount(0);
  await expect(field).toBeFocused();
});

test('Ctrl+Enter in "Clone into" clones into the folder typed', async ({ page }) => {
  const posted: unknown[] = [];
  await page.route(/\/repos\/clones$/, async (route) => {
    if (route.request().method() !== "POST") return route.fallback();
    posted.push(route.request().postDataJSON());
    await route.fulfill({ status: 400, json: { error: "no clone in this test" } });
  });
  await openNewRun(page);
  await page.getByTestId("target-repo-input").fill("https://example.com/acme/shop-web");
  await page.getByTestId("remote-repo-change").click();
  await page.getByTestId("remote-repo-path").fill("~/src/shop-web");
  await page.keyboard.press("Control+Enter");
  await expect(page.getByTestId("remote-repo-error")).toBeVisible();
  expect(posted).toHaveLength(1);
  expect(posted[0]).toMatchObject({ path: "~/src/shop-web" });
});
