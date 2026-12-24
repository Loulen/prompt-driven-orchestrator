import { openNode } from "../world/canvas";
import { act, expect, test } from "../world/test";

test("the daemon restarts during a Run: the page follows, nothing is lost nor played twice", async ({ page, world }) => {
  const shop = world.repository("shop", { "steps.txt": "" });
  const work = (name: string) => act(`${name}.`, `say "${name} at work"\necho ${name} >> steps.txt\ngate ${name}\noutput result "${name} is done."\nuntil run pdo complete; do sleep 0.5; done`);
  world.pipeline("deliver", {
    nodes: { Plan: { prompt: work("Plan") }, Code: { prompt: work("Code") }, Check: { prompt: work("Check") } },
    wires: ["start -> Plan.task", "Plan -> Code.task", "Code -> Check.task", "Check -> end"],
  });
  world.pdo("run", "create", "deliver", "-i", "Deliver it.", "--target-repo", shop.dir, "--name", "Delivery");
  const list = page.getByRole("complementary").first();
  const canvas = page.getByRole("application");
  const panel = page.getByRole("complementary").last();
  const daemon = page.getByRole("status", { name: /^Daemon: / });
  const back = async () => {
    // The page asks again after 1 s, then less and less often.
    await expect(daemon).toHaveAccessibleName(/^Daemon: connected/, { timeout: 15_000 });
    await expect(panel.getByText("attached · live")).toBeVisible({ timeout: 15_000 });
  };

  await test.step("a Run at work, its terminal live", async () => {
    await page.goto("/");
    await list.getByRole("button", { name: "Delivery, Running" }).click();
    await expect(panel.getByRole("heading", { name: "Plan" })).toBeVisible();
    await expect(panel.locator(".xterm-rows")).toContainText("Plan at work");
    await page.evaluate(() => Object.assign(window, { sameLoad: true }));
  });

  await test.step("the daemon stops: the page says so and keeps what it showed", async () => {
    await world.stop();
    await expect(daemon).toHaveAccessibleName("Daemon: disconnected, reconnecting…");
    await expect(panel.getByRole("status").filter({ hasText: "Terminal connection closed" })).toBeVisible();
    await expect(list.getByRole("button", { name: "Delivery, Running" })).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - text: Plan
        - img "Running"
      - group:
        - text: Code
        - img "Pending"
    `);
  });

  await test.step("the agent ends its work meanwhile, and finds nobody to tell", async () => {
    world.openGate("Plan");
    await expect.poll(() => world.screen("Plan")).toContain("Nothing was decided about this node.");
  });

  await test.step("the daemon is back: the page reconnects by itself, the finished work is taken", async () => {
    await world.start();
    await expect(daemon).toHaveAccessibleName(/^Daemon: connected/, { timeout: 15_000 });
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - text: Plan
        - img "Completed"
      - group:
        - text: Code
        - img "Running"
      - group:
        - text: Check
        - img "Pending"
    `);
    await openNode(page, "Code");
    await expect(panel.locator(".xterm-rows")).toContainText("Code at work");
  });

  await test.step("it crashes under a working agent, who does not notice", async () => {
    await world.stop("SIGKILL");
    await expect(daemon).toHaveAccessibleName("Daemon: disconnected, reconnecting…");
    await world.start();
    await back();
    await expect(panel).toMatchAriaSnapshot(`
      - text: Running
      - heading "Code" [level=2]
      - text: Iteration 1
    `);
    world.openGate("Code");
    world.openGate("Check");
  });

  await test.step("the Run finishes, each node played once, on the same page", async () => {
    await expect(list.getByRole("button", { name: "Delivery, Completed" })).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - text: Plan
        - img "Completed"
      - group:
        - text: Code
        - img "Completed"
      - group:
        - text: Check
        - img "Completed"
      - group:
        - text: End
        - img "Reached"
    `);
    for (const node of ["Plan", "Code", "Check"]) {
      await openNode(page, node);
      await expect(panel).toMatchAriaSnapshot(`
        - heading "${node}" [level=2]
        - text: Iteration 1
        - tabpanel:
          - button "Open result": result
          - text: /^${node}/iter-1/result/output.md \\d+ B written$/
      `);
    }
    const branch = shop.git("branch", "--list", "pdo/run-*", "--format=%(refname:short)");
    expect(shop.git("show", `${branch}:steps.txt`)).toBe("Plan\nCode\nCheck");
    expect(await page.evaluate(() => "sameLoad" in window)).toBe(true);
  });
});
