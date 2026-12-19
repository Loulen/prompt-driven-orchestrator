import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { contractVerdict } from "../lib/contract.mjs";

const V = (major, minor) => ({ major, minor });
const API = ["crates/pdo-extension-api/src/extension.rs"];

test("an untouched surface passes, whatever the number", () => {
  assert.equal(contractVerdict({ touched: [], before: V(1, 5), after: V(1, 5), messages: [] }).ok, true);
});

test("a touched surface without CONTRACT_MINOR raised nor a declaration is refused, naming CONTRACT_MINOR and the files", () => {
  const verdict = contractVerdict({ touched: API, before: V(1, 5), after: V(1, 5), messages: ["feat(api): a hook"] });
  assert.equal(verdict.ok, false);
  assert.match(verdict.message, /^CONTRACT_MINOR not raised/);
  assert.match(verdict.message, /crates\/pdo-extension-api\/src\/extension\.rs/);
  assert.match(verdict.message, /Contract: unchanged \(<why>\)/);
});

test("a raised minor or major passes; a number going backwards is refused", () => {
  assert.equal(contractVerdict({ touched: API, before: V(1, 5), after: V(1, 6), messages: [] }).ok, true);
  assert.equal(contractVerdict({ touched: API, before: V(1, 5), after: V(2, 0), messages: [] }).ok, true);
  const back = contractVerdict({ touched: API, before: V(1, 5), after: V(1, 4), messages: [] });
  assert.equal(back.ok, false);
  assert.match(back.message, /goes backwards: 1\.5 -> 1\.4/);
});

test("a commit declaring `Contract: unchanged (<why>)` passes; a bare or reasonless trailer does not", () => {
  const ok = contractVerdict({ touched: API, before: V(1, 5), after: V(1, 5), messages: ["refactor(api): split\n\nContract: unchanged (a private module)"] });
  assert.equal(ok.ok, true);
  assert.match(ok.message, /Contract: unchanged \(a private module\)/);
  assert.equal(contractVerdict({ touched: API, before: V(1, 5), after: V(1, 5), messages: ["x\n\nContract: unchanged"] }).ok, false);
});

test("a base without a contract number: the first number is a move", () => {
  assert.equal(contractVerdict({ touched: API, before: null, after: V(1, 0), messages: [] }).ok, true);
});

// The command on a throwaway repository: the diff since the base, committed or not.
test("contract.mjs refuses an uncommitted change of the API and passes once CONTRACT_MINOR moves", (t) => {
  const repo = fs.mkdtempSync(path.join(os.tmpdir(), "contract-"));
  t.after(() => fs.rmSync(repo, { recursive: true, force: true }));
  const here = path.dirname(fileURLToPath(import.meta.url));
  // The script resolves the repository from its own location: copy it with the libs it imports.
  for (const rel of ["scripts/gates/contract.mjs", "scripts/gates/lib/contract.mjs", "scripts/release/lib/contract.mjs", "scripts/release/lib/level.mjs"]) {
    fs.mkdirSync(path.join(repo, path.dirname(rel)), { recursive: true });
    fs.copyFileSync(path.join(here, "../../..", rel), path.join(repo, rel));
  }
  const git = (...args) => execFileSync("git", args, { cwd: repo, encoding: "utf8" });
  const contract = (minor) => `pub const CONTRACT_MAJOR: u32 = 1;\npub const CONTRACT_MINOR: u32 = ${minor};\n`;
  const api = path.join(repo, "crates/pdo-extension-api/src");
  fs.mkdirSync(api, { recursive: true });
  fs.writeFileSync(path.join(api, "contract.rs"), contract(5));
  fs.writeFileSync(path.join(api, "lib.rs"), "pub fn a() {}\n");
  git("init", "-q", "-b", "main");
  git("-c", "user.name=t", "-c", "user.email=t@t", "add", ".");
  git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "base");
  const run = () => {
    try {
      return { code: 0, out: execFileSync("node", ["scripts/gates/contract.mjs", "main"], { cwd: repo, encoding: "utf8", stdio: "pipe" }) };
    } catch (err) {
      return { code: err.status, out: `${err.stdout}${err.stderr}` };
    }
  };
  assert.equal(run().code, 0);
  fs.writeFileSync(path.join(api, "lib.rs"), "pub fn a() {}\npub fn b() {}\n");
  const refused = run();
  assert.equal(refused.code, 1);
  assert.match(refused.out, /error: CONTRACT_MINOR not raised.*lib\.rs/);
  fs.writeFileSync(path.join(api, "contract.rs"), contract(6));
  assert.equal(run().code, 0);
});
