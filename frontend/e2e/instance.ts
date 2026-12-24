import { expect, test as base } from "@playwright/test";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { E2E_BASE_URL, E2E_PORT, E2E_TARGET_REPO } from "./helpers";
import { Daemon } from "./world/daemon";
import { Repository } from "./world/repository";

export { expect };
export type { Browser, BrowserContext, Locator, Page, Route } from "@playwright/test";

// The PDO of these tests: one per Playwright worker, with its own port, home, tmux server,
// database and repository, kept from one file to the next. Files played side by side share
// nothing; two files played one after the other do, so each leaves the instance as it found it.
// A test that fails ends its worker: the next one starts with a new instance.

/** What a `waiter` node asks its user (waiting-alert.spec.ts). */
const WAITER_ASKS = "Which layout do you prefer?";

/**
 * What every browser of these tests remembers. The welcome window, offered by an instance without a
 * Run, covers the app: already seen. The interface at 100 %, not at its default 120 %: they measure
 * it in CSS pixels.
 */
export const STORAGE = {
  cookies: [],
  origins: [
    {
      origin: E2E_BASE_URL,
      localStorage: [
        { name: "pdo.tour.offered", value: "1" },
        { name: "pdo.ui.scale", value: "100" },
      ],
    },
  ],
};

/** No agent works here: a node's session stays up and quiet, so its node stays « running ». */
const SESSIONS = `case "$PDO_NODE_ID" in waiter) pdo wait-user --message '${WAITER_ASKS}'; exec sleep 600 ;; *) exec sleep 600 ;; esac`;

/** A README long enough for two hunks with a gap between them, no line of it twice. */
const README = ["# Workspace", "", ...Array.from({ length: 120 }, (_, i) => `Paragraph ${i + 1} of the workspace's README.`), ""].join("\n");

/** What the Runs that are gone left in the repository: a branch or a worktree no Run answers for. */
async function residue(daemon: Daemon): Promise<string[]> {
  const listed = (await (await fetch(`${daemon.url}/runs`)).json()) as { run_id: string }[];
  const git = (...args: string[]) => execFileSync("git", args, { cwd: E2E_TARGET_REPO, env: daemon.env, encoding: "utf8" }).split("\n");
  const kept = [
    ...git("branch", "--list", "pdo/*", "--format=%(refname:short)"),
    ...git("worktree", "list", "--porcelain").filter((line) => line.startsWith(`worktree ${E2E_TARGET_REPO}/.pdo/`)),
  ];
  return kept.filter((line) => line && !listed.some((run) => line.includes(run.run_id)));
}

export const test = base.extend<object, { instance: Daemon }>({
  instance: [
    // eslint-disable-next-line no-empty-pattern -- Playwright reads the names of this pattern
    async ({}, provide) => {
      const daemon = new Daemon(E2E_PORT, { PDO_SESSION_CAP: "64", PDO_TMUX_CMD_OVERRIDE: SESSIONS });
      await daemon.create();
      new Repository(E2E_TARGET_REPO, daemon.env).create({ "README.md": README, ".gitignore": "# Ignored\n/dist\n" }).withOrigin();
      await provide(daemon);
      // A Run archived then forgotten takes its branch and its worktree with it.
      await expect.poll(() => residue(daemon)).toEqual([]);
      fs.rmSync(path.dirname(E2E_TARGET_REPO), { recursive: true, force: true });
      await daemon.destroy();
    },
    { scope: "worker", auto: true, timeout: 60_000 },
  ],
  baseURL: async ({ instance }, provide) => provide(instance.url),
  storageState: STORAGE,
});
