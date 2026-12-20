// release-main.mjs, the step of the CI of `main`, on a throwaway repository and its bare remote.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fixture, fragment } from "./fixture.mjs";

/** The fixture with `origin`, a bare repository holding its `main`; `remote(...)` runs git there. */
function withRemote(t, files) {
  const repo = fixture(t, files);
  const bare = path.join(repo.dir, "..", `${path.basename(repo.dir)}-origin.git`);
  t.after(() => fs.rmSync(bare, { recursive: true, force: true }));
  execFileSync("git", ["init", "-q", "--bare", "-b", "main", bare]);
  repo.git("remote", "add", "origin", bare);
  repo.git("push", "-q", "origin", "main");
  const remote = (...args) => execFileSync("git", ["--git-dir", bare, ...args], { encoding: "utf8" }).trim();
  return { ...repo, bare, remote };
}

const versionOf = (repo) => /^\[workspace\.package\][^[]*?\nversion = "([^"]+)"/m.exec(repo.read("Cargo.toml"))[1];
const fragments = {
  "changelog.d/CORE-1-fix-a.md": fragment("patch", "- Fixed: a."),
  "changelog.d/CORE-2-new-b.md": fragment("minor", "- A new b."),
};

test("DRY_RUN shows the plan and commits, tags and pushes nothing", (t) => {
  const repo = withRemote(t, fragments);
  const head = repo.remote("rev-parse", "main");
  const { code, out } = repo.run("release-main.mjs", { DRY_RUN: "1" });
  assert.equal(code, 0, out);
  assert.match(out, /\(minor, from: CORE-2-new-b\.md\)/);
  assert.match(out, /DRY_RUN: no commit, no tag, no push/);
  assert.equal(repo.git("rev-parse", "HEAD"), head);
  assert.equal(repo.remote("rev-parse", "main"), head);
  assert.equal(repo.remote("tag", "--list"), "");
});

test("fragments left: the release commit and its tag reach main together, then a rerun does nothing", (t) => {
  const repo = withRemote(t, fragments);
  const { code, out } = repo.run("release-main.mjs");
  assert.equal(code, 0, out);
  const version = versionOf(repo);
  assert.equal(repo.remote("log", "-1", "--format=%s", "main"), `chore(release): v${version}`);
  assert.equal(repo.remote("rev-parse", `v${version}^{commit}`), repo.remote("rev-parse", "main"));
  assert.match(out, new RegExp(`v${version.replace(/\./g, "\\.")} is published by release\\.yml`));
  const again = repo.run("release-main.mjs");
  assert.equal(again.code, 0, again.out);
  assert.match(again.out, /No fragment[\s\S]*exists already: nothing to release/);
});

test("no fragment and a version without its tag: the tag alone is pushed", (t) => {
  const repo = withRemote(t);
  const head = repo.remote("rev-parse", "main");
  const { code, out } = repo.run("release-main.mjs");
  assert.equal(code, 0, out);
  assert.equal(repo.remote("rev-parse", "main"), head);
  assert.equal(repo.remote("rev-parse", `v${versionOf(repo)}^{commit}`), head);
});

test("main moved since the run started: nothing is pushed, the newer run releases", (t) => {
  const repo = withRemote(t, fragments);
  const other = path.join(repo.dir, "..", `${path.basename(repo.dir)}-other`);
  t.after(() => fs.rmSync(other, { recursive: true, force: true }));
  execFileSync("git", ["clone", "-q", repo.bare, other]);
  const id = ["-c", "user.name=t", "-c", "user.email=t@t"];
  execFileSync("git", [...id, "commit", "-q", "--allow-empty", "-m", "fix: newer"], { cwd: other });
  execFileSync("git", ["push", "-q", "origin", "main"], { cwd: other });
  const newer = repo.remote("rev-parse", "main");
  const { code, out } = repo.run("release-main.mjs");
  assert.equal(code, 0, out);
  assert.match(out, /main moved since this run started: nothing pushed/);
  assert.equal(repo.remote("rev-parse", "main"), newer);
  assert.equal(repo.remote("tag", "--list"), "");
  assert.equal(repo.git("tag", "--list"), "");
});

test("a tag already on the new version stops the release before anything is pushed", (t) => {
  const repo = withRemote(t, fragments);
  const head = repo.remote("rev-parse", "main");
  const dry = repo.run("release-bump.mjs", { DRY_RUN: "1" }).out;
  const next = /Workspace: \S+ -> (\S+)/.exec(dry)[1];
  repo.git("tag", `v${next}`);
  repo.git("push", "-q", "origin", `v${next}`);
  const { code, out } = repo.run("release-main.mjs");
  assert.equal(code, 1);
  assert.match(out, new RegExp(`v${next.replace(/\./g, "\\.")} exists already: the bump would publish nothing`));
  assert.equal(repo.remote("rev-parse", "main"), head);
});

test("a push the remote refuses for another reason than main moving is an error", (t) => {
  const repo = withRemote(t, fragments);
  const head = repo.remote("rev-parse", "main");
  fs.writeFileSync(path.join(repo.bare, "hooks", "pre-receive"), "#!/bin/sh\necho 'no permission' >&2\nexit 1\n", { mode: 0o755 });
  const { code, out } = repo.run("release-main.mjs");
  assert.equal(code, 1, out);
  assert.match(out, /push refused: [\s\S]*no permission/);
  assert.equal(repo.remote("rev-parse", "main"), head);
  assert.equal(repo.git("tag", "--list"), "");
});
