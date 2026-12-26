import type { Page } from "@playwright/test";

import { Canvas } from "../world/canvas";
import { expect, test } from "../world/test";

// What only a browser can say of the canvas: cards are measured, the wheel zooms, the mouse
// presses a rim a few pixels thick. CORE-88 and #232 broke each of these.

const zoomOf = (page: Page) => page.getByTestId("canvas-zoom");

/** Wheels over the middle of the canvas until the canvas is at `target`: one turn multiplies the zoom by 2^(-0.002 × delta). */
async function zoomTo(page: Page, target: number): Promise<void> {
  const pane = (await page.locator(".react-flow__pane").boundingBox())!;
  await page.mouse.move(pane.x + pane.width / 2, pane.y + pane.height / 2);
  await expect(async () => {
    const now = Number(await zoomOf(page).getAttribute("data-zoom"));
    if (Math.abs(now - target) < 0.005) return;
    await page.mouse.wheel(0, Math.log2(now / target) / 0.002);
    throw new Error(`the canvas is at ${now}, not ${target}`);
  }).toPass({ intervals: [100] });
}

// 0.3 is the floor at the interface's default scale.
for (const [zoom, grid] of [
  [0.3, "snap ×2 · 60px"],
  [1, "snap ×1"],
  [2, "snap ×1"],
] as const) {
  test(`at ${zoom * 100} %, a wire starts where it is pressed and a group moves whole`, async ({ page, world }) => {
    world.pipeline("three", {
      nodes: { alpha: { at: [200, 0] }, beta: { at: [200, 120] }, gamma: { at: [420, 0] } },
      wires: ["start -> alpha.task", "alpha -> end"],
    });
    const canvas = new Canvas(page);
    const wires = canvas.root.getByRole("group", { name: /^Edge/ });
    const box = async (card: string) => (await canvas.card(card).boundingBox())!;

    await test.step("zooming does not move what is drawn", async () => {
      await page.goto("/");
      await page.getByRole("tab", { name: "Pipelines" }).click();
      await page.getByRole("button", { name: /^Select three/ }).click();
      await expect(wires).toHaveCount(2);
      // A wire is drawn once its two cards are measured: read them when two readings agree.
      let before: string[] = [];
      await expect
        .poll(async () => {
          const last = before;
          before = await canvas.routes();
          return before.length === 2 && before.join() === last.join();
        })
        .toBe(true);
      await zoomTo(page, zoom);
      expect(await canvas.routes()).toEqual(before);
    });

    await test.step("the rim a wire is pulled from is 8 px thick, 3 px of it at most inside the card", async () => {
      const [card, top, left] = await Promise.all([
        box("alpha"),
        ...["top", "left"].map(async (side) => (await canvas.card("alpha").getByTestId(`rim-source-${side}`).boundingBox())!),
      ]);
      expect(top.height).toBeCloseTo(8, 0);
      expect(left.width).toBeCloseTo(8, 0);
      expect(top.y + top.height - card.y).toBeLessThanOrEqual(3.6);
      expect(left.x + left.width - card.x).toBeLessThanOrEqual(3.6);
    });

    await test.step("a wire pulled from just outside a card leaves from the pixel pressed", async () => {
      const [from, to] = [await box("alpha"), await box("gamma")];
      const pressed = { x: from.x + from.width * 0.37, y: from.y - 2 };
      await page.mouse.move(pressed.x, pressed.y);
      await page.mouse.down();
      await page.mouse.move(pressed.x, pressed.y - 20, { steps: 4 });
      await expect(page.getByTestId("wiring-snap-badge")).toHaveText(grid);
      await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 });
      await page.mouse.up();
      await expect(wires).toHaveCount(3);
      // The draft's banner comes with its first change and pushes the canvas: measure after it.
      await expect(page.getByTestId("draft-changes")).toBeVisible();
      const start = await wires.nth(2).locator(".react-flow__edge-path").evaluate((path: SVGPathElement) => {
        const { x, y } = path.getPointAtLength(0).matrixTransform(path.getScreenCTM()!);
        return { x, y };
      });
      // Against the card, which that banner has pushed since the press.
      const card = await box("alpha");
      expect(Math.abs(start.x - card.x - (pressed.x - from.x))).toBeLessThanOrEqual(1 + zoom);
      expect(Math.abs(start.y - card.y)).toBeLessThanOrEqual(1 + zoom);
    });

    await test.step("two cards dragged together both stay where they are dropped, the third does not move", async () => {
      const cards = ["alpha", "beta", "gamma"];
      const before = await Promise.all(cards.map((card) => canvas.position(card)));
      await canvas.card("alpha").click();
      await canvas.card("beta").click({ modifiers: ["ControlOrMeta"] });
      await canvas.shift("beta", 90 * zoom, 60 * zoom);
      // Read again from the daemon: what the drag wrote, not what it drew.
      await page.reload();
      await expect(wires).toHaveCount(3);
      const after = await Promise.all(cards.map((card) => canvas.position(card)));
      const moved = after.map((at, i) => ({ x: Math.round(at.x - before[i].x), y: Math.round(at.y - before[i].y) }));
      expect(moved[0].x).toBeGreaterThan(20);
      expect(moved[0]).toEqual(moved[1]);
      expect(moved[2]).toEqual({ x: 0, y: 0 });
    });
  });
}
