// The CHANGELOG at release time: the fragments' entries become the version's
// entry, on top (ADR-0095). And the switch from the former model, where the
// tickets wrote under `## Unreleased`: that entry becomes a fragment.

const HEADING = /^## (.*)$/;
const UNRELEASED = /^Unreleased( · .*)?$/;

const headingsOf = (lines) => lines.flatMap((line, i) => (HEADING.test(line) ? [i] : []));
const unreleasedAt = (lines) => headingsOf(lines).find((i) => UNRELEASED.test(HEADING.exec(lines[i])[1]));

/**
 * `text` with the entry `## <version>` above the first one, made of the bodies of
 * `fragments` in their order. Refused while the CHANGELOG still has a `## Unreleased`
 * entry: its text has no level, it goes to a fragment first.
 */
export function assembleChangelog(text, version, fragments) {
  if (fragments.length === 0) throw new Error("no fragment: nothing to release");
  const lines = text.split("\n");
  if (unreleasedAt(lines) !== undefined) {
    throw new Error(
      "the CHANGELOG still has a `## Unreleased` entry: move it to a fragment first " +
        "(make unreleased-to-fragment NAME=<ticket>-<slug> LEVEL=patch|minor|major)",
    );
  }
  const at = headingsOf(lines)[0] ?? lines.length;
  const entry = [`## ${version}`, "", ...fragments.map((f) => f.body.trim()).join("\n").split("\n"), ""];
  if (at === lines.length && lines.at(-1) !== "") entry.unshift("");
  lines.splice(at, 0, ...entry);
  return lines.join("\n");
}

/**
 * The switch: `{ changelog, body }`, the CHANGELOG without its `## Unreleased` entry and
 * that entry's text, for a fragment. Refused when there is none, or it says nothing.
 */
export function unreleasedToFragment(text) {
  const lines = text.split("\n");
  const at = unreleasedAt(lines);
  if (at === undefined) throw new Error("the CHANGELOG has no `## Unreleased` entry");
  const end = headingsOf(lines).find((i) => i > at) ?? lines.length;
  const body = lines.slice(at + 1, end).join("\n").trim();
  if (!body) throw new Error("Unreleased is empty: nothing to move");
  lines.splice(at, end - at);
  return { changelog: lines.join("\n"), body };
}
