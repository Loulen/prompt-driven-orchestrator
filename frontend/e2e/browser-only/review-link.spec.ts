import { act, expect, test } from "../world/test";

// Where a page is scrolled to, and that it stays there while what is above grows: layout only.

test("a review link lands on its file far down a long diff, stays there, then lets the reader go", async ({ page, world }) => {
  const shop = world.repository("shop");
  world.pipeline("write", {
    nodes: {
      Coder: {
        prompt: act(
          "Write it.",
          `
mkdir -p src web
for i in $(seq -w 1 13); do seq -f "file-$i-line-%g" 1 40 > src/file-$i.ts; done
seq -f "index-line-%g" 1 40 > web/index.html
output result "Fourteen files."
run pdo complete`,
        ),
      },
    },
    wires: ["start -> Coder.task", "Coder -> end"],
  });
  const run = /Run (\S+)/.exec(world.pdo("run", "create", "write", "-i", "Write.", "--target-repo", shop.dir, "--name", "Long diff"))![1];
  await expect.poll(() => world.pdo("run", "status", run)).toContain("completed");
  // The real answers, late as on a busy daemon: the cards above fill in after the page has landed.
  let arrived = 0;
  await page.route(/\/runs\/[^/]+\/file\?/, async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 150));
    await route.continue();
    arrived++;
  });
  const diff = page.getByTestId("review-main");
  const top = async () => Math.round((await diff.locator('[data-path="web/index.html"]').first().boundingBox())?.y ?? NaN);

  /** Late contents have come, and the diff has stopped growing. */
  const settled = async (contents: number) => {
    await expect.poll(() => arrived).toBeGreaterThanOrEqual(contents);
    let height = -1;
    await expect
      .poll(async () => height === (height = await diff.evaluate((main) => main.scrollHeight)), { intervals: [200] })
      .toBe(true);
  };

  await test.step("it lands on the file the link names", async () => {
    await page.goto(`/runs/${run}/review?file=web/index.html`);
    await expect.poll(top).toBeLessThan(300);
    await expect(page.getByText("index-line-1", { exact: true })).toBeInViewport();
  });

  await test.step("it stays there once every card above has its content", async () => {
    await settled(1);
    expect(await top()).toBeLessThan(300);
    expect(await top()).toBeGreaterThanOrEqual(0);
  });

  await test.step("scrolled away, the page does not pull the reader back", async () => {
    await diff.hover();
    await page.mouse.wheel(0, -1200);
    await expect.poll(top).toBeGreaterThan(600);
    // The contents of the cards that came into sight.
    await settled(2);
    expect(await top()).toBeGreaterThan(600);
    // Nor when the cards change size under them.
    await page.setViewportSize({ width: 1100, height: 900 });
    await settled(2);
    expect(await top()).toBeGreaterThan(600);
  });
});
