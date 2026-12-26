import { openNode } from "../world/canvas";
import { act, expect, test } from "../world/test";

test("a review loop: refused with remarks, done again, accepted", async ({ page, world }) => {
  const shop = world.repository("shop", { "price.txt": "10\n" });
  world.pipeline("fix-and-review", {
    nodes: {
      Fixer: {
        in: ["task", "review"],
        out: ["patch"],
        prompt: act(
          "Fix the price.",
          `
if [ "$(lap)" = 1 ]; then echo 11 > price.txt; output patch "I tried 11."
else say "I was told: $(input review | tail -1)"; echo 12 > price.txt; output patch "I tried 12."; fi
gate "fixer-$(lap)"
run pdo complete`,
        ),
      },
      Reviewer: {
        in: ["patch"],
        out: [{ name: "review", frontmatter: { verdict: { type: "enum", allowed: ["PASS", "FAIL"] } } }],
        prompt: act(
          "Review the price.",
          `
say "I read: $(input patch)"
gate "reviewer-$(lap)"
if [ "$(cat price.txt)" = 12 ]; then output review "$(printf -- '---\\nverdict: PASS\\n---\\nTwelve is right.')"
else output review "$(printf -- '---\\nverdict: FAIL\\n---\\nIt must be 12, tax included.')"; fi
run pdo complete`,
        ),
      },
    },
    wires: [
      "start -> Fixer.task",
      "Fixer.patch -> Reviewer.patch",
      { wire: "Reviewer.review -> end", when: { verdict: { eq: "PASS" } } },
      { wire: "Reviewer.review -> Fixer.review", else: true },
    ],
    loops: [{ id: "until-right", kind: "bounded", members: ["Fixer", "Reviewer"], max_iter: 3 }],
  });
  world.pdo("run", "create", "fix-and-review", "-i", "The price is wrong.", "--target-repo", shop.dir, "--name", "Right price");
  const list = page.getByRole("complementary").first();
  const canvas = page.getByRole("application");
  const panel = page.getByRole("complementary").last();
  const cards = (loop: RegExp, fixer: string, reviewer: string) => `
    - button ${loop}
    - group:
      - text: Fixer
      - img "${fixer}"
    - group:
      - text: Reviewer
      - img "${reviewer}"
  `;

  await test.step("lap 1: the reviewer reads the first try", async () => {
    await page.goto("/");
    await list.getByRole("button", { name: "Right price, Running" }).click();
    world.openGate("fixer-1");
    await expect(canvas).toMatchAriaSnapshot(cards(/^1\/3/, "Completed", "Running"));
    await openNode(page, "Reviewer");
    await expect(panel.locator(".xterm-rows")).toContainText("I read: I tried 11.");
  });

  await test.step("refused: the first agent starts again, and is told the remarks", async () => {
    world.openGate("reviewer-1");
    await expect(canvas).toMatchAriaSnapshot(cards(/^2\/3/, "Running", "Completed"));
    await openNode(page, "Fixer");
    await expect(panel.getByRole("button", { name: "Iteration 2 of 2" })).toBeVisible();
    await expect(panel.locator(".xterm-rows")).toContainText("I was told: It must be 12, tax included.");
    await expect(panel).toMatchAriaSnapshot(`
      - tabpanel:
        - button "Inputs 2" [expanded]
        - button "Open review": review
        - text: /^Reviewer/iter-1/review/output.md/
    `);
  });

  await test.step("accepted on lap 2: the Run leaves the loop and finishes", async () => {
    world.openGate("fixer-2");
    world.openGate("reviewer-2");
    await expect(list.getByRole("button", { name: "Right price, Completed" })).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(cards(/^2\/3/, "Completed", "Completed"));
    await expect(canvas.getByRole("img", { name: "Reached" })).toBeVisible();
  });

  await test.step("what each lap handed over is still there", async () => {
    for (const [node, port, first, second] of [
      ["Reviewer", "review", ["FAIL", "It must be 12, tax included."], ["PASS", "Twelve is right."]],
      ["Fixer", "patch", ["I tried 11."], ["I tried 12."]],
    ] as const) {
      await openNode(page, node);
      await panel.getByRole("button", { name: `Open ${port}` }).first().click();
      const file = page.getByRole("dialog", { name: port });
      await expect(file).toContainText("iter 2 of 2");
      for (const text of second) await expect(file).toContainText(text);
      await file.getByRole("button", { name: "Previous iteration" }).click();
      await expect(file).toContainText("iter 1 of 2");
      for (const text of first) await expect(file).toContainText(text);
      await page.keyboard.press("Escape");
      await expect(file).toBeHidden();
    }
  });
});
