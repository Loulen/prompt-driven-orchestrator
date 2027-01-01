import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { execFileSync } from "node:child_process";
import { expectReadsWhole } from "./assertions";
import { E2E_HOME } from "./helpers";

// Layer 4 (e2e) per ADR 0004 — CORE-96: Settings › Projects in a real browser over a
// real daemon. Create a Projet, add a local repository through the explorer and a new
// empty one (`git init` + first commit, checked on disk), choose the default primary,
// and New Run preselects it. A second browser sees the changes live.

const PREFIX = "e2e-settings-projects-";
const PROJECT_NAME = `${PREFIX}widgets-${process.pid}`;
// Under the daemon's home: the explorer opens there.
const ROOT = path.join(E2E_HOME, `${PREFIX}${process.pid}-${Date.now()}`);
const LOCAL = path.join(ROOT, "local-repo");
const FRESH = path.join(ROOT, "fresh-repo");
// Long enough to need several lines in a narrow window (CORE-729).
const OCCUPIED = path.join(ROOT, "occupied-by-the-notes-of-the-quarterly-billing-review-of-the-payments-team");

function git(dir: string, args: string[]): string {
  return execFileSync("git", args, { cwd: dir }).toString().trim();
}

test.beforeAll(async () => {
  await fs.mkdir(LOCAL, { recursive: true });
  git(LOCAL, ["init", "-b", "main"]);
  git(LOCAL, ["config", "user.email", "t@t.c"]);
  git(LOCAL, ["config", "user.name", "t"]);
  git(LOCAL, ["remote", "add", "origin", "https://example.com/acme/local-repo.git"]);
  git(LOCAL, ["commit", "--allow-empty", "-m", "init"]);
  await fs.mkdir(OCCUPIED, { recursive: true });
  await fs.writeFile(path.join(OCCUPIED, "notes.txt"), "mine");
});

test.afterAll(async () => {
  await fs.rm(ROOT, { recursive: true, force: true });
});

// Scoped cleanup (never a global wipe): other specs share this daemon.
async function cleanup(page: Page, baseURL: string) {
  const projects = (await (await page.request.get(`${baseURL}/projects`)).json()) as Array<{
    id: string;
    name: string;
  }>;
  for (const p of projects) {
    if (p.name.startsWith(PREFIX)) await page.request.delete(`${baseURL}/projects/${p.id}`);
  }
}

test.beforeEach(async ({ page, baseURL }) => {
  await cleanup(page, baseURL!);
});

test.afterEach(async ({ page, baseURL }) => {
  await cleanup(page, baseURL!);
});

async function openProjectsSettings(page: Page) {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  await page.getByTestId("open-settings").click();
  await page.getByTestId("settings-category-projects").click();
  await expect(page.getByTestId("projects-panel")).toBeVisible();
}

const repoRow = (page: Page, repo: string) =>
  page.locator(`[data-testid="project-repo-row"][data-path="${repo}"]`);

test("create a Projet, add a local and a new empty repository, choose the default primary", async ({
  page,
  browser,
}) => {
  await openProjectsSettings(page);
  // A second browser on the same page sees every change live.
  const other = await browser.newPage();
  await openProjectsSettings(other);

  await page.getByTestId("projects-new").click();
  await page.getByTestId("projects-new-name").fill(PROJECT_NAME);
  await page.getByTestId("projects-new-name").press("Enter");
  await expect(page.getByTestId("project-detail-name")).toHaveText(PROJECT_NAME);
  await expect(page.getByTestId("project-detail-runs")).toHaveText("0 runs");
  await expect(other.getByTestId("projects-list-item").filter({ hasText: PROJECT_NAME })).toBeVisible();

  // A local repository, through the explorer (it opens in the daemon's home).
  await page.getByTestId("project-add-repo").click();
  await page.getByRole("menuitem", { name: "Local folder…" }).click();
  await page.getByTestId("fs-browse-entry").filter({ hasText: path.basename(ROOT) }).click();
  await expect(page.getByTestId("fs-browse-path")).toHaveText(ROOT);
  await page.getByTestId("fs-browse-entry").filter({ hasText: "local-repo" }).click();
  await page.getByTestId("fs-browse-select").click();
  await expect(repoRow(page, LOCAL)).toBeVisible();
  await expect(repoRow(page, LOCAL).getByTestId("project-repo-remote")).toHaveText(
    "https://example.com/acme/local-repo.git",
  );
  // The first repository is the default primary until another is chosen.
  await expect(repoRow(page, LOCAL).getByTestId("project-repo-role")).toHaveAttribute("data-role", "primary");

  // A local folder that is not a repository is refused in the folder's words. The
  // explorer now opens beside the Projet's first repository.
  await page.getByTestId("project-add-repo").click();
  await page.getByRole("menuitem", { name: "Local folder…" }).click();
  await expect(page.getByTestId("fs-browse-path")).toHaveText(ROOT);
  await page.getByTestId("fs-browse-entry").filter({ hasText: "occupied" }).click();
  await page.getByTestId("fs-browse-select").click();
  await expect(page.getByTestId("project-detail-error")).toHaveText(`${OCCUPIED} is not a git repository`);
  const wide = page.viewportSize()!;
  await page.setViewportSize({ width: 800, height: wide.height });
  await expectReadsWhole(page.getByTestId("project-detail-error"));
  await page.setViewportSize(wide);
  await expect(repoRow(page, OCCUPIED)).toHaveCount(0);

  // A folder that holds something and is not a repository is refused, by name.
  await page.getByTestId("project-add-repo").click();
  await page.getByRole("menuitem", { name: /New empty repository…/ }).click();
  await page.getByTestId("project-new-repo-path").fill(OCCUPIED);
  await page.getByTestId("project-new-repo-create").click();
  await expect(page.getByTestId("project-new-repo-error")).toContainText("exists and is not a git repository");
  await page.setViewportSize({ width: 800, height: wide.height });
  await expectReadsWhole(page.getByTestId("project-new-repo-error"));
  await page.setViewportSize(wide);

  // A new empty repository: created with its first commit, then added.
  await page.getByTestId("project-new-repo-path").fill(FRESH);
  await page.getByTestId("project-new-repo-create").click();
  await expect(repoRow(page, FRESH)).toBeVisible();
  expect(git(FRESH, ["rev-list", "--count", "HEAD"])).toBe("1");
  expect(git(FRESH, ["branch", "--show-current"])).toBe("main");
  await expect(repoRow(page, FRESH).getByTestId("project-repo-remote")).toHaveText("no remote");

  // In a narrow window, each repository keeps its name and its actions on screen:
  // the role and the branch go under the path (CORE-729).
  await page.setViewportSize({ width: 800, height: wide.height });
  for (const repo of [LOCAL, FRESH]) {
    const row = repoRow(page, repo);
    await row.hover();
    await expectReadsWhole(row.getByTestId("project-repo-path-tail"));
    const edge = (await row.boundingBox())!;
    for (const part of ["project-repo-path", "project-repo-role", "project-repo-branch", "project-repo-remove"]) {
      const box = (await row.getByTestId(part).boundingBox())!;
      expect(box.width, part).toBeGreaterThan(0);
      expect(box.x + box.width, part).toBeLessThanOrEqual(edge.x + edge.width);
    }
    expect(edge.x + edge.width).toBeLessThanOrEqual(800);
  }
  await page.setViewportSize(wide);

  // The primary: the new repository; the former one becomes included, read-write.
  await repoRow(page, FRESH).getByTestId("project-repo-role").getByRole("button").click();
  await page.getByRole("option", { name: /^Primary/ }).click();
  await expect(repoRow(page, FRESH).getByTestId("project-repo-role")).toHaveAttribute("data-role", "primary");
  await expect(repoRow(page, LOCAL).getByTestId("project-repo-role")).toHaveAttribute("data-role", "included_read_write");

  // Narrow, at the default UI scale (120 %; the suite runs at 100 %), the longest
  // role still reads whole: read-write and read-only are told apart (CORE-729).
  const zoom = (scale: string) =>
    page.evaluate((s) => document.documentElement.style.setProperty("--app-zoom", s), scale);
  await zoom("1.2");
  for (const width of [800, 700]) {
    await page.setViewportSize({ width, height: wide.height });
    await expectReadsWhole(repoRow(page, LOCAL).getByTestId("project-repo-role"));
  }
  await zoom("1");
  await page.setViewportSize(wide);

  // Live in the other browser.
  await other.getByTestId("projects-list-item").filter({ hasText: PROJECT_NAME }).click();
  await expect(other.locator(`[data-testid="project-repo-row"][data-path="${FRESH}"]`).getByTestId("project-repo-role")).toHaveAttribute("data-role", "primary");
  await other.close();

  // New Run in this Projet preselects its default primary.
  await page.getByRole("button", { name: "Close settings" }).click();
  const projects = (await (await page.request.get("/projects")).json()) as Array<{ id: string; name: string }>;
  const id = projects.find((p) => p.name === PROJECT_NAME)!.id;
  await page.getByRole("tab", { name: "Runs" }).click();
  await page.getByTestId("new-run-button").click();
  await page.getByTestId("project-combobox").click();
  await page.locator(`[data-testid="project-option"][data-project-id="${id}"]`).click();
  await expect(page.getByTestId("target-repo-input")).toHaveValue(FRESH);
  await expect(page.getByTestId("project-default-badge")).toBeVisible();
});

test("rename and delete a Projet", async ({ page, baseURL }) => {
  const created = await page.request.post(`${baseURL}/projects`, {
    data: { name: `${PROJECT_NAME}-a`, members: [LOCAL] },
  });
  expect(created.status()).toBeLessThan(300);

  await openProjectsSettings(page);
  await page.getByTestId("projects-list-item").filter({ hasText: `${PROJECT_NAME}-a` }).click();
  await page.getByTestId("project-rename").click();
  await page.getByTestId("project-rename-input").fill(`${PROJECT_NAME}-b`);
  await page.getByTestId("project-rename-input").press("Enter");
  await expect(page.getByTestId("project-detail-name")).toHaveText(`${PROJECT_NAME}-b`);

  await page.getByTestId("project-delete").click();
  const confirm = page.getByRole("dialog", { name: `Delete project ${PROJECT_NAME}-b?` });
  await expect(confirm).toContainText("Runs keep it, marked deleted");
  await confirm.getByRole("button", { name: "Delete" }).click();
  await expect(page.getByTestId("projects-list-item").filter({ hasText: `${PROJECT_NAME}-b` })).toHaveCount(0);
  // Settings stays open: the confirmation's Escape and click are its own.
  await expect(page.getByTestId("projects-panel")).toBeVisible();
});
