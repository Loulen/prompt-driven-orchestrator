// The gestures of a person on the canvas, with the mouse.
import { expect, type Locator, type Page } from "@playwright/test";

export class Canvas {
  readonly root: Locator;

  constructor(private readonly page: Page) {
    this.root = page.getByRole("application");
  }

  card(name: string): Locator {
    return this.root.getByRole("group").filter({ has: this.page.getByText(name, { exact: true }) });
  }

  /** Where a card stands in the drawing, whatever the zoom. */
  position(name: string): Promise<{ x: number; y: number }> {
    return this.card(name).evaluate((card) => {
      const { e, f } = new DOMMatrix(getComputedStyle(card.closest(".react-flow__node")!).transform);
      return { x: e, y: f };
    });
  }

  /** Every wire as it is drawn, in the drawing's own units. */
  routes(): Promise<string[]> {
    return this.root.locator(".react-flow__edge-path").evaluateAll((paths) => paths.map((path) => path.getAttribute("d")!));
  }

  /** The middle of a card, once it holds still. */
  private async at(name: string) {
    await this.card(name).hover();
    const box = (await this.card(name).boundingBox())!;
    return { ...box, middle: { x: box.x + box.width / 2, y: box.y + box.height / 2 } };
  }

  /** Drags the middle of a card to a point of the window. */
  async place(name: string, x: number, y: number): Promise<void> {
    await this.drag((await this.at(name)).middle, { x, y });
  }

  /** Drags a card by its middle, this far on the screen. */
  async shift(name: string, dx: number, dy: number): Promise<void> {
    const { middle } = await this.at(name);
    await this.drag(middle, { x: middle.x + dx, y: middle.y + dy });
  }

  private async drag(middle: { x: number; y: number }, { x, y }: { x: number; y: number }): Promise<void> {
    await this.page.mouse.down();
    await this.page.mouse.move((middle.x + x) / 2, (middle.y + y) / 2, { steps: 4 });
    await this.page.mouse.move(x, y, { steps: 4 });
    await this.page.mouse.up();
  }

  /** Draws a wire from the rim of a card to the middle of another one. */
  async wire(from: string, to: string, side: "right" | "bottom" = "right"): Promise<void> {
    const target = (await this.at(to)).middle;
    const { x, y, width, height, middle } = await this.at(from);
    const rim = side === "right" ? { x: x + width + 1, y: middle.y } : { x: middle.x, y: y + height + 1 };
    await this.page.mouse.move(rim.x, rim.y);
    await this.page.mouse.down();
    await this.page.mouse.move(rim.x + (side === "right" ? 30 : 0), rim.y + (side === "right" ? 0 : 30), { steps: 4 });
    await this.page.mouse.move(target.x, target.y, { steps: 8 });
    await this.page.mouse.up();
  }

  /** Clicks a wire, the first drawn being 0, on its line where nothing covers it. */
  async pick(wire: number): Promise<void> {
    const line = this.root.getByRole("group", { name: /^Edge/ }).nth(wire).locator("path").first();
    const at = await line.evaluate((path: SVGPathElement) => {
      const length = path.getTotalLength();
      for (let i = 1; i < 40; i++) {
        const point = path.getPointAtLength((length * i) / 40).matrixTransform(path.getScreenCTM()!);
        if (document.elementFromPoint(point.x, point.y)?.closest(".react-flow__edge")?.contains(path)) return { x: point.x, y: point.y };
      }
      throw new Error("the wire is covered from end to end");
    });
    await this.page.mouse.click(at.x, at.y);
  }
}

/**
 * Opens a node of a Run by a click on its card. PDO hides every card for an instant each time it
 * reads a Run again, and a click then falls on the background, which closes the panel: a known bug
 * of the canvas. Until it is fixed, a click that opened nothing is given again, as a person would.
 */
export async function openNode(page: Page, name: string): Promise<void> {
  const heading = page.getByRole("complementary").last().getByRole("heading", { name, exact: true });
  await expect(async () => {
    await page.getByRole("application").getByText(name, { exact: true }).click({ timeout: 2_000 });
    await expect(heading).toBeVisible({ timeout: 1_000 });
  }).toPass({ timeout: 10_000 });
}
