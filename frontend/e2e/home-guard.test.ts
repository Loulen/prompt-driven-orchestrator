import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

// CORE-589: the e2e harness never writes into the real home. Only
// `e2e-home.ts` reads it (the toolchains, the gitconfig); every spec goes
// through `E2E_HOME` (helpers.ts), the e2e daemon's temporary home.

const E2E_DIR = path.dirname(fileURLToPath(import.meta.url));
// The fake `claude` runs under a journey's daemon: its HOME is that daemon's temporary one.
const ALLOWED = new Set(["e2e-home.ts", "e2e-home.test.ts", "home-guard.test.ts", "world/agent/claude.mjs"]);
const REAL_HOME = [/\bhomedir\s*\(/, /process\.env\.HOME\b/, /process\.env\[\s*["']HOME["']\s*\]/];

function sources(dir: string): string[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return entry.name === "node_modules" ? [] : sources(full);
    return /\.(ts|mts|js|mjs)$/.test(entry.name) ? [full] : [];
  });
}

describe("the e2e harness and the real home", () => {
  it("reads the real home only in e2e-home.ts", () => {
    const offenders = sources(E2E_DIR)
      .filter((file) => !ALLOWED.has(path.relative(E2E_DIR, file)))
      .filter((file) => {
        const text = fs.readFileSync(file, "utf8");
        return REAL_HOME.some((pattern) => pattern.test(text));
      })
      .map((file) => path.relative(E2E_DIR, file));
    expect(offenders).toEqual([]);
  });
});
