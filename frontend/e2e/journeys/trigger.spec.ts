import { openNode } from "../world/canvas";
import { act, expect, test } from "../world/test";

test("a Trigger is created, starts a Run, is paused and no longer fires", async ({ page, world }) => {
  const shop = world.repository("shop");
  world.pipeline("nightly", {
    nodes: { Checker: { out: ["report"], prompt: act("Check.", `output report "Checked: $(input task)"\nrun pdo complete`) } },
    wires: ["start -> Checker.task", "Checker.report -> end"],
  });
  const list = page.getByRole("complementary").first();
  const panel = page.getByRole("complementary").last();
  const show = (tab: "Runs" | "Triggers") => list.getByRole("tab", { name: tab }).click();
  const firedBy = (trigger: string) => list.getByRole("button", { name: `Trigger: ${trigger}` });

  await test.step("a Trigger is written in the form: when, where, what", async () => {
    await page.goto("/");
    await show("Triggers");
    await list.getByRole("button", { name: "New trigger" }).first().click();
    const form = page.getByRole("dialog", { name: "New Trigger" });
    await form.getByRole("textbox", { name: "Target repository" }).fill(shop.dir);
    await form.getByRole("checkbox", { name: "Auto" }).uncheck();
    await form.getByRole("textbox", { name: "Name" }).fill("Nightly check");
    await form.getByRole("spinbutton", { name: "Hour" }).fill("3");
    await form.getByRole("spinbutton", { name: "Minute" }).fill("30");
    await form.getByRole("textbox", { name: "Input" }).fill("Check the prices.");
    await expect(form.getByRole("button", { name: "Pipeline", exact: true })).toHaveText(/nightly/);
    await expect(form.getByRole("contentinfo")).toContainText("30 3 * * * UTC · nightly");
    await form.getByRole("button", { name: /^Create/ }).click();
    await expect(form).toBeHidden();
    await expect(list.getByRole("switch", { name: "Disable trigger" })).toBeChecked();
    await expect(list.getByRole("img", { name: "Never fired" })).toBeVisible();
  });

  await test.step("its hour comes: a Run starts by itself, with its input", async () => {
    await world.theHourComes();
    // The next morning, one opens PDO again.
    await page.reload();
    await show("Triggers");
    await expect(list.getByRole("img", { name: /^Last outcome: Fired/ })).toBeVisible();
    await show("Runs");
    await expect(list.getByRole("button", { name: /, Completed$/ })).toHaveCount(1);
    await list.getByRole("button", { name: /, Completed$/ }).click();
    await openNode(page, "Checker");
    await panel.getByRole("button", { name: "Open report" }).first().click();
    await expect(page.getByRole("dialog", { name: "report" }).getByText("Checked: Check the prices.")).toBeVisible();
    await page.keyboard.press("Escape");
  });

  await test.step("the Trigger tells when it fired, and which Run", async () => {
    await show("Triggers");
    await list.getByText("Nightly check").click();
    await expect(panel).toMatchAriaSnapshot(`
      - heading "Nightly check" [level=2]
      - term: Schedule
      - definition: daily at 03:30 UTC
      - term: Next
      - definition: /, 03:30 UTC$/
      - term: Pipeline
      - definition: nightly
      - text: Check the prices.
      - button "Fires 1" [expanded]
      - table:
        - rowgroup:
          - row /Schedule Fired/
    `);
    // Its Run is one click away.
    await panel.getByRole("cell").getByRole("button").click();
    await expect(page.getByRole("tab", { name: /^Completed Untitled run/, selected: true })).toBeVisible();
  });

  await test.step("paused, it lets its hour go by while another Trigger fires", async () => {
    await show("Triggers");
    await list.getByRole("switch", { name: "Disable trigger" }).click();
    await expect(list.getByRole("switch", { name: "Enable trigger" })).not.toBeChecked();
    world.pdo("trigger", "create", "Weekly report", "--pipeline", "nightly", "--cron", "0 4 * * 1", "--repo", shop.dir, "--input", "Report.");
    await expect(list.getByText("Weekly report")).toBeVisible();
    await world.theHourComes();
    await page.reload();
    await expect(firedBy("Weekly report")).toBeVisible();
    await expect(list.getByRole("button", { name: /, Completed$/ })).toHaveCount(2);
    await expect(firedBy("Nightly check")).toHaveCount(1);
    await expect(firedBy("Weekly report")).toHaveCount(1);
    await show("Triggers");
    await list.getByText("Nightly check").click();
    await expect(panel.getByRole("button", { name: "Fires 1" })).toBeVisible();
  });
});
