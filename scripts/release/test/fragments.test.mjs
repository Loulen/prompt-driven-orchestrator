import assert from "node:assert/strict";
import { test } from "node:test";
import { fragmentNames, parseFragment, releaseLevels, writeFragment } from "../lib/fragments.mjs";

const f = (name, level, api = null) => ({ name, level, api, body: "- x" });

test("a fragment gives its level, its API level and its entry", () => {
  assert.deepEqual(parseFragment("CORE-12-faster-gates.md", "---\nlevel: minor\napi: patch\n---\n\n- Faster gates.\n"), {
    name: "CORE-12-faster-gates.md",
    level: "minor",
    api: "patch",
    body: "- Faster gates.",
  });
  assert.equal(parseFragment("ACD-3-x.md", "---\nlevel: patch\n---\n- y\n").api, null);
  // Spaces around the key, as the tidy check of make test accepts them.
  assert.equal(parseFragment("ACD-3-x.md", "---\n level : major\n---\n- y\n").level, "major");
});

test("writing a fragment then reading it gives it back", () => {
  const fragment = { name: "CORE-1-a.md", level: "major", api: "minor", body: "- a\n- b" };
  assert.deepEqual(parseFragment(fragment.name, writeFragment(fragment)), fragment);
});

test("an invalid fragment is refused, with what to fix", () => {
  const ok = "---\nlevel: patch\n---\n\n- x\n";
  assert.throws(() => parseFragment("faster-gates.md", ok), /<ticket>-<slug>\.md/);
  assert.throws(() => parseFragment("CORE-1-Faster.md", ok), /<ticket>-<slug>\.md/);
  assert.throws(() => parseFragment("CORE-1-a.md", "- x\n"), /no frontmatter/);
  assert.throws(() => parseFragment("CORE-1-a.md", "---\nlevel: huge\n---\n- x\n"), /level: huge: patch, minor or major/);
  assert.throws(() => parseFragment("CORE-1-a.md", "---\napi: minor\n---\n- x\n"), /no level/);
  assert.throws(() => parseFragment("CORE-1-a.md", "---\nlevel: patch\ntitle: x\n---\n- x\n"), /unknown frontmatter line "title: x"/);
  assert.throws(() => parseFragment("CORE-1-a.md", "---\nlevel: patch\n---\n\n"), /empty entry/);
});

test("the directory's README is no fragment", () => {
  assert.deepEqual(fragmentNames(["README.md", "B-2-b.md", "A-1-a.md", ".gitkeep"]), ["A-1-a.md", "B-2-b.md"]);
});

test("the workspace takes the highest level, naming the fragments that decided it", () => {
  const levels = releaseLevels([f("A-1-a.md", "patch"), f("B-2-b.md", "minor"), f("C-3-c.md", "minor")], "0.20.0");
  assert.equal(levels.level, "minor");
  assert.deepEqual(levels.reasons, ["B-2-b.md", "C-3-c.md"]);
  assert.equal(releaseLevels([f("A-1-a.md", "patch"), f("B-2-b.md", "major")], "0.20.0").level, "major");
});

test("the API takes the highest level declared for it, a major being a minor in 0.x", () => {
  const touching = [f("A-1-a.md", "major", "major"), f("B-2-b.md", "patch", "patch")];
  assert.equal(releaseLevels(touching, "0.20.0").api, "minor");
  assert.equal(releaseLevels(touching, "1.4.0").api, "major");
  assert.deepEqual(releaseLevels(touching, "1.4.0").apiReasons, ["A-1-a.md"]);
});

test("an API no fragment touches still moves by a patch, which every extension accepts", () => {
  const levels = releaseLevels([f("A-1-a.md", "major")], "0.20.0");
  assert.equal(levels.api, "patch");
  assert.deepEqual(levels.apiReasons, []);
});
