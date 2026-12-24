#!/usr/bin/env node
// `make unreleased-to-fragment NAME=<ticket>-<slug> LEVEL=patch|minor|major [API_LEVEL=…]`:
// the CHANGELOG's `## Unreleased` entry, written under the former model, becomes the
// fragment `changelog.d/<NAME>.md` (ADR-0095). For the switch, and for a merge that
// brings such an entry from a branch still on the former model.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { unreleasedToFragment } from "./lib/changelog.mjs";
import { FRAGMENT_DIR, parseFragment, writeFragment } from "./lib/fragments.mjs";

const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim();

try {
  const { NAME: name, LEVEL: level, API_LEVEL: api } = process.env;
  if (!name || !level) throw new Error("NAME=<ticket>-<slug> and LEVEL=patch|minor|major are required");
  const file = `${name}.md`;
  const target = path.join(root, FRAGMENT_DIR, file);
  if (fs.existsSync(target)) throw new Error(`${FRAGMENT_DIR}/${file} exists already`);
  const changelogPath = path.join(root, "CHANGELOG.md");
  const { changelog, body } = unreleasedToFragment(fs.readFileSync(changelogPath, "utf8"));
  const text = writeFragment({ level, api: api || null, body });
  parseFragment(file, text); // the name and the levels, checked before anything is written
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, text);
  fs.writeFileSync(changelogPath, changelog);
  console.log(`## Unreleased moved to ${FRAGMENT_DIR}/${file} (level ${level}${api ? `, api ${api}` : ""}).`);
} catch (error) {
  console.error(`unreleased-to-fragment: ${error.message}`);
  process.exit(1);
}
