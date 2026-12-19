// The guard of the Version de contrat (CORE-458): a release whose wire or UI
// surface changed must move the contract number, or say why it need not.
//
// The surface is the extension API, the kit, the front's shared module and what
// it serves under /shared/. What a script can see is the conventional commits:
// a `feat` or a breaking commit that touches those paths adds to the surface
// (a minor) or breaks it (a major). A `fix`, a `docs` or a `chore` is not judged:
// it may well change meaning, which only the frozen extension of the core's
// suite catches. That limit is documented in the development guide.
//
// A commit that touches the surface and moves nothing says so with a trailer:
//   Contract: unchanged (<why>)

import { proposeLevel } from "./level.mjs";

export const CONTRACT_PATHS = [
  "crates/pdo-extension-api/src/",
  "crates/pdo-extension-kit/src/",
  "frontend/src/shared/extensions/",
  "frontend/public/shared/",
];

const CONTRACT_FILE = "crates/pdo-extension-api/src/contract.rs";

/** `{ major, minor }` from the text of `contract.rs`. */
export function readContract(text) {
  const major = /^pub const CONTRACT_MAJOR: u32 = (\d+);$/m.exec(text);
  const minor = /^pub const CONTRACT_MINOR: u32 = (\d+);$/m.exec(text);
  if (!major || !minor) throw new Error(`${CONTRACT_FILE}: no CONTRACT_MAJOR / CONTRACT_MINOR line`);
  return { major: Number(major[1]), minor: Number(minor[1]) };
}

export const UNCHANGED = /^Contract: unchanged \(.+\)\s*$/m;

/**
 * The commits that changed the surface by adding to it or breaking it, minus
 * those that declared the contract unchanged.
 */
export function surfaceChanges(commits) {
  return commits.filter(({ message, files }) => {
    if (!files.some((f) => CONTRACT_PATHS.some((p) => f.startsWith(p)))) return false;
    if (UNCHANGED.test(message)) return false;
    const level = proposeLevel([{ message, files }]).level;
    return level === "minor" || level === "major";
  });
}

/**
 * Whether the release may go: `{ ok, reasons }`. Refused when the surface
 * changed (see above) and the contract number is the one of the last tag.
 * `before` and `after` are `{ major, minor }`.
 */
export function checkContract(commits, before, after) {
  const moved = before.major !== after.major || before.minor !== after.minor;
  if (moved) {
    const backwards = after.major < before.major || (after.major === before.major && after.minor < before.minor);
    return backwards ? { ok: false, reasons: [`the contract goes backwards: ${before.major}.${before.minor} -> ${after.major}.${after.minor}`] } : { ok: true, reasons: [] };
  }
  const changes = surfaceChanges(commits);
  if (changes.length === 0) return { ok: true, reasons: [] };
  return {
    ok: false,
    reasons: changes.map(({ message }) => message.split("\n", 1)[0]),
  };
}

export { CONTRACT_FILE };
