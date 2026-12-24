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

/**
 * The text files citing a renamed draft, the CHANGELOG aside: `{ file, text }`, `file`
 * under the name it has after the renames, `text` rewritten. Nothing is written, so the
 * dry run shows the same plan as the release.
 */
function citingFiles(renames) {
  if (renames.length === 0) return [];
  const after = new Map(renames.map((r) => [`${ADR_DIR}/${r.from}`, `${ADR_DIR}/${r.to}`]));
  return git("ls-files", "--cached", "--others", "--exclude-standard")
    .split("\n")
    .filter((file) => file && file !== CHANGELOG && fs.existsSync(at(file)) && fs.statSync(at(file)).isFile())
    .flatMap((file) => {
      const text = fs.readFileSync(at(file), "utf8");
      if (text.includes("\u0000")) return [];
      const out = rewriteCitations(text, renames);
      return out === text ? [] : [{ file: after.get(file) ?? file, text: out }];
    });
}

const readVersionFiles = () => Object.fromEntries(VERSION_FILES.map((f) => [f, fs.readFileSync(at(f), "utf8")]));

function main() {
  const fragments = readFragments();
  if (fragments.length === 0) {
    console.log(`No fragment in ${FRAGMENT_DIR}/: nothing to release.`);
    return;
  }
  const current = readVersions(readVersionFiles());
  const levels = releaseLevels(fragments, current.api);
  const next = { workspace: bump(current.workspace, levels.level), api: bump(current.api, levels.api) };
  const renames = numberDrafts(fs.readdirSync(at(ADR_DIR)));
  // The assembled CHANGELOG, its citations rewritten like any file's: the entry printed is the one written.
  const changelog = rewriteCitations(assembleChangelog(fs.readFileSync(at(CHANGELOG), "utf8"), next.workspace, fragments), renames);
  const entry = changelog.slice(changelog.indexOf(`## ${next.workspace}\n`)).split(/\n(?=## )/)[0].trimEnd();
  const citing = citingFiles(renames);

  console.log(`${fragments.length} fragment${fragments.length === 1 ? "" : "s"}: ${fragments.map((f) => `${f.name} (${f.level}${f.api ? `, api ${f.api}` : ""})`).join(", ")}`);
  console.log(`Workspace: ${current.workspace} -> ${next.workspace} (${levels.level}, from: ${levels.reasons.join(", ")})`);
  const apiWhy = levels.apiReasons.length ? `from: ${levels.apiReasons.join(", ")}` : "no fragment touches the API";
  console.log(`Extension API and shared module: ${current.api} -> ${next.api} (${levels.api}, ${apiWhy})`);
  for (const r of renames) console.log(`ADR: ${ADR_DIR}/${r.from} -> ${ADR_DIR}/${r.to} (${r.id})`);
  if (renames.length) console.log(`Citations rewritten in ${citing.length} files${citing.length ? `: ${citing.map((c) => c.file).join(", ")}` : ""}.`);
  console.log(`CHANGELOG entry:\n\n${entry}\n`);
  if (process.env.DRY_RUN) {
    console.log("DRY_RUN: nothing written.");
    return;
  }

  for (const r of renames) fs.renameSync(at(path.join(ADR_DIR, r.from)), at(path.join(ADR_DIR, r.to)));
  for (const { file, text } of citing) fs.writeFileSync(at(file), text);
  // After the citations, and from their text: a version file may cite a draft too.
  for (const [file, text] of Object.entries(writeVersions(readVersionFiles(), next))) fs.writeFileSync(at(file), text);
  fs.writeFileSync(at(CHANGELOG), changelog);
  for (const f of fragments) fs.rmSync(at(path.join(FRAGMENT_DIR, f.name)));
  updateLock();

  // Only what the release wrote: whatever else the tree holds stays out of the commit.
  const paths = [...VERSION_FILES, CHANGELOG, FRAGMENT_DIR, ADR_DIR, ...citing.map((c) => c.file)];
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
