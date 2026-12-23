import { test, expect, type Page } from "@playwright/test";

// Layer 3b — the views the entry file does not hold (`shared/lib/lazyView.tsx`).
// The unit tests get them inlined (`vite.config.ts`): only the built interface
// loads them. An update of the daemon renames every file of the interface under
// the tabs left open; here the old files answer 404, as the new daemon would.

/** The scripts of the interface this page has asked for so far. */
const scripts = (page: Page) =>
  page.evaluate(() => performance.getEntriesByType("resource").filter((e) => /\/assets\/.*\.js$/.test(e.name)).length);

/** The interface is up, and the views it loads in the background are there. */
async function openWithEveryView(page: Page) {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  let last = 0;
  await expect
    .poll(
      async () => {
        const before = last;
        last = await scripts(page);
        return last > 20 && last === before;
      },
      { timeout: 25_000, intervals: [1_500] },
    )
    .toBe(true);
}

test("a tab left open across an update still opens every view", async ({ page }) => {
  const crashes: string[] = [];
  page.on("pageerror", (error) => crashes.push(error.message));
  await openWithEveryView(page);
  await page.route("**/assets/**", (route) => route.fulfill({ status: 404 }));

  await page.getByTestId("open-settings").click();
  await expect(page.getByTestId("settings-header-category")).toBeVisible();
  await page.getByTestId("open-stats").click();
  await expect(page.getByTestId("stats-computed-at")).toBeVisible();
  await expect(page.getByTestId("stats-charts-loading")).toHaveCount(0);
  await page.getByTestId("topbar-home").click();
  await page.getByRole("tab", { name: "Pipelines" }).click();
  await page.getByRole("tab", { name: "Runs" }).click();
  await page.getByRole("button", { name: "New run" }).first().click();
  await expect(page.locator(".ln-newrun")).toBeVisible();

  await expect(page.getByTestId("view-load-failed")).toHaveCount(0);
  expect(crashes).toEqual([]);
});

test("a window whose file is gone says so, and the page keeps what is typed", async ({ page }) => {
  const crashes: string[] = [];
  page.on("pageerror", (error) => crashes.push(error.message));
  await page.route("**/assets/SettingsSurface-*.js", (route) => route.fulfill({ status: 404 }));
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  await page.getByTestId("run-search-loupe").click();
  await page.getByTestId("run-search-input").fill("typed");

  await page.getByTestId("open-settings").click();
  const said = page.getByTestId("view-load-failed");
  await expect(said).toBeVisible();
  await said.getByRole("button", { name: "Close", exact: true }).last().click();
  await expect(said).toHaveCount(0);
  await expect(page.getByTestId("run-search-input")).toHaveValue("typed");

  // The reload brings the files the daemon has now.
  await page.getByTestId("open-settings").click();
  await expect(said).toBeVisible();
  await page.unroute("**/assets/SettingsSurface-*.js");
  await Promise.all([page.waitForEvent("load"), said.getByRole("button", { name: "Reload the page" }).click()]);
  await page.getByTestId("open-settings").click();
  await expect(page.getByTestId("settings-header-category")).toBeVisible();
  expect(crashes).toEqual([]);
});

test("a list of the left panel whose file is gone keeps the tabs", async ({ page }) => {
  await page.route("**/assets/TriggersListPanel-*.js", (route) => route.fulfill({ status: 404 }));
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  await page.getByRole("tab", { name: "Triggers" }).click();
  await expect(page.getByTestId("view-load-failed")).toBeVisible();
  await page.getByRole("tab", { name: "Runs" }).click();
  await expect(page.getByTestId("view-load-failed")).toHaveCount(0);
  await expect(page.getByTestId("run-search-loupe")).toBeVisible();
});
