import { expect, type Locator } from "@playwright/test";

/**
 * Assert the element occupies a real box on screen.
 *
 * **Retried, deliberately.** `boundingBox()` returns `null` — not a zero box —
 * for a DETACHED node, and the things we point this at replace their DOM node
 * asynchronously after they become visible: mermaid swaps the rendered `<svg>`
 * once layout settles, React Flow remounts on the first fit-view. So a
 * `toBeVisible()` that just passed can be followed by a `boundingBox()` that
 * samples the node one tick after it was replaced. That produced a reproducible
 * failure of `render-mermaid-artifact` under full-suite load (never in
 * isolation), on the sequence-diagram step that comes right after a modal
 * close/reopen.
 *
 * Polling makes the assertion about the **steady state** rather than a single
 * sampled instant. It weakens nothing: an element that never gets a real box
 * still fails, just after the timeout instead of on the first sample.
 */
export async function expectNonZeroBBox(locator: Locator): Promise<void> {
  await expect(async () => {
    const box = await locator.boundingBox();
    expect(box).toBeTruthy();
    expect(box!.height).toBeGreaterThan(0);
    expect(box!.width).toBeGreaterThan(0);
  }).toPass({ timeout: 10_000 });
}

/**
 * Assert a message reads whole: neither its element nor one inside it holds
 * more than it shows (an ellipsis, a hidden overflow), and it stays within the
 * window's width.
 */
export async function expectReadsWhole(locator: Locator): Promise<void> {
  await expect(locator).toBeVisible();
  const cut = await locator.evaluate((message) =>
    [message, ...message.querySelectorAll("*")]
      .filter(
        (el) =>
          el.scrollWidth > el.clientWidth ||
          el.scrollHeight > el.clientHeight ||
          el.getBoundingClientRect().right > window.innerWidth,
      )
      .map((el) => `${el.className}: ${el.scrollWidth}x${el.scrollHeight} in ${el.clientWidth}x${el.clientHeight}`),
  );
  expect(cut).toEqual([]);
}
