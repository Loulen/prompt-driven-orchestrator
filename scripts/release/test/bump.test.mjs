// release-bump.mjs and unreleased-to-fragment.mjs on throwaway repositories.

import assert from "node:assert/strict";
import { test } from "node:test";
import { readVersions } from "../lib/versions.mjs";
import { VERSION_FILES } from "../lib/versions.mjs";
import { CHANGELOG, fixture, fragment } from "./fixture.mjs";

const versionsOf = (repo) => readVersions(Object.fromEntries(VERSION_FILES.map((f) => [f, repo.read(f)])));
const two = {
  "changelog.d/CORE-1-fix-a.md": fragment("patch", "- Fixed: a."),
  "changelog.d/CORE-2-new-b.md": fragment("minor", "- A new b."),
  "changelog.d/README.md": "How to write a fragment.\n",
  "docs/adr/draft-new-rule.md": "# New rule\n",
  "docs/note.md": "Per ADR draft-new-rule.\n",
};

test("DRY_RUN shows the minor, the entry, the ADR number and the citations to rewrite, and writes nothing", (t) => {
  const repo = fixture(t, two);
  const before = versionsOf(repo);
  const { code, out } = repo.run("release-bump.mjs", { DRY_RUN: "1" });
  assert.equal(code, 0, out);
  const [maj, min] = before.workspace.split(".").map(Number);
  assert.match(out, new RegExp(`Workspace: ${before.workspace} -> ${maj}\\.${min + 1}\\.0 \\(minor, from: CORE-2-new-b\\.md\\)`));
  assert.match(out, /no fragment touches the API/);
  assert.match(out, /docs\/adr\/draft-new-rule\.md -> docs\/adr\/0002-new-rule\.md \(ADR-0002\)/);
  assert.match(out, /Citations rewritten in 1 files: docs\/note\.md\./);
  assert.match(out, new RegExp(`CHANGELOG entry:\\n\\n## ${maj}\\.${min + 1}\\.0\\n\\n- Fixed: a\\.\\n- A new b\\.\\n\\n`));
  assert.match(out, /DRY_RUN: nothing written/);
  assert.equal(repo.git("status", "--porcelain"), "");
});

test("the bump writes versions, CHANGELOG and ADR in one commit and deletes the fragments", (t) => {
  const repo = fixture(t, two);
  // A version file that cites the draft too: its version and its citation both change.
  repo.write("Cargo.toml", `${repo.read("Cargo.toml")}# Per ADR draft-new-rule.\n`);
  repo.git("commit", "-q", "--amend", "-am", "base");
  repo.write("unrelated.txt", "left alone\n");
  const before = versionsOf(repo);
  const { code, out } = repo.run("release-bump.mjs");
  assert.equal(code, 0, out);
  const after = versionsOf(repo);
  assert.equal(after.workspace, before.workspace.replace(/\.(\d+)\.\d+$/, (_, min) => `.${Number(min) + 1}.0`));
  assert.match(repo.read("Cargo.toml"), /\n# Per ADR-0002\.\n$/);
  const [maj, min, patch] = before.api.split(".").map(Number);
  assert.equal(after.api, `${maj}.${min}.${patch + 1}`);
  assert.match(repo.git("log", "-1", "--format=%B"), new RegExp(`^chore\\(release\\): v${after.workspace.replace(/\./g, "\\.")}\\n\\nContract: unchanged`));
  assert.equal(repo.read("CHANGELOG.md"), CHANGELOG.replace("## 2.0.0", `## ${after.workspace}\n\n- Fixed: a.\n- A new b.\n\n## 2.0.0`));
  assert.equal(repo.exists("changelog.d/CORE-1-fix-a.md") || repo.exists("changelog.d/CORE-2-new-b.md"), false);
  assert.equal(repo.exists("changelog.d/README.md"), true);
  assert.equal(repo.read("docs/adr/0002-new-rule.md"), "# New rule\n");
  assert.equal(repo.read("docs/note.md"), "Per ADR-0002.\n");
  // One commit holds it all; what the tree held besides stays out of it.
  assert.equal(repo.git("status", "--porcelain"), "?? unrelated.txt");
  assert.equal(repo.git("rev-list", "--count", "HEAD"), "2");
});

test("a fragment that touches the API moves it by its level, a major counting as a minor in 0.x", (t) => {
  const repo = fixture(t, { "changelog.d/CORE-3-hook.md": fragment("major", "- **Breaking**: a hook renamed.", "major") });
  const before = versionsOf(repo);
  assert.equal(repo.run("release-bump.mjs").code, 0);
  const [maj] = before.workspace.split(".").map(Number);
  const [, min] = before.api.split(".").map(Number);
  assert.deepEqual(versionsOf(repo), { workspace: `${maj + 1}.0.0`, api: `0.${min + 1}.0` });
});

test("an invalid fragment stops the bump with every fault, and nothing is written", (t) => {
  const repo = fixture(t, {
    "changelog.d/CORE-1-a.md": fragment("huge", "- a"),
    "changelog.d/notes.md": fragment("patch", "- b"),
  });
  const { code, out } = repo.run("release-bump.mjs");
  assert.equal(code, 1);
  assert.match(out, /invalid fragments:\n {2}changelog.d\/CORE-1-a.md: level: huge[^\n]*\n {2}changelog.d\/notes.md: name it/);
  assert.equal(repo.git("status", "--porcelain"), "");
});

test("a fragment breaking a language rule stops the bump, even one that skipped make test", (t) => {
  const repo = fixture(t, {
    "changelog.d/CORE-1-a.md": fragment("patch", "- Fixed (CORE-158), see ADR draft-new-rule."),
    "docs/adr/draft-new-rule.md": "# New rule\n",
  });
  const { code, out } = repo.run("release-bump.mjs", { DRY_RUN: "1" });
  assert.equal(code, 1);
  assert.match(out, /changelog.d\/CORE-1-a.md line 5: ticket id CORE-158/);
  assert.match(out, /changelog.d\/CORE-1-a.md line 5: ADR draft draft-new-rule: the release numbers it/);
  assert.equal(repo.git("status", "--porcelain"), "");
});

test("no fragment: nothing to release, nothing written", (t) => {
  const repo = fixture(t);
  const { code, out } = repo.run("release-bump.mjs");
  assert.equal(code, 0, out);
  assert.match(out, /No fragment in changelog.d\/: nothing to release/);
  assert.equal(repo.git("status", "--porcelain"), "");
});

test("the switch: Unreleased becomes a fragment, which the next bump releases", (t) => {
  const repo = fixture(t, { "CHANGELOG.md": CHANGELOG.replace("## 2.0.0", "## Unreleased\n\n- Pending.\n\n## 2.0.0") });
  assert.match(repo.run("release-bump.mjs", { DRY_RUN: "1" }).out, /no fragment|nothing to release/i);
  repo.write("changelog.d/CORE-9-other.md", fragment("patch", "- Other."));
  assert.match(repo.run("release-bump.mjs", { DRY_RUN: "1" }).out, /still has a `## Unreleased`/);
  const moved = repo.run("unreleased-to-fragment.mjs", { NAME: "CORE-8-before-fragments", LEVEL: "minor" });
  assert.equal(moved.code, 0, moved.out);
  assert.equal(repo.read("CHANGELOG.md"), CHANGELOG);
  assert.equal(repo.read("changelog.d/CORE-8-before-fragments.md"), fragment("minor", "- Pending."));
  const bumped = repo.run("release-bump.mjs");
  assert.equal(bumped.code, 0, bumped.out);
  assert.match(repo.read("CHANGELOG.md"), /## \d+\.\d+\.0\n\n- Pending\.\n- Other\.\n\n## 2\.0\.0/);
});

test("the switch refuses a bad name or level, and writes nothing", (t) => {
  const repo = fixture(t, { "CHANGELOG.md": CHANGELOG.replace("## 2.0.0", "## Unreleased\n\n- Pending.\n\n## 2.0.0") });
  assert.match(repo.run("unreleased-to-fragment.mjs", { NAME: "pending", LEVEL: "minor" }).out, /<ticket>-<slug>/);
  assert.match(repo.run("unreleased-to-fragment.mjs", { NAME: "CORE-8-a", LEVEL: "big" }).out, /patch, minor or major/);
  assert.equal(repo.git("status", "--porcelain"), "");
});
