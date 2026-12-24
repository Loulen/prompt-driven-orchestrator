import { Desktop } from "../world/desktop";
import { act, expect, test } from "../world/test";

test("an agent waits while the tab is in the background: alert, answer, the Run goes on", async ({ page, world }) => {
  const shop = world.repository("shop");
  world.pipeline("design", {
    nodes: {
      Designer: {
        out: ["choice"],
        prompt: act(
          "Design the page.",
          `
gate first
ask "Which colour?" "Dark red" "Navy blue"
colour=$ANSWER
gate second
ask "Which layout do you prefer?"
output choice "Colour: $colour. Layout: $ANSWER."
run pdo complete`,
        ),
      },
    },
    wires: ["start -> Designer.task", "Designer.choice -> end"],
  });
  const desktop = new Desktop(page);
  await desktop.install();
  const list = page.getByRole("complementary").first();
  const canvas = page.getByRole("application");
  const panel = page.getByRole("complementary").last();

  await test.step("alerts are turned on in Settings, the browser allows them", async () => {
    await page.goto("/");
    await page.getByRole("banner").getByRole("button", { name: "Settings" }).click();
    await page.getByRole("tab", { name: "Notifications" }).click();
    await page.getByRole("switch", { name: "Browser notification" }).click();
    await expect(page.getByRole("switch", { name: "Browser notification" })).toBeChecked();
    await expect(page.getByText("Allowed by this browser.")).toBeVisible();
    await page.keyboard.press("Escape");
  });
  await test.step("a question asked under one's eyes shows on the page, without an alert", async () => {
    world.pdo("run", "create", "design", "-i", "A new page.", "--target-repo", shop.dir, "--name", "New page");
    await list.getByRole("button", { name: "New page, Running" }).click();
    await expect(panel.getByRole("heading", { name: "Designer" })).toBeVisible();
    world.openGate("first");
    await expect(list.getByRole("button", { name: "New page, Awaiting you" })).toBeVisible();
    await expect(panel.getByRole("status")).toHaveText(/Question.*Which colour\?.*Reply in the terminal and press Enter to resume\./);
  });

  await test.step("a click on a proposed answer sends it to the agent", async () => {
    await panel.getByRole("tab", { name: "Conversation" }).click();
    await expect(panel.getByRole("group", { name: "Proposed answers" })).toMatchAriaSnapshot(`
      - group "Proposed answers":
        - /children: equal
        - button "Dark red"
        - button "Navy blue"
    `);
    await panel.getByRole("button", { name: "Navy blue" }).click();
    await expect(list.getByRole("button", { name: "New page, Running" })).toBeVisible();
    await expect(panel.getByRole("group", { name: "Proposed answers" })).toBeHidden();
    await expect(panel.getByRole("article").filter({ hasText: "Navy blue" })).toBeVisible();
  });

  await test.step("the page out of sight, the next question alerts, once", async () => {
    await page.getByRole("banner").getByRole("button", { name: "Home" }).first().click();
    await expect(canvas).toBeHidden();
    await desktop.behind(true);
    world.openGate("second");
    await expect
      .poll(() => desktop.notifications())
      .toEqual(["Designer is waiting for you | New page · Question · « Which layout do you prefer? »"]);
  });

  await test.step("a click on the alert opens the Run on the node that waits", async () => {
    await desktop.clickNotification();
    await expect(page.getByRole("tab", { name: /^Awaiting you New page/, selected: true })).toBeVisible();
    await expect(panel.getByRole("heading", { name: "Designer" })).toBeVisible();
    await expect(panel.getByRole("status")).toHaveText(/Question.*Which layout do you prefer\?/);
  });

  await test.step("answered in the terminal, the agent goes on and the Run finishes", async () => {
    await panel.getByRole("tab", { name: "Terminal" }).click();
    await expect(panel.getByText("attached · live")).toBeVisible();
    await expect(panel.locator(".xterm-rows")).toContainText("Which layout do you prefer?");
    await panel.locator(".xterm-screen").click();
    await page.keyboard.type("Two columns");
    await expect(panel.locator(".xterm-rows")).toContainText("❯ Two columns");
    await page.keyboard.press("Enter");
    await expect(list.getByRole("button", { name: "New page, Completed" })).toBeVisible();
    await expect(panel.getByRole("status")).toBeHidden();
    await panel.getByRole("button", { name: "Open choice" }).first().click();
    await expect(page.getByRole("dialog", { name: "choice" }).getByText("Colour: Navy blue. Layout: Two columns.")).toBeVisible();
  });
});
