// What the memory of `make test` (lib/memory.mjs) reads from the repository and keeps
// on disk: the state file in the worktree's build directory (`target/make-test/`,
// gitignored, shared by the nodes of a Run), the working tree as a git tree id, the
// tree's cleanliness and the toolchain.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const STATE = "target/make-test/state.json";

const run = (cwd, cmd, args, env) =>
  execFileSync(cmd, args, { cwd, encoding: "utf8", env, maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "pipe"] }).trim();
const attempt = (fn) => {
  try {
    return fn();
  } catch {
    return null;
  }
};

/** The state file of the worktree at `root`. */
export const statePath = (root) => path.join(root, STATE);

/** The remembered state, `{ unit, greens }`; empty when absent or unreadable. */
export function loadState(root) {
  const state = attempt(() => JSON.parse(fs.readFileSync(statePath(root), "utf8")));
  return { unit: state?.unit ?? null, greens: Array.isArray(state?.greens) ? state.greens : [] };
}

/**
 * Applies `change` to the state read again from disk, then writes it whole (a rename,
 * so a node reading it at the same time never sees half a file).
 */
export function saveState(root, change) {
  const file = statePath(root);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const tmp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, `${JSON.stringify(change(loadState(root)), null, 2)}\n`);
  fs.renameSync(tmp, file);
}

/**
 * The working tree as a git tree id: tracked files as they are on disk, untracked ones
 * not ignored included. Written through a copy of the index, the real one untouched.
 */
export function snapshotTree(root) {
  const index = run(root, "git", ["rev-parse", "--path-format=absolute", "--git-path", "index"]);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "make-test-index-"));
  try {
    const copy = path.join(dir, "index");
    if (fs.existsSync(index)) fs.copyFileSync(index, copy);
    const env = { ...process.env, GIT_INDEX_FILE: copy };
    run(root, "git", ["add", "--all", "--", "."], env);
    return run(root, "git", ["write-tree"], env);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** The files changed from `before` to `after` (two tree ids), or null when `before` is gone from git. */
export function treeDelta(root, before, after) {
  if (attempt(() => run(root, "git", ["cat-file", "-e", `${before}^{tree}`])) === null) return null;
  const out = run(root, "git", ["diff", "--name-only", "--no-renames", before, after]);
  return out ? out.split("\n") : [];
}

/** The files of the tree not committed (modified, staged or untracked, not ignored); empty on a clean tree. */
export function dirtyFiles(root) {
  // Not `run`: its trim would eat the leading space of the first line's status.
  const out = execFileSync("git", ["status", "--porcelain", "--untracked-files=all"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 });
  return out.split("\n").filter(Boolean).map((l) => l.slice(3));
}

export const headSha = (root) => run(root, "git", ["rev-parse", "HEAD"]);

/** Whether `ancestor` is `commit` or one of its ancestors. */
export const isAncestor = (root, ancestor, commit) =>
  attempt(() => run(root, "git", ["merge-base", "--is-ancestor", ancestor, commit])) !== null;

/** The toolchain a verdict holds for: rustc's release and commit, node's version. */
export function toolchain(root) {
  const rustc = attempt(() => run(root, "rustc", ["-vV"])) ?? "";
  const field = (name) => rustc.match(new RegExp(`^${name}: (.+)$`, "m"))?.[1];
  const rust = field("release") ? `rustc ${field("release")} (${(field("commit-hash") ?? "?").slice(0, 9)})` : "rustc unknown";
  return `${rust}, node ${process.version}`;
}
