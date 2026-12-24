import { expect, test } from "../world/test";

// The panels are measured and dragged: only a browser gives them a size.

test("the panels come back after a reload as they were dragged", async ({ page, world }) => {
  world.pipeline("three", { nodes: { alpha: {} }, wires: ["start -> alpha.task", "alpha -> end"] });
  const separators = page.getByRole("separator");
  const parts = [page.getByRole("complementary").first(), page.getByRole("application"), page.getByRole("complementary").last()];
  const widths = async () => Promise.all(parts.map(async (part) => Math.round((await part.boundingBox())!.width)));
  /** The widest gap between two readings: a panel is kept to the pixel, give or take its rounding. */
  const apart = (now: number[], before: number[]) => Math.max(...now.map((width, i) => Math.abs(width - before[i])));
  const drag = async (which: number, dx: number) => {
    const { x, y, width, height } = (await separators.nth(which).boundingBox())!;
    await page.mouse.move(x + width / 2, y + height / 2);
    await page.mouse.down();
    await page.mouse.move(x + width / 2 + dx, y + height / 2, { steps: 8 });
    await page.mouse.up();
  };
  const openNode = async () => {
    await page.getByRole("application").getByText("alpha").click();
    await expect(separators).toHaveCount(2);
  };

  await page.goto("/");
  await expect(separators).toHaveCount(1);
  const closed = (await parts[0].boundingBox())!.width;
  await drag(0, 40);
  const home = (await parts[0].boundingBox())!.width;
  expect(home).toBeGreaterThan(closed + 20);
  await page.getByRole("tab", { name: "Pipelines" }).click();
  await page.getByRole("button", { name: /^Select three/ }).click();
  await openNode();
  const [left, , right] = await widths();
  // One layout for the whole app: what was dragged on the home page holds here.
  expect(Math.abs(left - home)).toBeLessThanOrEqual(2);

  await test.step("dragged a little", async () => {
    await drag(0, 80);
    await drag(1, -60);
    const dragged = await widths();
    expect(dragged[0]).toBeGreaterThan(left + 40);
    expect(dragged[2]).toBeGreaterThan(right + 30);
    await page.reload();
    await openNode();
    await expect.poll(async () => apart(await widths(), dragged)).toBeLessThanOrEqual(2);
  });

  await test.step("the list folded, then opened again: as wide as before", async () => {
    const before = await widths();
    await page.getByRole("button", { name: /^Collapse the .* list$/ }).click();
    await expect.poll(async () => (await widths())[1]).toBeGreaterThan(before[1] + before[0] / 2);
    await page.getByRole("button", { name: /^Expand the .* list$/ }).click();
    await expect.poll(async () => apart(await widths(), before)).toBeLessThanOrEqual(2);
  });

  await test.step("dragged as far as they go: the canvas does not take its third back", async () => {
    await drag(0, 900);
    await drag(1, -900);
    const dragged = await widths();
    expect(dragged[1]).toBeLessThan(1440 / 5);
    // Each side has its widest, in the pixels of the interface: 480 for the list, 720 for the panel.
    const zoom = await page.evaluate(() => Number(getComputedStyle(document.documentElement).getPropertyValue("--app-zoom")) || 1);
    expect(dragged[0] / zoom).toBeLessThanOrEqual(482);
    expect(dragged[2] / zoom).toBeLessThanOrEqual(722);
    await page.reload();
    await openNode();
    await expect.poll(async () => apart(await widths(), dragged)).toBeLessThanOrEqual(2);
  });
});
