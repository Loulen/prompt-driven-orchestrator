import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import * as os from "node:os";
import { fileURLToPath } from "node:url";
import { expectNonZeroBBox } from "./assertions";
import { cleanupRuns, runBody, showTerminalTab } from "./helpers";

// Layer 3b — mermaid rendering in MarkdownArtifactModal (#240, ADR-0013).
// jsdom can't execute mermaid (no SVG getBBox), so this is the meaningful
// automated layer for the real render path. It proves: a valid ```mermaid fence
// renders an inline dark-themed <svg>; invalid mermaid degrades to raw
// <pre><code> (never blank, never a thrown error); a hostile payload does NOT
// execute script under securityLevel:'strict'; and a non-mermaid fence is left
// as a normal code block.

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WORKSPACE_ROOT = path.resolve(__dirname, "..", "..");
const PIPELINE_NAME = `e2e-render-mermaid-${process.pid}-${Date.now()}`;
// Instance pipelines live under `$HOME/.pdo/pipelines` (ADR-0059), not in the
// repo: a file seeded under `<repo>/.pdo/pipelines` never reaches the list.
const PIPELINE_DIR = path.join(os.homedir(), ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);
const PROMPTS_DIR = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.prompts`);

// A valid pipeline needs exactly one `start` node (one `user_prompt` output) and
// one `end` node (one `result` input); see crates/pdo-pipeline/src/domain/pipeline/. The
// `start` auto-emits the prompt so `diagrammer` spawns (stubbed by sleep); we seed
// its output artifacts on disk and read them back through the node-IO API.
const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - { name: user_prompt, side: right }
    view: { x: 0, y: 200 }
  - id: diagrammer
    name: diagrammer
    type: agent
    isolated_worktree: false
    prompt_file: ${PIPELINE_NAME}.prompts/diagrammer.md
    inputs:
      - { name: in, side: left }
    outputs:
      - name: good
      - name: complex
      - name: bad
      - name: xss
      - name: plain
      - name: tall
      - name: series
    view: { x: 200, y: 200 }
  - id: end
    name: End
    type: end
    inputs:
      - { name: result, side: top }
    view: { x: 400, y: 200 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: diagrammer, port: in }
  - source: { node: diagrammer, port: good }
    target: { node: end, port: result }
`;

const ROLE_PROMPT = "You draw diagrams.\n";

// Per-port artifact bodies. The daemon resolves a markdown output port to
// `<node>/iter-1/<port>/output.md` (see crates/pdo-run/src/domain/blackboard.rs);
// the flat `<port>.md` layout in older specs does NOT match that resolver.
const ARTIFACTS: Record<string, string> = {
  good: `## Flow

\`\`\`mermaid
graph TD;
  A[Start] --> B{Decision};
  B -->|yes| C[Ship];
  B -->|no| D[Iterate];
\`\`\`
`,
  complex: `## Sequence

\`\`\`mermaid
sequenceDiagram
  participant U as User
  participant D as Daemon
  U->>D: POST /runs
  D-->>U: 201 run_id
\`\`\`
`,
  bad: `## Broken

\`\`\`mermaid
this is not ::: valid mermaid @@@ ->> nonsense
\`\`\`
`,
  xss: `## Hostile

\`\`\`mermaid
graph LR
  A["<img src=x onerror='window.__mermaidXss=1'>"] --> B[B]
\`\`\`
`,
  // CORE-276: a diagram taller than the screen, text before and after, and an
  // invalid fence: the zoomable block of the preview.
  tall: `## Tall

${"Text before the diagram.\n\n".repeat(6)}
\`\`\`mermaid
graph TD;
${Array.from({ length: 24 }, (_, i) => `  N${i}[Step ${i}] --> N${i + 1}[Step ${i + 1}];`).join("\n")}
\`\`\`

${"Text after the diagram.\n\n".repeat(30)}
\`\`\`mermaid
this is not ::: valid mermaid @@@ ->> nonsense
\`\`\`
`,
  // CORE-422: the series of a document, mermaid / image / mermaid.
  series: `## Series

\`\`\`mermaid
graph LR;
  A[First diagram] --> B[Its end];
\`\`\`

![shot](/e2e-series.png)

\`\`\`mermaid
graph TD;
  C[Second diagram] --> D[Its end];
\`\`\`
`,
  plain: `## Plain

\`\`\`ts
const x: number = 1;
\`\`\`
`,
};

let runId: string;
/** Every Run the specs created, their sessions killed after the suite. */
const runIds: string[] = [];

test.beforeAll(async () => {
  process.env.PDO_TMUX_CMD_OVERRIDE = "exec sleep 600";
  await fs.mkdir(PROMPTS_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
  await fs.writeFile(path.join(PROMPTS_DIR, "diagrammer.md"), ROLE_PROMPT);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await fs.rm(PROMPTS_DIR, { recursive: true, force: true });
  delete process.env.PDO_TMUX_CMD_OVERRIDE;
  await cleanupRuns(...runIds);
  const { execSync } = await import("node:child_process");
  for (const id of runIds) {
    try {
      // kill-session only — never `kill <pid>` (would take down the tmux server).
      execSync(`tmux kill-session -t pdo-${id}-diagrammer-iter-1`, {
        stdio: "ignore",
      });
    } catch {
      // session may already be dead
    }
  }
});

async function createRunAndSeedArtifacts(baseURL: string) {
  const resp = await fetch(`${baseURL}/runs`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(runBody({ pipeline: PIPELINE_NAME, input: "mermaid layer3b" })),
  });
  expect(resp.status).toBe(201);
  const json = await resp.json();
  runId = json.run_id;
  runIds.push(runId);

  const iterDir = path.join(
    WORKSPACE_ROOT,
    ".pdo",
    "runs",
    runId,
    "worktree",
    ".pdo",
    "artifacts",
    "diagrammer",
    "iter-1",
  );
  for (const [port, body] of Object.entries(ARTIFACTS)) {
    const portDir = path.join(iterDir, port);
    await fs.mkdir(portDir, { recursive: true });
    await fs.writeFile(path.join(portDir, "output.md"), body);
  }
  return runId;
}

async function openNode(page: Page) {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({
    timeout: 10_000,
  });
  await page.getByText(runId.slice(0, 20)).first().click({ timeout: 5_000, position: { x: 5, y: 5 } });

  const reactFlow = page.locator(".react-flow");
  await expect(reactFlow).toBeVisible({ timeout: 5_000 });
  await page.waitForTimeout(500);

  const node = page.getByText("diagrammer", { exact: true }).first();
  await expect(node).toBeVisible({ timeout: 3_000 });
  await node.click();
  await showTerminalTab(page);

  // Opening a live run auto-selects the running node with its terminal expanded
  // fullscreen (App.tsx initialTerminalExpanded), which hides the Inputs/Outputs
  // pane. Collapse the terminal to reveal the output port cards.
  const detailsPane = page.locator('[data-testid="details-pane"]');
  const expandToggle = page.locator('[data-testid="term-expand"]');
  await expect(expandToggle).toBeVisible({ timeout: 5_000 });
  if (!(await detailsPane.isVisible())) {
    await expandToggle.click();
  }
  await expect(detailsPane).toBeVisible({ timeout: 5_000 });
}

async function openPort(page: Page, port: string) {
  const card = page
    .locator('.port-row:has([data-testid="port-row-open"])')
    .filter({ hasText: new RegExp(`^${port}`) });
  await expect(card).toBeVisible({ timeout: 5_000 });
  await card.locator(".ri-port__where").click();
  await expect(page.locator(".artifact-markdown")).toBeVisible({
    timeout: 3_000,
  });
}

async function closeModal(page: Page) {
  await page.keyboard.press("Escape");
  await expect(page.locator(".artifact-markdown")).not.toBeVisible({
    timeout: 2_000,
  });
}

test("renders, degrades, secures and ignores non-mermaid fences", async ({
  page,
  baseURL,
}) => {
  // Surface any uncaught page exception — a caught parse/render failure must
  // never bubble up as one (ADR-0013).
  const pageErrors: string[] = [];
  page.on("pageerror", (e) => pageErrors.push(String(e)));
  // A hostile payload must never trigger a dialog.
  page.on("dialog", async (d) => {
    pageErrors.push(`unexpected dialog: ${d.message()}`);
    await d.dismiss();
  });

  await createRunAndSeedArtifacts(baseURL!);
  await openNode(page);

  // 1) Valid flowchart → an <svg> with a non-zero box; the fence text is consumed.
  await openPort(page, "good");
  const goodSvg = page.locator('[data-testid="mermaid-diagram"] svg');
  await expect(goodSvg).toBeVisible({ timeout: 10_000 });
  await expectNonZeroBBox(goodSvg);
  await expect(page.locator(".artifact-markdown")).not.toContainText(
    "graph TD",
  );
  await closeModal(page);

  // 2) Sequence diagram → rendered with the dark theme (node fill not white).
  await openPort(page, "complex");
  const complexSvg = page.locator('[data-testid="mermaid-diagram"] svg');
  await expect(complexSvg).toBeVisible({ timeout: 10_000 });
  await expectNonZeroBBox(complexSvg);
  // Mermaid populates the `<svg>` AFTER it becomes visible and gets a box, so
  // sampling the shapes on the first tick can read an empty subtree — a
  // reproducible failure under full-suite load, never in isolation, always on this
  // step (the one that follows a modal close/reopen). Poll until the diagram
  // actually carries filled shapes, THEN judge the theme. Nothing is weakened: a
  // diagram that never paints still fails, just after the timeout.
  const readFills = () =>
    complexSvg.evaluate((svg) => {
      const out: string[] = [];
      svg
        .querySelectorAll<SVGElement>("rect, polygon, path, circle")
        .forEach((el) => {
          const f = getComputedStyle(el).fill;
          if (f && f !== "none") out.push(f);
        });
      return out;
    });
  const toRgb = (s: string) =>
    s.match(/\d+/g)?.slice(0, 3).map(Number) ?? null;
  const isLight = (rgb: number[]) =>
    (rgb[0] === 255 && rgb[1] === 255 && rgb[2] === 255) || // white
    (rgb[0] === 236 && rgb[1] === 236 && rgb[2] === 255); // mermaid default #ECECFF
  // The theme is judged on the very read the poll accepted: a second read could
  // land on a diagram Mermaid is painting again, its subtree empty for a tick.
  let rgbs: number[][] = [];
  await expect
    .poll(
      async () => {
        rgbs = (await readFills()).map(toRgb).filter((v): v is number[] => v !== null);
        return rgbs.length;
      },
      { timeout: 10_000 },
    )
    .toBeGreaterThan(0);
  expect(rgbs.some((rgb) => !isLight(rgb))).toBe(true); // at least one dark shape
  expect(rgbs.every((rgb) => !isLight(rgb))).toBe(true); // no light-theme leak
  await closeModal(page);

  // 3) Invalid mermaid → graceful degrade to raw <pre><code>, no diagram.
  await openPort(page, "bad");
  const errFallback = page.locator('[data-testid="mermaid-error"]');
  await expect(errFallback).toBeVisible({ timeout: 10_000 });
  await expect(errFallback).toContainText("this is not ::: valid mermaid");
  await expect(
    page.locator('[data-testid="mermaid-diagram"] svg'),
  ).toHaveCount(0);
  await closeModal(page);

  // 4) Security (strict): hostile payload must not execute script.
  expect(await page.evaluate(() => (window as Window & { __mermaidXss?: number }).__mermaidXss)).toBeUndefined();
  await openPort(page, "xss");
  // Wait for the modal to settle into either a diagram or the fallback.
  await expect(
    page.locator(
      '[data-testid="mermaid-diagram"], [data-testid="mermaid-error"]',
    ),
  ).toBeVisible({ timeout: 10_000 });
  await page.waitForTimeout(300); // give any (blocked) onerror a chance to fire
  expect(await page.evaluate(() => (window as Window & { __mermaidXss?: number }).__mermaidXss)).toBeUndefined();
  await closeModal(page);

  // 5) Negative control: a non-mermaid fence stays a normal code block.
  await openPort(page, "plain");
  const md = page.locator(".artifact-markdown");
  await expect(md).toContainText("const x: number = 1;");
  await expect(
    page.locator('[data-testid="mermaid-diagram"]'),
  ).toHaveCount(0);
  await expect(page.locator('[data-testid="mermaid-error"]')).toHaveCount(0);
  await closeModal(page);

  expect(pageErrors).toEqual([]);
});

test("zooms a mermaid block in place: wheel scrolls, Ctrl + wheel zooms, drag pans, Fit", async ({
  page,
  baseURL,
}) => {
  await createRunAndSeedArtifacts(baseURL!);
  await openNode(page);
  await openPort(page, "tall");

  const block = page.locator('[data-testid="mermaid-zoom"]');
  const stage = block.locator('[data-testid="mermaid-zoom-stage"]');
  const diagram = block.locator('[data-testid="mermaid-diagram"]');
  await expect(diagram.locator("svg")).toBeVisible({ timeout: 10_000 });
  await expectNonZeroBBox(diagram.locator("svg"));
  const zoomOf = async () => Number(await diagram.getAttribute("data-zoom"));
  const transformOf = () => diagram.evaluate((el) => (el as HTMLElement).style.transform);

  // The tall diagram opens fitted in a frame capped at 420 px; the invalid one is code, with no bar.
  const box = (await stage.boundingBox())!;
  expect(box.height).toBeLessThanOrEqual(421);
  await expect(block).toHaveCount(1);
  await expect(page.locator('[data-testid="mermaid-error"]')).toContainText("this is not ::: valid mermaid");
  const fitted = await zoomOf();
  expect(fitted).toBeLessThan(1);

  // The bar shows on hover. The modal opens at the reading width: the pointer left
  // where the port row was clicked may sit over the diagram, so move it off first.
  const bar = block.getByRole("toolbar", { name: "Diagram zoom" });
  await page.mouse.move(1, 1);
  await expect(bar).toHaveCSS("opacity", "0");
  await stage.hover();
  await expect(bar).toHaveCSS("opacity", "1");
  await expect(bar.getByRole("button", { name: "Fit" })).toHaveAttribute("aria-disabled", "true");

  // The wheel alone scrolls the document, never the diagram; it shows the hint.
  const scroller = await page.evaluateHandle((el) => {
    let node: HTMLElement | null = el as HTMLElement;
    while (node && !(node.scrollHeight > node.clientHeight && /(auto|scroll)/.test(getComputedStyle(node).overflowY))) {
      node = node.parentElement;
    }
    return node!;
  }, await block.elementHandle());
  const scrollTop = () => scroller.evaluate((el) => (el as HTMLElement).scrollTop);
  const before = await scrollTop();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, 200);
  await expect.poll(scrollTop).toBeGreaterThan(before);
  expect(await zoomOf()).toBeCloseTo(fitted, 5);
  await expect(block.locator('[data-testid="mermaid-zoom-hint"]')).toContainText("scroll to zoom");

  // Ctrl + wheel zooms the diagram toward the pointer, not the page: the wheel is
  // cancelled (no browser zoom) and the diagram's point under the pointer stays put.
  // Read once dispatched: the engine stops the event before it bubbles up.
  await page.evaluate(() => {
    window.addEventListener(
      "wheel",
      (e) => {
        setTimeout(() => {
          (window as Window & { __lastWheelCancelled?: boolean }).__lastWheelCancelled = e.defaultPrevented;
        });
      },
      { capture: true },
    );
  });
  const now = (await stage.boundingBox())!;
  const scrolled = await scrollTop();
  const pointer = { x: now.x + now.width * 0.3, y: now.y + now.height * 0.4 };
  const pointUnder = async () => {
    const { x, y, k } = await diagram.evaluate((el) => {
      const m = new DOMMatrix(getComputedStyle(el).transform);
      return { x: m.e, y: m.f, k: m.a };
    });
    return { x: (pointer.x - now.x - x) / k, y: (pointer.y - now.y - y) / k };
  };
  const anchor = await pointUnder();
  await page.mouse.move(pointer.x, pointer.y);
  await page.keyboard.down("Control");
  await page.mouse.wheel(0, -300);
  await page.keyboard.up("Control");
  await expect.poll(zoomOf).toBeGreaterThan(fitted);
  await expect.poll(() => page.evaluate(() => (window as Window & { __lastWheelCancelled?: boolean }).__lastWheelCancelled)).toBe(true);
  expect(await scrollTop()).toBe(scrolled);
  const after = await pointUnder();
  expect(Math.abs(after.x - anchor.x)).toBeLessThan(3);
  expect(Math.abs(after.y - anchor.y)).toBeLessThan(3);

  // A drag pans it.
  const panned = await transformOf();
  await page.mouse.move(now.x + now.width / 2, now.y + now.height / 2);
  await page.mouse.down();
  await page.mouse.move(now.x + now.width / 2 + 60, now.y + now.height / 2 + 40, { steps: 5 });
  await page.mouse.up();
  await expect.poll(transformOf).not.toBe(panned);

  // Fit brings the whole diagram back.
  await bar.getByRole("button", { name: "Fit" }).click();
  await expect.poll(zoomOf).toBeCloseTo(fitted, 5);
  await expect(bar.getByRole("button", { name: "Fit" })).toHaveAttribute("aria-disabled", "true");

  // Off hover, the keyboard focus shows the bar too.
  await page.mouse.move(1, 1);
  // Fit, greyed, keeps the focus it took on the click: drop it first.
  await expect(bar.getByRole("button", { name: "Fit" })).toBeFocused();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await expect(bar).toHaveCSS("opacity", "0");
  await bar.getByRole("button", { name: "Zoom in" }).focus();
  await expect(bar).toHaveCSS("opacity", "1");
  // A focused button shows its tooltip, which a first Escape would close: blur, then close.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await closeModal(page);
});

// A 1 × 1 PNG, served for the image of the series.
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  "base64",
);

test("Expand opens a diagram in the Visionneuse, among the document's series; the wheel zooms it", async ({
  page,
  baseURL,
}) => {
  await page.route("**/e2e-series.png", (route) => route.fulfill({ body: PNG, contentType: "image/png" }));
  await createRunAndSeedArtifacts(baseURL!);
  await openNode(page);
  await openPort(page, "series");

  const blocks = page.locator('[data-testid="mermaid-zoom"]');
  await expect(blocks).toHaveCount(2);
  await expect(blocks.first().locator('[data-testid="mermaid-diagram"] svg')).toBeVisible({ timeout: 10_000 });

  // Expand, last in the bar shown on hover, opens the Visionneuse on the first diagram.
  await blocks.first().locator('[data-testid="mermaid-zoom-stage"]').hover();
  const bar = blocks.first().getByRole("toolbar", { name: "Diagram zoom" });
  await expect(bar).toHaveCSS("opacity", "1");
  await bar.getByRole("button", { name: "Expand" }).click();

  const viewer = page.getByTestId("viewer");
  await expect(viewer).toBeVisible();
  await expect(viewer.getByTestId("viewer-counter")).toHaveText("1 of 3");
  const svg = viewer.locator('[data-testid="viewer-mermaid-svg"] svg');
  await expect(svg).toBeVisible({ timeout: 10_000 });
  await expectNonZeroBBox(svg);
  await expect(svg).toContainText("First diagram");
  await expect(viewer.getByTestId("viewer-fit")).toBeDisabled();

  // The wheel alone zooms in the Visionneuse.
  const content = viewer.getByTestId("viewer-content");
  const zoomOf = async () => Number(await content.getAttribute("data-zoom"));
  const fitted = await zoomOf();
  const box = (await svg.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, -400);
  await expect.poll(zoomOf).toBeGreaterThan(fitted);
  await expect(viewer.getByTestId("viewer-fit")).toBeEnabled();

  // → the image, → the second diagram, each fitted again.
  await page.keyboard.press("ArrowRight");
  await expect(viewer.getByTestId("viewer-counter")).toHaveText("2 of 3");
  await expect(viewer.getByTestId("viewer-image")).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(viewer.getByTestId("viewer-counter")).toHaveText("3 of 3");
  await expect(viewer.locator('[data-testid="viewer-mermaid-svg"] svg')).toContainText("Second diagram");
  await expect(viewer.getByTestId("viewer-fit")).toBeDisabled();

  // Escape closes the Visionneuse only; a click on the image opens the series at « 2 of 3 ».
  await page.keyboard.press("Escape");
  await expect(viewer).not.toBeVisible();
  await expect(page.locator(".artifact-markdown")).toBeVisible();
  await page.getByRole("button", { name: "Open shot" }).click();
  await expect(page.getByTestId("viewer-counter")).toHaveText("2 of 3");
  await page.keyboard.press("Escape");
  await closeModal(page);
});
