import { expect, test } from "../world/test";

// The built interface loads its views from files whose names change with each version. An update
// takes them away under the tabs left open. The daemon really restarts; the old files answer 404
// in the browser, because the test build reads its interface from a folder every worker shares.

/** In the page: the views whose file has not come yet. */
const missing = (views: string[]) => {
  const files = performance.getEntriesByType("resource") as PerformanceResourceTiming[];
  return views.filter((view) => !files.some(({ name, responseEnd }) => name.includes(`/assets/${view}-`) && name.endsWith(".js") && responseEnd > 0));
};

test("a tab left open across an update keeps working, and says what it lost", async ({ page, world }) => {
  world.expectedErrors.push(/404 \(Not Found\)/);
  const list = page.getByRole("complementary").first();
  const top = page.getByRole("banner").first();
  const lost = page.getByTestId("view-load-failed");
  const gone = (files: string) => page.route(files, (route) => route.fulfill({ status: 404 }));

  await test.step("the tab is open, two of its views had not arrived yet", async () => {
    await gone("**/assets/{SettingsSurface,TriggersListPanel}-*.js");
    await page.goto("/");
    // The others come by themselves, once the page is idle.
    await expect.poll(() => page.evaluate(missing, ["StatsModal", "StatsCharts", "PipelinesPane", "NewRunModal"]), { timeout: 30_000 }).toEqual([]);
    await list.getByRole("button", { name: "Search runs" }).click();
    await page.keyboard.type("typed before");
  });

  await test.step("the update: the daemon restarts, the old files are gone", async () => {
    await world.stop();
    await gone("**/assets/**");
    await world.start();
    await expect(page.getByRole("status", { name: /^Daemon: connected/ })).toBeVisible({ timeout: 15_000 });
  });

  await test.step("every view it had still opens", async () => {
    await top.getByRole("button", { name: "Stats" }).click();
    await expect(page.getByTestId("stats-computed-at")).toBeVisible();
    await expect(page.getByTestId("stats-charts-loading")).toBeHidden();
    await top.getByRole("button", { name: "Home" }).first().click();
    await list.getByRole("tab", { name: "Pipelines" }).click();
    await expect(list.getByRole("button", { name: "New pipeline" }).first()).toBeVisible();
    await top.getByRole("button", { name: "New run" }).click();
    await expect(page.getByRole("dialog", { name: "New Run" }).getByRole("textbox", { name: "Prompt" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(lost).toBeHidden();
  });

  await test.step("the two others say they are lost, and break nothing around them", async () => {
    await list.getByRole("tab", { name: "Triggers" }).click();
    await expect(lost).toBeVisible();
    await list.getByRole("tab", { name: "Runs" }).click();
    await expect(lost).toBeHidden();
    await top.getByRole("button", { name: "Settings" }).click();
    await expect(lost).toBeVisible();
    await lost.getByRole("button", { name: "Close", exact: true }).last().click();
    await expect(lost).toBeHidden();
    await expect(list.getByRole("textbox")).toHaveValue("typed before");
  });

  await test.step("a reload brings the files the daemon has now", async () => {
    await top.getByRole("button", { name: "Settings" }).click();
    await page.unrouteAll();
    await Promise.all([page.waitForEvent("load"), lost.getByRole("button", { name: "Reload the page" }).click()]);
    await top.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByRole("tablist", { name: "Settings categories" })).toBeVisible();
  });
});
