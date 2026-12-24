// A throwaway repository shaped like the core for the scripts of scripts/release:
// its real version files, a short CHANGELOG, an ADR and a draft, the fragments given.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { VERSION_FILES } from "../lib/versions.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const core = path.resolve(here, "../../..");
export const SCRIPTS = path.resolve(here, "..");

export const CHANGELOG = "# Changelog\n\nOne entry per version.\n\n## 2.0.0\n\n- old\n";

const ID = ["-c", "user.name=t", "-c", "user.email=t@t"];

/** `{ dir, git, run, write, read }` on a fresh committed repository, removed after the test. */
export function fixture(t, files = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "release-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const write = (rel, text) => {
    fs.mkdirSync(path.join(dir, path.dirname(rel)), { recursive: true });
    fs.writeFileSync(path.join(dir, rel), text);
  };
  const read = (rel) => fs.readFileSync(path.join(dir, rel), "utf8");
  const git = (...args) => execFileSync("git", [...ID, ...args], { cwd: dir, encoding: "utf8", stdio: "pipe" }).trim();
  for (const rel of VERSION_FILES) write(rel, fs.readFileSync(path.join(core, rel), "utf8"));
  write("CHANGELOG.md", CHANGELOG);
  write("docs/adr/0001-first.md", "# First\n");
  for (const [rel, text] of Object.entries(files)) write(rel, text);
  git("init", "-q", "-b", "main");
  git("add", ".");
  git("commit", "-qm", "base");
  /** A script of scripts/release run in the repository: `{ code, out }`. */
  const run = (script, env = {}) => {
    const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !["DRY_RUN", "RELEASE_REMOTE", "RELEASE_BRANCH", "NAME", "LEVEL", "API_LEVEL"].includes(k)));
    try {
      const out = execFileSync("node", [path.join(SCRIPTS, script)], {
        cwd: dir,
        encoding: "utf8",
        stdio: "pipe",
        env: { ...clean, GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t", ...env },
      });
      return { code: 0, out };
    } catch (err) {
      return { code: err.status, out: `${err.stdout}${err.stderr}` };
    }
  };
  return { dir, git, run, write, read, exists: (rel) => fs.existsSync(path.join(dir, rel)) };
}

export const fragment = (level, body, api) => `---\nlevel: ${level}\n${api ? `api: ${api}\n` : ""}---\n\n${body}\n`;
