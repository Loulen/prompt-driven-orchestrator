import { test, expect } from "@playwright/test";
import type { Page, Route } from "@playwright/test";

// CORE-725: what a person types on the Review page survives any reload of the
// diff. The real `@git-diff-view/react` mounts its whole view again at each new
// diff and at each file text that arrives: only a browser shows whether a key
// typed in the middle of that is lost, or goes to the page and its one-letter
// shortcuts (`v` marks a file « Viewed », `u` switches Split / Unified).
//
// The daemon serves the page; the Run, its refs, its diff and its files are
// answered by the browser (`page.route`), so that each answer lands in the
// middle of a sentence.

const RUN_ID = "20260101-000000-typing";
const TARGET = "src/b.txt";
const LINE = 60;
const LENGTH = 400;

const text = (path: string) => Array.from({ length: LENGTH }, (_, i) => `${path} line ${i + 1}`);

/** A file whose added lines are `added`, each in a hunk of its own with 3 lines of context. */
function file(path: string, added: number[]) {
  const hunks = added.map((n, i) => ({
    old_start: n - 3 - i,
    old_lines: 6,
    new_start: n - 3,
    new_lines: 7,
    header: "",
    lines: [-3, -2, -1, 0, 1, 2, 3].map((d) => ({
      kind: d === 0 ? "add" : "context",
      content: `${path} line ${n + d}`,
      old_no: d === 0 ? null : n + d - i - (d > 0 ? 1 : 0),
      new_no: n + d,
    })),
  }));
  return { old_path: path, new_path: path, status: "modified", binary: false, additions: added.length, deletions: 0, hunks };
}

const diffOf = (files: ReturnType<typeof file>[]) => ({
  from_ref: "fork",
  to_ref: "worktree",
  from_sha: "a".repeat(40),
  to_sha: "b".repeat(40),
  three_dot: true,
  files,
  additions: files.length,
  deletions: 0,
  files_changed: files.length,
});
const FILES = [file("src/a.txt", [10, 60]), file(TARGET, [10, LINE]), file("src/c.txt", [10])];

const run = {
  run_id: RUN_ID,
  status: "running",
  pipeline_name: "typing",
  input: "x",
  started_at: "2026-01-01T00:00:00Z",
  nodes: {},
  edges: [],
  node_defs: [],
  loop_states: {},
  foreach_states: {},
  collection_states: {},
  switch_states: {},
  sandbox: "off",
  sessions_spawned: 0,
  has_manager: true,
  review_comments: [],
};
// A running Run on its working tree: the page always offers Reload.
const refs = {
  default_from: "fork",
  default_to: "worktree",
  refs: [
    { id: "fork", kind: "fork", label: "Fork point", git_ref: "a", sha: "a".repeat(40) },
    { id: "tip", kind: "tip", label: "Run tip", git_ref: `pdo/run-${RUN_ID}`, sha: "b".repeat(40) },
    { id: "worktree", kind: "worktree", label: "Working tree", git_ref: "w", sha: "b".repeat(40) },
  ],
  deliveries: [],
};

/** An answer that waits for the test once held. */
class Gate {
  private waiting: (() => void)[] = [];
  private held = false;
  hold() {
    this.held = true;
  }
  async pass() {
    if (this.held) await new Promise<void>((r) => this.waiting.push(r));
  }
  asked = () => this.waiting.length;
  release() {
    this.held = false;
    this.waiting.splice(0).forEach((r) => r());
  }
}

async function open(page: Page, view: "split" | "unified" = "split", holdTexts = false) {
  const daemon = { files: FILES, diffs: new Gate(), texts: new Gate(), sent: [] as string[] };
  if (holdTexts) daemon.texts.hold();
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.addInitScript((v) => {
    localStorage.setItem("pdo.review.view", v);
    // Every key that did not go to the box: the page's shortcuts would take it.
    const lost: string[] = [];
    Object.assign(window, { lostKeys: lost });
    window.addEventListener("keydown", (e) => (e.target as HTMLElement).tagName === "TEXTAREA" || lost.push(e.key), true);
  }, view);
  const base = `/runs/${RUN_ID}`;
  await page.route(
    (url) => url.pathname.startsWith(base) && !url.pathname.endsWith("/review"),
    async (route: Route) => {
      const url = new URL(route.request().url());
      const rest = url.pathname.slice(base.length);
      if (rest === "") return route.fulfill({ json: run });
      if (rest === "/refs") return route.fulfill({ json: refs });
      if (rest === "/diff/structured") {
        await daemon.diffs.pass();
        return route.fulfill({ json: diffOf(daemon.files) });
      }
      if (rest === "/file") {
        await daemon.texts.pass();
        return route.fulfill({ body: text(url.searchParams.get("path") ?? "").join("\n") + "\n", contentType: "text/plain" });
      }
      if (rest === "/review/comments/send") {
        const { comments } = route.request().postDataJSON() as { comments: { text: string }[] };
        daemon.sent.push(...comments.map((c) => c.text));
        return route.fulfill({ json: { sent: [], batch_id: "b", manager_started: false } });
      }
      if (rest.startsWith("/review/comments")) return route.fulfill({ json: { comments: [] } });
      if (rest === "/review/repos") return route.fulfill({ json: { repos: [], read_only: [] } });
      return route.fulfill({ json: [] });
    },
  );
  await page.goto(`${base}/review`);
  await expect(card(page)).toHaveAttribute("data-content", holdTexts ? "loading" : "ready");
  await expect(page.getByTestId("review-view-toggle")).toHaveAttribute("data-view", view);
  return daemon;
}

const card = (page: Page) => page.locator(`[data-testid="review-file"][data-path="${TARGET}"]`);
const field = (page: Page) => page.getByTestId("review-editor-text");

/** `+` on the added line of the target. */
async function plus(page: Page) {
  const row = card(page).locator("tr").filter({ hasText: `${TARGET} line ${LINE}` }).last();
  await row.scrollIntoViewIfNeeded();
  await row.hover();
  await row.locator("button.diff-add-widget").last().click();
  await expect(field(page)).toBeFocused();
}

const SENTENCE = "give up vain jokes, unpack nice vocabulary, and keep every jump in view";
/** Types the sentence at a person's pace; `event` happens in the middle of it. */
async function typeAcross(page: Page, event: () => Promise<void> | void) {
  const half = Math.floor(SENTENCE.length / 2);
  await page.keyboard.type(SENTENCE.slice(0, half), { delay: 15 });
  await event();
  await page.keyboard.type(SENTENCE.slice(half), { delay: 15 });
}
/** The whole box, its buttons included, is on screen and no longer moves. */
async function boxStaysInView(page: Page) {
  const editor = page.getByTestId("review-comment-editor");
  await expect(page.locator('[data-testid="review-file"][data-content="loading"]')).toHaveCount(0);
  await expect(editor).toBeInViewport({ ratio: 1 });
  const y = (await editor.boundingBox())?.y;
  await page.waitForTimeout(500);
  await expect(editor).toBeInViewport({ ratio: 1 });
  expect((await editor.boundingBox())?.y).toBe(y);
}
/** The whole sentence is in the box, on screen, with the keyboard; no key reached the page. */
async function nothingLost(page: Page, view = "split") {
  await expect(field(page)).toHaveValue(SENTENCE);
  await expect(field(page)).toBeFocused();
  await expect(field(page)).toBeInViewport();
  expect(await page.evaluate(() => (window as unknown as { lostKeys: string[] }).lostKeys)).toEqual([]);
  await expect(page.locator('[data-testid="review-file"][data-viewed="true"]')).toHaveCount(0);
  await expect(page.getByTestId("review-view-toggle")).toHaveAttribute("data-view", view);
}
const reloadButton = (page: Page) => page.getByTestId("review-worktree-note").getByRole("button");

for (const view of ["split", "unified"] as const) {
  test(`the text of the file arrives in the middle of a sentence (${view})`, async ({ page }) => {
    const daemon = await open(page, view, true);
    await plus(page);
    await typeAcross(page, () => daemon.texts.release());
    await expect(card(page)).toHaveAttribute("data-content", "ready");
    await nothingLost(page, view);
  });
}

for (const kind of ["new comment", "draft being edited"] as const) {
  test(`Reload in the middle of a sentence (${kind})`, async ({ page }) => {
    const daemon = await open(page);
    await plus(page);
    if (kind === "draft being edited") {
      await page.keyboard.type("OLD");
      await page.getByTestId("review-editor-save").click();
      await page.getByTestId("review-comment").hover();
      await page.getByTestId("review-comment-edit").click();
      await expect(field(page)).toBeFocused();
      await page.keyboard.press("ControlOrMeta+a");
    }
    daemon.diffs.hold();
    daemon.files = [file("src/a.txt", [10, 30, 60]), ...FILES.slice(1)];
    await typeAcross(page, async () => {
      // A double click: the second one lands on « Reloading… ».
      await reloadButton(page).dblclick();
      await expect(reloadButton(page)).toHaveText("Reloading…");
      await expect(card(page)).toBeVisible();
      // The new diff lands while the rest is typed.
      setTimeout(() => daemon.diffs.release(), 200);
    });
    await expect(reloadButton(page)).toHaveText("Reload");
    await expect(card(page)).toHaveAttribute("data-content", "ready");
    await nothingLost(page);
    await page.getByTestId("review-editor-send").click();
    await expect.poll(() => daemon.sent).toEqual([SENTENCE]);
  });
}

test("while the text of the file loads, each line number shows its own text", async ({ page }) => {
  await open(page, "unified", true);
  // Two hunks of seven lines, without their `@@` rows: the number of the new side, then the text.
  const lines = (await card(page).locator("tr.diff-line").allInnerTexts())
    .map((t) => t.replace(/\s+/g, " ").trim())
    .filter((t) => !t.startsWith("@@"));
  expect(lines).toHaveLength(14);
  expect(lines.filter((t) => !/\b(\d+) .*line \1$/.test(t))).toEqual([]);
});

for (const view of ["split", "unified"] as const) {
  for (const tab of ["write", "preview"] as const) {
    test(`Reload without the line, before another key: the box stays in view (${view}, ${tab})`, async ({ page }) => {
      const daemon = await open(page, view);
      await plus(page);
      await page.keyboard.type(SENTENCE);
      if (tab === "preview") await page.getByTestId("review-editor-preview").click();
      // Long files above it: the cards grow as their body renders.
      daemon.files = [file("src/a.txt", [10, 60, 110, 160, 210, 260]), file(TARGET, [10])];
      await reloadButton(page).click();
      await expect(page.getByTestId("review-orphan-drafts")).toBeVisible();
      await boxStaysInView(page);
    });
  }
}

test("Reload without the line, then without the file", async ({ page }) => {
  const daemon = await open(page);
  await plus(page);
  daemon.files = [FILES[0], file(TARGET, [10])];
  await typeAcross(page, () => reloadButton(page).click());
  const group = page.getByTestId("review-orphan-drafts");
  await expect(group).toContainText("1 draft on a line that changed");
  await expect(group.getByTestId("review-editor-text")).toBeFocused();
  await nothingLost(page);

  daemon.files = [FILES[0]];
  await reloadButton(page).click();
  await expect(page.getByTestId("review-toast")).toHaveText("This file is no longer in the diff. Your comment is kept as a draft.");
  // The rest of the sentence comes as the box closes: no shortcut takes it.
  await page.keyboard.type("jump up, vain", { delay: 15 });
  await expect(field(page)).toHaveCount(0);
  await expect(page.getByTestId("review-view-toggle")).toHaveAttribute("data-view", "split");
  await expect(page.locator('[data-testid="review-file"][data-viewed="true"]')).toHaveCount(0);
  await expect(page.getByTestId("review-comment-row")).toContainText(SENTENCE.slice(0, 20));
});
