// The changelog fragments (ADR-0095): a ticket writes `changelog.d/<ticket>-<slug>.md`,
// its semver level in a frontmatter, its CHANGELOG entry below. The CI of `main` reads
// them all at release time, takes the highest level and assembles the entry.
//
//   ---
//   level: minor        patch, minor or major: what the ticket asks of the workspace
//   api: minor          only when the ticket touches the extension API: its level
//   ---
//
//   - The entry, in English, in the user's terms.

import { languageFaults } from "./language.mjs";
import { LEVELS } from "./level.mjs";

export const FRAGMENT_DIR = "changelog.d";
// The directory's own documentation, not a fragment.
export const README = "README.md";
const NAME = /^[A-Z][A-Z0-9]*-\d+-[a-z0-9]+(?:-[a-z0-9]+)*\.md$/;
const FRONTMATTER = /^---\n([\s\S]*?)\n---\n([\s\S]*)$/;
const KEYS = ["level", "api"];

/** The fragment files among `names` (the entries of `changelog.d/`), in name order. */
export function fragmentNames(names) {
  return names.filter((n) => n.endsWith(".md") && n !== README).sort();
}

/**
 * `{ name, level, api, body }` from a fragment's file name and text; `api` is null when
 * the fragment does not touch the extension API. Refused, with the fix, when the name,
 * the frontmatter or the body is wrong, or the body breaks a language rule (lib/language.mjs).
 */
export function parseFragment(name, text) {
  const at = `${FRAGMENT_DIR}/${name}`;
  if (!NAME.test(name)) throw new Error(`${at}: name it <ticket>-<slug>.md, such as CORE-12-faster-gates.md`);
  const match = FRONTMATTER.exec(text.replace(/\r\n/g, "\n"));
  if (!match) throw new Error(`${at}: no frontmatter: open the file with ---, a line level: patch|minor|major, then ---`);
  const fields = {};
  for (const line of match[1].split("\n").filter((l) => l.trim() !== "")) {
    const field = /^\s*(\w+)\s*:\s*(\S+)\s*$/.exec(line);
    if (!field || !KEYS.includes(field[1])) throw new Error(`${at}: unknown frontmatter line "${line}": only level and api`);
    if (!LEVELS.includes(field[2])) throw new Error(`${at}: ${field[1]}: ${field[2]}: patch, minor or major`);
    fields[field[1]] = field[2];
  }
  if (!fields.level) throw new Error(`${at}: no level: line: patch, minor or major`);
  const body = match[2].trim();
  if (!body) throw new Error(`${at}: empty entry: write what the change brings below the frontmatter`);
  // The body starts after `---`, the frontmatter's lines and the closing `---`.
  const faults = languageFaults(at, match[2], match[1].split("\n").length + 2);
  if (faults.length) throw new Error(faults.join("\n  "));
  return { name, level: fields.level, api: fields.api ?? null, body };
}

/** The text of a fragment: the inverse of `parseFragment`. */
export function writeFragment({ level, api, body }) {
  return `---\nlevel: ${level}\n${api ? `api: ${api}\n` : ""}---\n\n${body.trim()}\n`;
}

const highest = (levels) => levels.reduce((top, l) => (top === null || LEVELS.indexOf(l) > LEVELS.indexOf(top) ? l : top), null);

/**
 * The levels of the release: `{ level, api, reasons, apiReasons }`. The workspace takes
 * the highest level of the fragments; the extension API the highest of those that declare
 * it, a major counting as a minor while it is 0.x (cargo reads a 0.x minor as a break),
 * and a patch when none does, which every `^0.N` requirement of an extension accepts.
 * `reasons` name the fragments that decided each level.
 */
export function releaseLevels(fragments, apiVersion) {
  const level = highest(fragments.map((f) => f.level));
  const declared = highest(fragments.map((f) => f.api).filter(Boolean));
  const api = declared === null ? "patch" : declared === "major" && apiVersion.startsWith("0.") ? "minor" : declared;
  return {
    level,
    api,
    reasons: fragments.filter((f) => f.level === level).map((f) => f.name),
    apiReasons: declared === null ? [] : fragments.filter((f) => f.api === declared).map((f) => f.name),
  };
}
