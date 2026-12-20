#!/usr/bin/env node
// The release step of the CI of `main` (.github/workflows/release-on-main.yml, ADR-0095),
// on the commit the push brought, in the repository of the current directory:
//
// 1. changelog fragments left: `release-bump.mjs` bumps and commits `chore(release)`;
// 2. the version has no `v<version>` tag yet: tag it;
// 3. push the commit to `main` and the tag in one atomic push. The tag starts the
//    publication (release.yml). `main` moved meanwhile: the push is refused and nothing
//    is published; the run of that newer push, queued behind this one, releases it all.
//
//   DRY_RUN=1                print the plan, commit, tag and push nothing
//   RELEASE_REMOTE=origin    the remote to push to
//   RELEASE_BRANCH=main      the branch released

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const remote = process.env.RELEASE_REMOTE || "origin";
const branch = process.env.RELEASE_BRANCH || "main";
const dryRun = Boolean(process.env.DRY_RUN);
const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim();
const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();

const workspaceVersion = () => /^\[workspace\.package\][^[]*?\nversion = "([^"]+)"/m.exec(fs.readFileSync(path.join(root, "Cargo.toml"), "utf8"))?.[1];

function main() {
  const before = git("rev-parse", "HEAD");
  // The bump, or its plan under DRY_RUN; it says itself when no fragment is left.
  execFileSync("node", [path.join(here, "release-bump.mjs")], { cwd: root, stdio: "inherit", env: process.env });
  if (dryRun) {
    console.log("DRY_RUN: no commit, no tag, no push.");
    return;
  }
  const bumped = git("rev-parse", "HEAD") !== before;

  const version = workspaceVersion();
  if (!version) throw new Error("Cargo.toml: no [workspace.package] version");
  const tag = `v${version}`;
  git("fetch", "--quiet", "--tags", remote);
  const tagged = git("tag", "--list", tag) !== "";
  if (!bumped && tagged) {
    console.log(`${tag} exists already: nothing to release.`);
    return;
  }
  // A tag already on the new version would leave the release commit unpublished.
  if (bumped && tagged) throw new Error(`${tag} exists already: the bump would publish nothing; remove the stray tag first`);
  if (!tagged) git("tag", "-a", tag, "-m", `PDO ${tag}`);
  const refs = [...(bumped ? [`HEAD:refs/heads/${branch}`] : []), ...(tagged ? [] : [`refs/tags/${tag}`])];
  try {
    git("push", "--atomic", remote, ...refs);
  } catch (error) {
    if (!tagged) git("tag", "-d", tag);
    // Only a refusal because main moved is expected; a lost permission is an error.
    const behind = /\[rejected\]|non-fast-forward|fetch first/.test(String(error.stderr));
    git("fetch", "--quiet", remote, branch);
    if (behind && git("rev-parse", "FETCH_HEAD") !== before) {
      console.log(`${branch} moved since this run started: nothing pushed; the run of the newer push releases it.`);
      return;
    }
    throw new Error(`push refused: ${error.stderr || error.message}`);
  }
  console.log(`Pushed ${refs.join(" and ")}: ${tag} is published by release.yml.`);
}

try {
  main();
} catch (error) {
  console.error(`release-main: ${error.message}`);
  process.exit(1);
}
