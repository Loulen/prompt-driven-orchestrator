import { act, expect, test } from "../world/test";

// What only a browser can say of a terminal: the real xterm, its wheel, its keyboard, a real pty.

test("a terminal is scrolled and typed in: the program gets the typed keys and no other", async ({ page, world }) => {
  const shop = world.repository("shop");
  world.pipeline("talk", {
    nodes: {
      Talker: {
        prompt: act(
          "Talk.",
          `
run seq -f line-%g 1 200
ask "What next?"
output result "$ANSWER"
fullscreen
run pdo complete`,
        ),
      },
    },
    wires: ["start -> Talker.task", "Talker -> end"],
  });
  world.pdo("run", "create", "talk", "-i", "Go.", "--target-repo", shop.dir, "--name", "Talk");
  const panel = page.getByRole("complementary").last();
  const screen = panel.locator(".xterm-rows");
  const wheel = async (turns: number) => {
    await panel.locator(".xterm-screen").hover();
    for (let i = 0; i < Math.abs(turns); i++) await page.mouse.wheel(0, 100 * Math.sign(turns));
  };

  await test.step("the wheel goes back to what the agent wrote before, then to its prompt", async () => {
    await page.goto("/");
    await page.getByRole("button", { name: /^Talk/ }).click();
    await expect(screen).toContainText("What next?");
    await expect(screen).toContainText("❯");
    await expect(panel).toMatchAriaSnapshot(`
      - button "Expand terminal"
      - button "Detach to OS terminal"
      - text: attached · live
    `);
    await wheel(-10);
    await expect(screen).not.toContainText("What next?");
    // The first turn opens tmux's copy mode, each of the nine others goes up five lines. Read on the
    // last row, 45 lines up however tall the terminal is: a turn lost would leave line-171 there.
    await expect(screen).toContainText("line-166");
    await expect(screen).not.toContainText("line-167");
    await wheel(30);
    await expect(screen).toContainText("❯");
  });

  await test.step("typed there, a message reaches the agent whole", async () => {
    await panel.locator(".xterm-screen").click();
    await page.keyboard.type("Go on, please");
    await expect(screen).toContainText("❯ Go on, please");
    await page.keyboard.press("Enter");
    await expect(panel.getByRole("button", { name: "Open result" }).first()).toBeVisible();
  });

  await test.step("in a full-screen program, the wheel is not turned into arrow keys", async () => {
    await expect(screen).toContainText("Keys: .");
    await page.keyboard.type("a");
    await expect(screen).toContainText("Keys: a.");
    await wheel(-5);
    await wheel(5);
    await page.keyboard.type("b");
    await expect(screen).toContainText("Keys: ab.");
    // The keyboard's own arrow does show: a stray one would have.
    await page.keyboard.press("ArrowUp");
    await expect(screen).toContainText(/Keys: ab\^\[[O[]A\./);
    await page.keyboard.type("q");
    await expect(page.getByRole("button", { name: "Talk, Completed" })).toBeVisible();
    await panel.getByRole("button", { name: "Open result" }).first().click();
    await expect(page.getByRole("dialog", { name: "result" }).getByText("Go on, please", { exact: true })).toBeVisible();
  });
});
