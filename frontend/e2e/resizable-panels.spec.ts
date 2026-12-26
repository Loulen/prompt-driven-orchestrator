import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { e2ePort } from "./e2e-home";
import { E2E_HOME } from "./helpers";

// Layer 3b — resizable panels (testing pyramid per ADR 0004).
// Verifies that a dragged divider stays under the pointer at every UI scale
// (CORE-697), persists to localStorage and survives reload, and that a side panel
// collapsed to its rail reopens at the width it had.
//
// Post canvas-refonte (#146/#57) there is a SINGLE unified layout: App always
// mounts one `ResizablePanelGroup` keyed to `pdo.layout.run`, whether the centre
// shows the empty placeholder or an open edit/run canvas. There is no longer a
// pencil "Toggle edit mode" with a separate `pdo.layout.edit` key — opening a
// pipeline into the canvas reuses the same panel group and the same layout key.

const PIPELINE_NAME = `e2e-resizable-${process.pid}-${Date.now()}`;
// The instance pipelines the daemon watches.
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);

// A valid pipeline the strict parser (get_pipeline) accepts: every node needs a
// `name`, and there must be exactly one start (output `user_prompt`) and one end
// (input `result`) node. Pre-refonte seeds omitted these and 400'd silently.
const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: alpha
    name: alpha
    type: agent
    isolated_worktree: false
    inputs:
      - name: in
    outputs:
      - name: out
    view: { x: 100, y: 100 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges: []
`;

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
});

/** The horizontal centre of a divider, in screen pixels. */
function dividerCentre(page: Page, divider: string): Promise<number> {
  return page.locator(divider).evaluate((el) => {
    const { left, width } = el.getBoundingClientRect();
    return left + width / 2;
  });
}

/** Drag a divider by `dx` screen pixels: it moves as far as the pointer, within 1 px. */
async function expectDividerFollowsPointer(page: Page, divider: string, dx: number): Promise<void> {
  const box = (await page.locator(divider).boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  const start = await dividerCentre(page, divider);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y, { steps: 5 });
  await page.mouse.up();
  await expect
    .poll(async () => Math.abs((await dividerCentre(page, divider)) - start - dx), {
      message: `${divider} is off the pointer after a drag of ${dx} px`,
    })
    .toBeLessThanOrEqual(1);
}

/** Opens the seeded pipeline and selects its agent node: the inspector shows. */
async function openAgentNode(page: Page): Promise<void> {
  await page.getByRole("tab", { name: "Pipelines" }).click();
  await page.getByText(PIPELINE_NAME).first().click();
  await page.locator(".react-flow__node").filter({ hasText: "alpha" }).first().click();
  await expect(page.locator("#right-pane-handle")).toBeVisible();
}

/** A side panel's width, in screen pixels. */
function panelWidth(page: Page, id: "left" | "right"): Promise<number> {
  return page.locator(`[data-panel]#${id}`).evaluate((el) => el.getBoundingClientRect().width);
}

async function expectPanelWidth(page: Page, id: "left" | "right", width: number, when: string): Promise<void> {
  await expect
    .poll(async () => Math.abs((await panelWidth(page, id)) - width), {
      message: `the ${id} panel is not back at ${width} px ${when}`,
    })
    .toBeLessThanOrEqual(1);
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("brand-mark")).toBeVisible();
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({
    timeout: 10_000,
  });
});

test("drag divider persists layout to localStorage across reload", async ({
  page,
}) => {
  const leftPanel = page.locator('[data-slot="resizable-panel"]').first();
  await expect(page.locator("#left-pane-handle")).toBeVisible();
  await expectDividerFollowsPointer(page, "#left-pane-handle", 80);

  // Wait for the layout change to propagate to localStorage
  await page.waitForFunction(() => {
    const stored = localStorage.getItem("pdo.layout.run");
    return stored !== null;
  });

  const widthAfterDrag = await leftPanel.evaluate(
    (el) => el.getBoundingClientRect().width,
  );

  // Reload and verify size is preserved
  await page.reload();
  await expect(page.getByTestId("brand-mark")).toBeVisible();

  const leftPanelAfterReload = page
    .locator('[data-slot="resizable-panel"]')
    .first();
  const widthAfterReload = await leftPanelAfterReload.evaluate(
    (el) => el.getBoundingClientRect().width,
  );

  // Allow 2px tolerance for sub-pixel rounding
  expect(Math.abs(widthAfterReload - widthAfterDrag)).toBeLessThan(2);
});

test("layout is unified across the run placeholder and the edit canvas", async ({
  page,
}) => {
  const handles = page.locator('[data-slot="resizable-handle"]');
  await expect(handles.first()).toBeVisible();

  // Drag with the centre on the empty placeholder (no run/pipeline open yet).
  const handle = handles.first();
  const handleBox = await handle.boundingBox();
  expect(handleBox).toBeTruthy();
  await page.mouse.move(
    handleBox!.x + handleBox!.width / 2,
    handleBox!.y + handleBox!.height / 2,
  );
  await page.mouse.down();
  await page.mouse.move(
    handleBox!.x + handleBox!.width / 2 + 60,
    handleBox!.y + handleBox!.height / 2,
    { steps: 5 },
  );
  await page.mouse.up();

  await page.waitForFunction(() =>
    localStorage.getItem("pdo.layout.run") !== null,
  );
  const layoutBeforeEdit = await page.evaluate(() =>
    localStorage.getItem("pdo.layout.run"),
  );

  // Post-refonte there is no pencil "Toggle edit mode" and no separate
  // `pdo.layout.edit` key — the editor reuses the one unified layout.
  await expect(page.getByTitle("Toggle edit mode")).toHaveCount(0);
  expect(
    await page.evaluate(() => localStorage.getItem("pdo.layout.edit")),
  ).toBeNull();

  // Open a pipeline into the edit canvas; the same panel group stays mounted.
  await page.getByRole("tab", { name: "Pipelines" }).click();
  const entry = page.getByText(PIPELINE_NAME).first();
  await expect(entry).toBeVisible({ timeout: 10_000 });
  await entry.click();
  await expect(page.getByTestId("tab-list")).toBeVisible({ timeout: 10_000 });

  // The layout the placeholder persisted is still in effect on the canvas.
  expect(
    await page.evaluate(() => localStorage.getItem("pdo.layout.run")),
  ).toBe(layoutBeforeEdit);

  // Drag again while the editor is open — it persists to the SAME key, and no
  // `pdo.layout.edit` key is ever created.
  const editHandle = page.locator('[data-slot="resizable-handle"]').first();
  const editBox = await editHandle.boundingBox();
  expect(editBox).toBeTruthy();
  await page.mouse.move(
    editBox!.x + editBox!.width / 2,
    editBox!.y + editBox!.height / 2,
  );
  await page.mouse.down();
  await page.mouse.move(
    editBox!.x + editBox!.width / 2 - 40,
    editBox!.y + editBox!.height / 2,
    { steps: 5 },
  );
  await page.mouse.up();

  await page.waitForFunction(
    (prev) => localStorage.getItem("pdo.layout.run") !== prev,
    layoutBeforeEdit,
  );

  expect(
    await page.evaluate(() => localStorage.getItem("pdo.layout.edit")),
  ).toBeNull();
  expect(
    await page.evaluate(() => localStorage.getItem("pdo.layout.run")),
  ).not.toBe(layoutBeforeEdit);
});

test("side panels dragged to their maximum come back as dragged after a reload", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.reload();
  // Open a node so the inspector is shown.
  await page.getByRole("tab", { name: "Pipelines" }).click();
  await page.getByText(PIPELINE_NAME).first().click();
  const openNode = () =>
    page.locator(".react-flow__node").filter({ hasText: "alpha" }).first().click();
  await openNode();
  const widths = () =>
    page.evaluate(() =>
      ["left", "center", "right"].map((id) => document.getElementById(id)!.getBoundingClientRect().width),
    );
  await expect.poll(async () => (await widths())[2]).toBeGreaterThan(0);

  const drag = async (handle: string, dx: number) => {
    const box = (await page.locator(handle).boundingBox())!;
    const x = box.x + box.width / 2;
    const y = box.y + 300;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx, y, { steps: 15 });
    await page.mouse.up();
  };
  await drag('[data-slot="resizable-handle"] >> nth=0', 600);
  await drag("#right-pane-handle", -900);
  const [left, center, right] = await widths();
  // 480 + 720 px of side panels: the canvas is under a third of the window.
  expect(left).toBeCloseTo(480, -1);
  expect(right).toBeCloseTo(720, -1);
  expect(center / 1440).toBeLessThan(0.2);

  await page.reload();
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
  if ((await page.locator(".react-flow__node").count()) === 0) {
    await page.getByRole("tab", { name: "Pipelines" }).click();
    await page.getByText(PIPELINE_NAME).first().click();
  }
  await openNode();
  await expect.poll(async () => (await widths())[2]).toBeGreaterThan(0);
  const after = await widths();
  expect(Math.abs(after[0] - left)).toBeLessThan(3);
  expect(Math.abs(after[1] - center)).toBeLessThan(3);
  expect(Math.abs(after[2] - right)).toBeLessThan(3);
});

// The rest of the suite runs at 100 % (playwright.config.ts), where CSS and screen
// pixels are the same: these also run at the scales where they are not. Without a
// stored scale, the interface opens at its default, 120 %.
for (const { name, stored } of [
  { name: "the default UI scale", stored: null },
  { name: "a UI scale of 110 %", stored: "110" },
  { name: "a UI scale of 100 %", stored: "100" },
]) {
  test.describe(`at ${name}`, () => {
    test.use({
      viewport: { width: 1600, height: 900 },
      storageState: {
        cookies: [],
        origins: [
          {
            origin: `http://127.0.0.1:${e2ePort()}`,
            localStorage: [
              { name: "pdo.tour.offered", value: "1" },
              ...(stored ? [{ name: "pdo.ui.scale", value: stored }] : []),
            ],
          },
        ],
      },
    });

    test("the left divider stays under the pointer", async ({ page }) => {
      await expectDividerFollowsPointer(page, "#left-pane-handle", 80);
      await expectDividerFollowsPointer(page, "#left-pane-handle", -40);
    });

    test("the right divider stays under the pointer", async ({ page }) => {
      await openAgentNode(page);
      await expectDividerFollowsPointer(page, "#right-pane-handle", -80);
      await expectDividerFollowsPointer(page, "#right-pane-handle", 40);
    });

    test("the left panel keeps its width over collapses to its rail and a reload", async ({ page }) => {
      const width = await panelWidth(page, "left");
      for (let cycle = 1; cycle <= 4; cycle++) {
        await page.getByTestId("left-panel-collapse").click();
        await expect(page.getByTestId("runs-rail")).toBeVisible();
        await page.getByTestId("runs-rail-expand").click();
        await expect(page.getByTestId("runs-rail")).toHaveCount(0);
        await expectPanelWidth(page, "left", width, `after collapse ${cycle}`);
      }
      await page.reload();
      await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
      await expectPanelWidth(page, "left", width, "after a reload");
    });

    test("the node panel keeps its width over collapses to its rail and a reload", async ({ page }) => {
      await openAgentNode(page);
      const width = await panelWidth(page, "right");
      for (let cycle = 1; cycle <= 4; cycle++) {
        await page.keyboard.press("]");
        await expect(page.getByTestId("detail-rail")).toBeVisible();
        await page.getByTestId("detail-rail-expand").click();
        await expect(page.getByTestId("detail-rail")).toHaveCount(0);
        await expectPanelWidth(page, "right", width, `after collapse ${cycle}`);
      }
      await page.reload();
      await expect(page.getByLabel("Daemon: connected")).toBeVisible({ timeout: 10_000 });
      await openAgentNode(page);
      await expectPanelWidth(page, "right", width, "after a reload");
    });
  });
}
