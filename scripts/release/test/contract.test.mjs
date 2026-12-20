import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { CONTRACT_FILE, UNCHANGED, readContract } from "../lib/contract.mjs";

test("the contract is read from the repository's own contract.rs", () => {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
  const { major, minor } = readContract(fs.readFileSync(path.join(root, CONTRACT_FILE), "utf8"));
  assert.ok(Number.isInteger(major) && Number.isInteger(minor));
  assert.throws(() => readContract("nothing"), /CONTRACT_MAJOR/);
});

test("the trailer that keeps the contract says why", () => {
  assert.match("feat: x\n\nContract: unchanged (not visible to an extension)", UNCHANGED);
  assert.doesNotMatch("feat: x\n\nContract: unchanged", UNCHANGED);
});
