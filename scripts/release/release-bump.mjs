#!/usr/bin/env node
// `make release-bump` (ADR-0095), run by the CI of `main` (release-main.mjs):
// read the changelog fragments of `changelog.d/`, take their highest level, bump
// every version, assemble the fragments into the version's CHANGELOG entry and
// delete them, number the draft ADRs and rewrite their citations, then commit
// `chore(release): vX.Y.Z`. Works on the repository of the current directory.
//
//   DRY_RUN=1   print the plan and the assembled entry, write nothing
//
// No fragment: nothing to release, exit 0. The pure parts live in lib/ and are
// tested by `node --test`.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { numberDrafts, rewriteCitations } from "./lib/adr.mjs";
import { assembleChangelog } from "./lib/changelog.mjs";
import { FRAGMENT_DIR, fragmentNames, parseFragment, releaseLevels } from "./lib/fragments.mjs";
import { bump } from "./lib/level.mjs";
import { VERSION_FILES, readVersions, writeVersions } from "./lib/versions.mjs";

const ADR_DIR = "docs/adr";
const CHANGELOG = "CHANGELOG.md";
const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim();
const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8" });
const at = (rel) => path.join(root, rel);

/** Every fragment, parsed; all the faults at once when some are wrong. */
function readFragments() {
  const dir = at(FRAGMENT_DIR);
  const names = fs.existsSync(dir) ? fragmentNames(fs.readdirSync(dir)) : [];
  const faults = [];
  const fragments = names.flatMap((name) => {
    try {
      return [parseFragment(name, fs.readFileSync(path.join(dir, name), "utf8"))];
    } catch (error) {
      faults.push(error.message);
      return [];
    }
  });
  if (faults.length) throw new Error(`invalid fragments:\n  ${faults.join("\n  ")}`);
  return fragments;
}

/** Cargo.lock follows the workspace's own versions; offline first, the index if it must. */
function updateLock() {
  if (!fs.existsSync(at("Cargo.lock"))) return;
  try {
    execFileSync("cargo", ["update", "--workspace", "--offline", "--quiet"], { cwd: root, stdio: "pipe" });
  } catch {
    execFileSync("cargo", ["update", "--workspace", "--quiet"], { cwd: root, stdio: "inherit" });
  }
}

/** Every tracked or new text file citing a renamed draft, rewritten; their paths. */
function rewriteAll(renames) {
  const rewritten = [];
  for (const file of git("ls-files", "--cached", "--others", "--exclude-standard").split("\n").filter(Boolean)) {
    const full = at(file);
    if (!fs.existsSync(full) || !fs.statSync(full).isFile()) continue;
    const text = fs.readFileSync(full, "utf8");
    if (text.includes("\u0000")) continue;
    const out = rewriteCitations(text, renames);
    if (out !== text) {
      fs.writeFileSync(full, out);
      rewritten.push(file);
    }
  }
  return rewritten;
}

function main() {
  const fragments = readFragments();
  if (fragments.length === 0) {
    console.log(`No fragment in ${FRAGMENT_DIR}/: nothing to release.`);
    return;
  }
  const files = Object.fromEntries(VERSION_FILES.map((f) => [f, fs.readFileSync(at(f), "utf8")]));
  const current = readVersions(files);
  const levels = releaseLevels(fragments, current.api);
  const next = { workspace: bump(current.workspace, levels.level), api: bump(current.api, levels.api) };
  const changelog = assembleChangelog(fs.readFileSync(at(CHANGELOG), "utf8"), next.workspace, fragments);
  const renames = numberDrafts(fs.readdirSync(at(ADR_DIR)));

  console.log(`${fragments.length} fragment${fragments.length === 1 ? "" : "s"}: ${fragments.map((f) => `${f.name} (${f.level}${f.api ? `, api ${f.api}` : ""})`).join(", ")}`);
  console.log(`Workspace: ${current.workspace} -> ${next.workspace} (${levels.level}, from: ${levels.reasons.join(", ")})`);
  const apiWhy = levels.apiReasons.length ? `from: ${levels.apiReasons.join(", ")}` : "no fragment touches the API";
  console.log(`Extension API and shared module: ${current.api} -> ${next.api} (${levels.api}, ${apiWhy})`);
  for (const r of renames) console.log(`ADR: ${ADR_DIR}/${r.from} -> ${ADR_DIR}/${r.to} (${r.id})`);
  console.log(`CHANGELOG entry:\n\n## ${next.workspace}\n\n${fragments.map((f) => f.body).join("\n")}\n`);
  if (process.env.DRY_RUN) {
    console.log("DRY_RUN: nothing written.");
    return;
  }

  for (const [file, text] of Object.entries(writeVersions(files, next))) fs.writeFileSync(at(file), text);
  fs.writeFileSync(at(CHANGELOG), changelog);
  for (const f of fragments) fs.rmSync(at(path.join(FRAGMENT_DIR, f.name)));
  updateLock();
  for (const r of renames) fs.renameSync(at(path.join(ADR_DIR, r.from)), at(path.join(ADR_DIR, r.to)));
  const rewritten = renames.length ? rewriteAll(renames) : [];
  if (renames.length) console.log(`Citations rewritten in ${rewritten.length} files${rewritten.length ? `: ${rewritten.join(", ")}` : ""}.`);

  // Only what the release wrote: whatever else the tree holds stays out of the commit.
  const paths = [...VERSION_FILES, CHANGELOG, FRAGMENT_DIR, ADR_DIR, ...rewritten];
  if (fs.existsSync(at("Cargo.lock"))) paths.push("Cargo.lock");
  // A path git knows nothing of (fragments never committed, now deleted) is no pathspec it takes.
  const known = paths.filter((p) => git("ls-files", "--cached", "--others", "--exclude-standard", "--", p).trim() !== "");
  git("add", "-A", "--", ...known);
  // The shared module's version line sits on the contract's surface; the contract number does not move.
  const message = `chore(release): v${next.workspace}\n\nContract: unchanged (version lines only)`;
  git("commit", "--quiet", "-m", message, "--", ...known);
  console.log(`Released ${next.workspace}: committed chore(release): v${next.workspace}.`);
}

try {
  main();
} catch (error) {
  console.error(`release-bump: ${error.message}`);
  process.exit(1);
}
