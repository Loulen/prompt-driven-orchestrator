import { test, expect } from "@playwright/test";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import * as os from "node:os";
import { cleanupRuns, runMultipart, showTerminalTab } from "./helpers";

// Layer 3b — Inline xterm.js terminal (refs #55, ADR 0004).
// Verifies:
// 1. Selecting a running node renders the <TmuxTerminal> component.
// 2. The terminal connects via WebSocket and shows live status.
// 3. Typing into the terminal echoes back through the PTY bridge.

const PIPELINE_NAME = `e2e-inline-terminal-${process.pid}-${Date.now()}`;
// Instance pipelines live under `$HOME/.pdo/pipelines` (ADR-0059), not in the
// repo: a file seeded under `<repo>/.pdo/pipelines` never reaches the list.
const PIPELINE_DIR = path.join(os.homedir(), ".pdo", "pipelines");
const PIPELINE_PATH = path.join(PIPELINE_DIR, `${PIPELINE_NAME}.yaml`);

// Post-refonte the parser requires exactly one start node (zero inputs, one
// `user_prompt` output) and one end node (zero outputs, one `result` input).
// The middle node id is `echoer` so the daemon-wide stub dispatcher
// (playwright.config.ts) runs `cat` for it — typed input echoes back through
// the PTY bridge, which the keystroke test below asserts.
const SEED_YAML = `name: ${PIPELINE_NAME}
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
    view: { x: 100, y: 0 }
  - id: echoer
    name: echoer
    type: agent
    isolated_worktree: false
    inputs:
      - name: in
    outputs:
      - name: out
    view: { x: 100, y: 150 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
    view: { x: 100, y: 300 }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: echoer, port: in }
  - source: { node: echoer, port: out }
    target: { node: end, port: result }
`;

const createdRunIds: string[] = [];

test.beforeAll(async () => {
  await fs.mkdir(PIPELINE_DIR, { recursive: true });
  await fs.writeFile(PIPELINE_PATH, SEED_YAML);
});

test.afterAll(async () => {
  await fs.rm(PIPELINE_PATH, { force: true });
  await cleanupRuns(...createdRunIds);
});

test("selecting a running node shows inline xterm terminal", async ({
  page,
  baseURL,
}) => {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({
    timeout: 10_000,
  });

  const resp = await page.request.post(`${baseURL}/runs`, {
    multipart: runMultipart({
      pipeline: PIPELINE_NAME,
      input: "e2e inline terminal test",
    }),
  });
  expect(resp.status()).toBe(201);
  const { run_id } = await resp.json();
  createdRunIds.push(run_id);

  await page.getByText(run_id.slice(0, 20)).first().click({ timeout: 5_000, position: { x: 5, y: 5 } });
  await page.waitForTimeout(500);
  const workerNode = page.getByText("echoer", { exact: true }).first();
  await expect(workerNode).toBeVisible({ timeout: 3_000 });
  await workerNode.click();
  await showTerminalTab(page);

  const terminal = page.getByTestId("tmux-terminal");
  await expect(terminal).toBeVisible({ timeout: 5_000 });

  // xterm.js (v6, no canvas/webgl addon) uses the DOM renderer, so the rendered
  // screen is `.xterm-screen`/`.xterm-rows`, not a <canvas>.
  const xtermContainer = page.getByTestId("xterm-container");
  await expect(xtermContainer.locator(".xterm-screen").first()).toBeVisible({
    timeout: 5_000,
  });

  // Alone on the session, the bar names no role, only the connection (CORE-223).
  await expect(terminal.getByTestId("term-mode")).toHaveText(/attached · live|connected/, { timeout: 5_000 });

  // Type into the terminal — `cat` echoes back through the PTY bridge
  await xtermContainer.click();
  await page.keyboard.type("echo hello\n", { delay: 50 });

  await expect(async () => {
    const text = await page.evaluate(() => {
      const rows = document.querySelector(
        '[data-testid="xterm-container"] .xterm-rows',
      );
      return rows?.textContent ?? "";
    });
    expect(text).toContain("hello");
  }).toPass({ timeout: 5_000 });

  const sessionName = `pdo-${run_id}-echoer-iter-1`;
  const { execSync } = await import("node:child_process");
  try {
    execSync(`tmux kill-session -t ${sessionName}`, { stdio: "ignore" });
  } catch {
    // session may already be dead
  }
});

test("terminal toolbar shows expand and detach buttons", async ({
  page,
  baseURL,
}) => {
  await page.goto("/");
  await expect(page.getByLabel("Daemon: connected")).toBeVisible({
    timeout: 10_000,
  });

  const resp = await page.request.post(`${baseURL}/runs`, {
    multipart: runMultipart({
      pipeline: PIPELINE_NAME,
      input: "e2e toolbar test",
    }),
  });
  expect(resp.status()).toBe(201);
  const { run_id } = await resp.json();
  createdRunIds.push(run_id);

  await page.getByText(run_id.slice(0, 20)).first().click({ timeout: 5_000, position: { x: 5, y: 5 } });
  await page.waitForTimeout(500);
  const workerNode = page.getByText("echoer", { exact: true }).first();
  await expect(workerNode).toBeVisible({ timeout: 3_000 });
  await workerNode.click();
  await showTerminalTab(page);

  const terminal = page.getByTestId("tmux-terminal");
  await expect(terminal).toBeVisible({ timeout: 5_000 });

  await expect(page.getByTestId("term-expand")).toBeVisible();
  await expect(page.getByTestId("term-detach")).toBeVisible();

  const sessionName = `pdo-${run_id}-echoer-iter-1`;
  const { execSync } = await import("node:child_process");
  try {
    execSync(`tmux kill-session -t ${sessionName}`, { stdio: "ignore" });
  } catch {
    // ok
  }
});
