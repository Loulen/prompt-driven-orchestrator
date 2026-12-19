#!/usr/bin/env node
// The `contract` step of `make test`: `node scripts/gates/contract.mjs <base>` fails
// when the diff since <base> (committed or not, untracked files included) touches the
// extension contract's surface without moving its number nor declaring it unchanged
// (lib/contract.mjs).

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { readContract } from "../release/lib/contract.mjs";
import { CONTRACT_FILE, CONTRACT_PATHS, contractVerdict } from "./lib/contract.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "pipe"] });
const lines = (text) => text.split("\n").filter(Boolean);

const base = process.argv[2];
if (!base) {
  console.error("usage: node scripts/gates/contract.mjs <base>");
  process.exit(2);
}
const changed = new Set([...lines(git("diff", "--name-only", "--no-renames", base)), ...lines(git("ls-files", "--others", "--exclude-standard"))]);
const touched = [...changed].filter((f) => CONTRACT_PATHS.some((p) => f.startsWith(p))).sort();
let before = null;
try {
  before = readContract(git("show", `${base}:${CONTRACT_FILE}`));
} catch {}
const after = readContract(fs.readFileSync(path.join(root, CONTRACT_FILE), "utf8"));
const messages = git("log", "--format=%B%x1e", `${base}..HEAD`).split("\x1e").map((m) => m.trim()).filter(Boolean);
const { ok, message } = contractVerdict({ touched, before, after, messages });
(ok ? console.log : console.error)(`${ok ? "ok" : "error"}: ${message}`);
process.exit(ok ? 0 : 1);
