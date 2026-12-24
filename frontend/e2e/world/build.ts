import { execFileSync } from "node:child_process";

import { pdoBinary, REPO_ROOT } from "./daemon";

/** Builds the daemon the journeys run on, its interface included, unless `PDO_E2E_BIN` names one. */
export default function build(): void {
  if (process.env.PDO_E2E_BIN) return;
  execFileSync("cargo", ["build", "-p", "pdo-daemon", "--quiet"], { cwd: REPO_ROOT, stdio: "inherit" });
  console.log(`journeys on ${pdoBinary()}`);
}
