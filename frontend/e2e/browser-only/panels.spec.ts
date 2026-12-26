import type { Page } from "@playwright/test";
import { expect, test, type World } from "../world/test";

// The panels are measured and dragged: only a browser gives them a size.

/** The list, the canvas and the panel of a node, side by side on the pipeline « three », and their two dividers. */
function threePanels(page: Page, world: World) {
  world.pipeline("three", { nodes: { alpha: {} }, wires: ["start -> alpha.task", "alpha -> end"] });
  const separators = page.getByRole("separator");
  const parts = [page.getByRole("complementary").first(), page.getByRole("application"), page.getByRole("complementary").last()];
  const widths = () => Promise.all(parts.map(async (part) => (await part.boundingBox())!.width));
  const place = async (which: number) => {
    const { x, y, width, height } = (await separators.nth(which).boundingBox())!;
    return { x: x + width / 2, y: y + height / 2 };
  };
  return {
    separators,
    parts,
    widths,
    /** The widest gap between two readings, in pixels of the screen. */
    apart: (now: number[], before: number[]) => Math.max(...now.map((width, i) => Math.abs(width - before[i]))),
    /** Drags a divider by `dx` pixels of the screen, and says how far it went. */
    drag: async (which: number, dx: number) => {
      const { x, y } = await place(which);
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + dx, y, { steps: 8 });
      await page.mouse.up();
      return (await place(which)).x - x;
    },
    openPipeline: async () => {
      await page.getByRole("tab", { name: "Pipelines" }).click();
      await page.getByRole("button", { name: /^Select three/ }).click();
    },
    openNode: async () => {
      await page.getByRole("application").getByText("alpha").click();
      await expect(separators).toHaveCount(2);
    },
  };
}

/** The scale the interface is painted at: 1.2 for 120 %. */
const zoomOf = (page: Page) => page.evaluate(() => Number(getComputedStyle(document.documentElement).getPropertyValue("--app-zoom")) || 1);

test("the panels come back after a reload as they were dragged", async ({ page, world }) => {
  const { separators, parts, widths, apart, drag, openPipeline, openNode } = threePanels(page, world);

  await page.goto("/");
  await expect(separators).toHaveCount(1);
  const closed = (await parts[0].boundingBox())!.width;
  await drag(0, 40);
  const home = (await parts[0].boundingBox())!.width;
  expect(home).toBeGreaterThan(closed + 20);
  await openPipeline();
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
    const zoom = await zoomOf(page);
    expect(dragged[0] / zoom).toBeLessThanOrEqual(482);
    expect(dragged[2] / zoom).toBeLessThanOrEqual(722);
    await page.reload();
    await openNode();
    await expect.poll(async () => apart(await widths(), dragged)).toBeLessThanOrEqual(2);
  });
});

// CORE-697: at another scale than 100 %, the divider left the pointer behind, and a panel came back
// from its rail a little narrower each time.
test("at each scale of the interface, a divider stays under the pointer and a folded panel comes back as wide", async ({ page, world }) => {
  const { widths, apart, drag, openPipeline, openNode } = threePanels(page, world);
  await page.goto("/");
  await openPipeline();

  // 120 % is what a browser that never chose opens at.
  for (const scale of [120, 110, 100]) {
    await test.step(`at ${scale} %`, async () => {
      if (scale !== 120) {
        await page.evaluate((chosen) => localStorage.setItem("pdo.ui.scale", String(chosen)), scale);
        await page.reload();
      }
      await openNode();
      expect(await zoomOf(page)).toBe(scale / 100);
      for (const [divider, asked] of [[0, 80], [0, -40], [1, -80], [1, 40]]) {
        const moved = await drag(divider, asked);
        expect(Math.abs(moved - asked), `divider ${divider}, dragged by ${asked} px, moved by ${moved}`).toBeLessThanOrEqual(1);
      }
      const before = await widths();
      await page.getByRole("button", { name: /^Collapse the .* list$/ }).click();
      await page.getByRole("button", { name: /^Expand the .* list$/ }).click();
      await expect.poll(async () => apart(await widths(), before), "after the list was folded").toBeLessThanOrEqual(1);
      // The panel of a node of the editor has no button to fold it: its key does.
      await page.keyboard.press("]");
      await page.getByRole("button", { name: "Expand the node panel" }).click();
      await expect.poll(async () => apart(await widths(), before), "after the node's panel was folded").toBeLessThanOrEqual(1);
    });
  }
});
