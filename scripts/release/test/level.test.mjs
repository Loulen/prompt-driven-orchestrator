import assert from "node:assert/strict";
import { test } from "node:test";
import { bump } from "../lib/level.mjs";

test("bump resets what is below the level", () => {
  assert.equal(bump("2.68.3", "patch"), "2.68.4");
  assert.equal(bump("2.68.3", "minor"), "2.69.0");
  assert.equal(bump("2.68.3", "major"), "3.0.0");
  assert.throws(() => bump("2.68", "patch"), /not a version/);
  assert.throws(() => bump("2.68.0", "huge"), /unknown level/);
});
