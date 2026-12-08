import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { CONTRACT_FILE, checkContract, readContract, surfaceChanges } from "../lib/contract.mjs";

const commit = (message, files = []) => ({ message, files });
const V1 = { major: 1, minor: 0 };

test("the contract is read from the repository's own contract.rs", () => {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
  const { major, minor } = readContract(fs.readFileSync(path.join(root, CONTRACT_FILE), "utf8"));
  assert.ok(Number.isInteger(major) && Number.isInteger(minor));
  assert.throws(() => readContract("nothing"), /CONTRACT_MAJOR/);
});

test("a feat or a breaking commit on the wire or the UI surface needs the number to move", () => {
  const added = commit("feat(api): a new hook", ["crates/pdo-extension-api/src/extension.rs"]);
  const broke = commit("refactor(ui)!: rename a slot", ["frontend/src/shared/extensions/store.ts"]);
  assert.equal(checkContract([added], V1, V1).ok, false);
  assert.deepEqual(checkContract([added], V1, V1).reasons, ["feat(api): a new hook"]);
  assert.equal(checkContract([broke], V1, V1).ok, false);
  assert.equal(checkContract([added, broke], V1, { major: 1, minor: 1 }).ok, true);
  assert.equal(checkContract([broke], V1, { major: 2, minor: 0 }).ok, true);
});

test("a commit outside the surface, or a fix on it, is not judged", () => {
  assert.equal(checkContract([commit("feat(run): a button", ["frontend/src/run/Button.tsx"])], V1, V1).ok, true);
  assert.equal(checkContract([commit("fix(api): a typo", ["crates/pdo-extension-api/src/lib.rs"])], V1, V1).ok, true);
  assert.equal(checkContract([commit("docs: a guide", ["docs/reference/extension-development.md"])], V1, V1).ok, true);
  assert.equal(checkContract([], V1, V1).ok, true);
});

test("a commit that says the contract is unchanged, and why, is let through", () => {
  const files = ["crates/pdo-extension-api/src/extension.rs"];
  const said = commit("feat(api): an internal helper\n\nContract: unchanged (not visible to an extension)", files);
  assert.deepEqual(surfaceChanges([said]), []);
  assert.equal(surfaceChanges([commit("feat(api): x\n\nContract: unchanged", files)]).length, 1);
});

test("the number never goes backwards", () => {
  assert.equal(checkContract([], { major: 2, minor: 1 }, { major: 2, minor: 0 }).ok, false);
  assert.equal(checkContract([], { major: 2, minor: 1 }, { major: 1, minor: 9 }).ok, false);
});
