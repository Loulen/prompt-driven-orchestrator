import { act, expect, test } from "../world/test";

test("a diff is reviewed: a comment on a line, the agent answers, it is resolved", async ({ page, world }) => {
  // Longer than what the diff shows of it.
  const rest = Array.from({ length: 9 }, (_, i) => `// note ${i + 1}\n`).join("");
  const shop = world.repository("shop", { "price.js": `const vat = 0.2;\nconst total = (net) => net * 1.2;\n${rest}` });
  world.pipeline("fix", {
    nodes: { Coder: { prompt: act("Fix it.", `printf 'const vat = 0.2;\\nconst total = (net) => net * (1 + vat);\\nconst free = 0;\\n${rest.replaceAll("\n", "\\n")}' > price.js\noutput result "Fixed."\nrun pdo complete`) } },
    wires: ["start -> Coder.task", "Coder -> end"],
  });
  world.pdo("run", "create", "fix", "-i", "Fix the total.", "--target-repo", shop.dir, "--name", "Fix the total");
  const list = page.getByRole("complementary").first();
  // The page, in the same tab. Old lines are on the left, new ones on the right.
  const side = (which: "old" | "new") => page.getByRole("table").nth(which === "old" ? 0 : 1);
  const removed = page.getByText("On price.js line 3, const free = 0;: removed, you said Remove it: nobody reads it.", { exact: true });
  const apart = page.getByRole("button", { name: /^R3 on Working tree .*Remove it: nobody reads it\./ });
  // The page shows the lines, then the whole text of the file comes and they are drawn again: a comment
  // opened in between folds back by itself, and the box of a comment being typed closes. That is
  // CORE-725, and this journey leaves it open: until it is settled, nothing is opened or typed here
  // before the text has come, when the page offers the lines the diff does not show.
  const textHasCome = () => expect(page.getByRole("button", { name: "Expand Down" })).toBeVisible();
  const comment = async (code: RegExp, text: string) => {
    const line = page.getByRole("row", { name: code });
    await line.hover();
    await line.getByRole("button", { name: "+" }).click();
    await page.getByPlaceholder(/^Leave a comment/).fill(text);
    await page.getByRole("button", { name: "Save draft" }).click();
    await expect(page.getByPlaceholder(/^Leave a comment/)).toBeHidden();
  };

  await test.step("the Run's diff opens on its page, old and new side by side", async () => {
    await page.goto("/");
    await list.getByRole("button", { name: "Fix the total, Completed" }).click();
    await page.getByRole("toolbar", { name: "Canvas tools" }).getByRole("link", { name: "Review" }).click();
    await expect(page.getByRole("heading", { name: "Review", level: 1 })).toBeVisible();
    await expect(page.getByRole("tree", { name: "Files" }).getByRole("button", { name: "M price.js +2 −1" })).toBeVisible();
    await expect(side("old")).toMatchAriaSnapshot(`
      - row "1 const vat = 0.2;"
      - row "2 - const total = (net) => net * 1.2;"
    `);
    await expect(side("new")).toMatchAriaSnapshot(`
      - row "1 const vat = 0.2;"
      - row "2 + const total = (net) => net * (1 + vat);"
      - row "3 + const free = 0;"
    `);
    await textHasCome();
  });

  await test.step("two comments, each kept as a draft under its line", async () => {
    await comment(/1 \+ vat/, "Why not round it?");
    await comment(/free = 0/, "Remove it: nobody reads it.");
    await expect(side("new")).toMatchAriaSnapshot(`
      - row /const total = /
      - row /Draft you price.js:R2 .* Why not round it\\?/
      - row "3 + const free = 0;"
      - 'row /Draft you price.js:R3 .* Remove it: nobody reads it\\./'
    `);
  });

  await test.step("sent together, the agent reads them and answers each one under its line", async () => {
    await page.getByRole("button", { name: "Send all to manager" }).click();
    await expect(page.getByRole("status").filter({ hasText: "2 comments sent as one message" })).toBeVisible();
    // The agent quotes the file, the line, its code and the remark: all of it reached it.
    await expect(
      page.getByText("On price.js line 2, const total = (net) => net * (1 + vat);: noted, you said Why not round it?", { exact: true }),
    ).toBeVisible();
    // It removed the line of the other: the page may already have set that comment apart, or, as it
    // reads the diff again, show it in both places for an instant.
    await expect(removed.or(apart).filter({ visible: true }).first()).toBeVisible();
  });

  await test.step("the diff read again holds what the agent changed, and the comment of the lost line", async () => {
    await page.reload();
    await expect(side("new")).toMatchAriaSnapshot(`
      - row "2 + const total = (net) => net * (1 + vat);"
      - row /Why not round it\\?.* noted, you said Why not round it\\?/
    `);
    await expect(page.getByRole("row", { name: /free = 0/ })).toBeHidden();
    await expect(page.getByRole("status").filter({ hasText: "1 outdated" })).toBeVisible();
    await apart.click();
    await expect(removed).toBeVisible();
  });

  await test.step("a comment is resolved, and stays so", async () => {
    await page.getByRole("row", { name: /Why not round it\?/ }).getByRole("button", { name: "Resolve", exact: true }).click();
    const folded = page.getByRole("button", { name: /^price.js :R2 .*“Why not round it\?”/ });
    await expect(folded).toBeVisible();
    await page.reload();
    await expect(page.getByRole("banner")).toContainText("1/2");
    await textHasCome();
    await folded.click();
    await expect(page.getByRole("button", { name: "Reopen" })).toBeVisible();
  });
});
