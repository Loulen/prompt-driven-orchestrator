import { test, expect, type Page } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import { cleanupRuns, runBody, E2E_HOME } from "./helpers";

// Layer 3b — CORE-710: while a Run moves, the page reads it again several times
// a second. React Flow hid each card until it had measured it again, and a click
// in that gap fell on the background. jsdom measures nothing, so only a real
// browser can say that no card is hidden. The clicks are by coordinates:
// `locator.click()` would wait for the card to come back and pass without the fix.

const PIPELINE = `e2e-live-click-${process.pid}-${Date.now()}`;
const PIPELINE_DIR = path.join(E2E_HOME, ".pdo", "pipelines");
const PROMPTS_DIR = path.join(PIPELINE_DIR, `${PIPELINE}.prompts`);

// `ping` and `pong` loop for real (script nodes ignore the daemon's stub), beside
// `target`, which finishes at once: never the running node the app selects by itself.
const SEED_YAML = `name: ${PIPELINE}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs: [{ name: user_prompt }]
    view: { x: 300, y: 0 }
  - id: target
    name: target
    type: script
    isolated_worktree: false
    inputs: [{ name: in }]
    outputs: [{ name: out }]
    view: { x: 0, y: 200 }
  - id: ping
    name: ping
    type: script
    isolated_worktree: false
    inputs: [{ name: in }]
    outputs: [{ name: out }]
    view: { x: 500, y: 200 }
  - id: pong
    name: pong
    type: script
    isolated_worktree: false
    inputs: [{ name: in }]
    outputs:
      - name: review
        frontmatter: { verdict: { type: enum, allowed: [PASS, FAIL] } }
    view: { x: 500, y: 420 }
  - id: end
    name: End
    type: end
    inputs: [{ name: result }]
    view: { x: 300, y: 680 }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: target, port: in } }
  - { source: { node: start, port: user_prompt }, target: { node: ping, port: in } }
  - { source: { node: ping, port: out }, target: { node: pong, port: in } }
  - { source: { node: pong, port: review }, target: { node: ping, port: in }, when: { verdict: { eq: FAIL } } }
  - { source: { node: pong, port: review }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }
  - { source: { node: target, port: out }, target: { node: end, port: result } }
loops:
  - { id: work_loop, kind: bounded, members: [ping, pong], max_iter: 2000 }
`;

const SCRIPTS = {
  target: 'echo done > "$PDO_OUTPUT_OUT"\n',
  ping: 'echo lap > "$PDO_OUTPUT_OUT"\n',
  pong: `printf -- '---\\nverdict: FAIL\\n---\\nx\\n' > "$PDO_OUTPUT_REVIEW"\n`,
};

const createdRunIds: string[] = [];

test.use({ viewport: { width: 1440, height: 900 } });

test.beforeAll(async () => {
  await fs.mkdir(PROMPTS_DIR, { recursive: true });
  for (const [id, body] of Object.entries(SCRIPTS)) await fs.writeFile(path.join(PROMPTS_DIR, `${id}.md`), body);
  await fs.writeFile(path.join(PIPELINE_DIR, `${PIPELINE}.yaml`), SEED_YAML);
});

// After each test: two Runs looping at once would slow each other down.
test.afterEach(async () => {
  await cleanupRuns(...createdRunIds.splice(0));
});

test.afterAll(async () => {
  await fs.rm(path.join(PIPELINE_DIR, `${PIPELINE}.yaml`), { force: true });
  await fs.rm(PROMPTS_DIR, { recursive: true, force: true });
});

const cardOf = (page: Page, id: string) => page.getByTestId(`rf__node-${id}`);

/** The lap the loop's corner shows: it grows only while the page follows the Run. */
const lap = async (page: Page) =>
  Number((await page.getByTestId("loop-region-header").locator(".loop-region-count").innerText()).split("/")[0]);

/** Opens a Run whose loop turns, `target` finished, its canvas drawn. */
async function openMovingRun(page: Page, baseURL: string) {
  // On a loaded machine (where the bug was first seen) both tests come close to
  // the default 30 s: the Run's start takes half of it, each click about 2 s.
  test.setTimeout(90_000);
  const response = await page.request.post(`${baseURL}/runs`, {
    data: runBody({ pipeline: PIPELINE, input: "seed", name: "live click", auto_name: false }),
  });
  expect(response.status()).toBe(201);
  const { run_id: runId } = (await response.json()) as { run_id: string };
  createdRunIds.push(runId);
  await page.goto(`/#/runs/${runId}`);
  await expect(cardOf(page, "target")).toBeVisible({ timeout: 10_000 });
  await expect
    .poll(
      async () => {
        const run = await (await page.request.get(`${baseURL}/runs/${runId}`)).json();
        return run.nodes?.target?.status;
      },
      { timeout: 10_000 },
    )
    .toBe("completed");
  // The corner reads `max 2000` until the Run's state is on screen.
  await expect.poll(() => lap(page), { timeout: 10_000 }).toBeGreaterThan(0);
  const first = await lap(page);
  await expect.poll(() => lap(page), { timeout: 10_000 }).toBeGreaterThan(first);
}

test("no card is hidden while the Run moves", async ({ page, baseURL }) => {
  await openMovingRun(page, baseURL!);
  await page.evaluate(() => {
    const hidden: string[] = [];
    Object.assign(window, { __hidden: hidden });
    new MutationObserver((changes) => {
      for (const { target } of changes) {
        const el = target as HTMLElement;
        if (el.classList.contains("react-flow__node") && el.style.visibility === "hidden") hidden.push(el.dataset.id ?? "?");
      }
    }).observe(document.querySelector(".react-flow__nodes")!, { subtree: true, attributes: true, attributeFilter: ["style"] });
  });

  // Five more laps on screen: ten nodes that ended at least, as many changes of state.
  const from = await lap(page);
  await expect.poll(() => lap(page), { timeout: 15_000 }).toBeGreaterThanOrEqual(from + 5);

  expect(await page.evaluate(() => (window as unknown as { __hidden: string[] }).__hidden)).toEqual([]);
});

test("a click on a node opens the panel of that node while the Run moves", async ({ page, baseURL }) => {
  await openMovingRun(page, baseURL!);
  const opened = page.getByTestId("inspector-pane-run").locator(".ri-nh__name");
  for (let i = 0; i < 8; i++) {
    // The background first: nothing selected, the app shows the running node.
    const pane = (await page.locator(".react-flow__pane").boundingBox())!;
    await page.mouse.click(pane.x + 30, pane.y + pane.height - 60);
    await expect(opened).toHaveText(/^p[io]ng$/);

    // A press held 80 ms, like a person's.
    const box = (await cardOf(page, "target").boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.waitForTimeout(80);
    await page.mouse.up();
    await expect(opened).toHaveText("target");
  }
});
