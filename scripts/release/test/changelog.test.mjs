import assert from "node:assert/strict";
import { test } from "node:test";
import { assembleChangelog, unreleasedToFragment } from "../lib/changelog.mjs";

const PREAMBLE = "# Changelog\n\nOne entry per version.\n\n";
const fragment = (body) => ({ name: "X-1-a.md", level: "patch", api: null, body });

test("the fragments become the version's entry, on top, in their order", () => {
  const text = `${PREAMBLE}## 2.68.0 · Themes\n\n- old\n`;
  assert.equal(
    assembleChangelog(text, "2.69.0", [fragment("- one\n"), fragment("- two,\n  wrapped")]),
    `${PREAMBLE}## 2.69.0\n\n- one\n- two,\n  wrapped\n\n## 2.68.0 · Themes\n\n- old\n`,
  );
});

test("a CHANGELOG with no entry yet gets the first one at its end", () => {
  assert.equal(assembleChangelog(PREAMBLE.trimEnd(), "1.0.0", [fragment("- one")]), "# Changelog\n\nOne entry per version.\n\n## 1.0.0\n\n- one\n");
});

test("no fragment, or an Unreleased entry still there, is refused", () => {
  assert.throws(() => assembleChangelog(`${PREAMBLE}## 2.68.0\n`, "2.69.0", []), /no fragment/);
  assert.throws(
    () => assembleChangelog(`${PREAMBLE}## Unreleased\n\n- c\n\n## 2.68.0\n`, "2.69.0", [fragment("- one")]),
    /still has a `## Unreleased`.*unreleased-to-fragment/,
  );
});

test("the switch: Unreleased leaves the CHANGELOG and its text is the fragment's", () => {
  const text = `${PREAMBLE}## Unreleased · Faster\n\n- one\n- the Unreleased word stays\n\n## 2.68.0\n\n- old\n`;
  assert.deepEqual(unreleasedToFragment(text), {
    changelog: `${PREAMBLE}## 2.68.0\n\n- old\n`,
    body: "- one\n- the Unreleased word stays",
  });
});

test("the switch refuses a CHANGELOG without Unreleased, or an empty one", () => {
  assert.throws(() => unreleasedToFragment(`${PREAMBLE}## 2.68.0\n`), /no `## Unreleased`/);
  assert.throws(() => unreleasedToFragment(`${PREAMBLE}## Unreleased\n\n## 2.68.0\n`), /empty/);
});
