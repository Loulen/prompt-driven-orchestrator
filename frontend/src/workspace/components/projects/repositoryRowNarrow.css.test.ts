/**
 * A repository of a Projet stays readable in a narrow panel (CORE-729): the
 * Role and Source branch columns have a fixed width, so in a small window they
 * left the path no room at all and pushed the row's actions out of the window.
 * Below that width they go to a second line, under the path.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const CSS = readFileSync(join(import.meta.dirname, "../../../settings/settings.css"), "utf8");

/** The rules inside `@container set-repos (max-width: 560px)`. */
const NARROW = CSS.match(/@container set-repos \(max-width: 560px\) \{([\s\S]*?)\n {2}\}/)?.[1] ?? "";

/** The declarations of the narrow rule whose selector list is exactly `selector`. */
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = NARROW.match(new RegExp(`(?:^|\\n|\\})\\s*${escaped}\\s*\\{([^}]*)\\}`));
  if (!match) throw new Error(`no narrow rule ${selector}`);
  return match[1];
}

describe("a repository's row in a narrow panel", () => {
  it("takes two lines: the path and the actions, then the role and the branch", () => {
    const row = rule(".set-pdet__repos .set-rrow");
    expect(row).toMatch(/display:\s*grid/);
    expect(row).toMatch(/height:\s*auto/);
    expect(row).toMatch(/"icon path path also act"/);
    expect(row).toMatch(/"\. role branch branch branch"/);
  });

  it("holds the height of the actions while they hide, so a hover never moves the rows", () => {
    expect(rule(".set-pdet__repos .set-rrow")).toMatch(
      /"icon path path also act" minmax\(var\(--h-control-sm\), auto\)/,
    );
  });

  it("lets the role and the branch shrink with the panel", () => {
    expect(rule(".set-pdet__repos .set-rrow")).toMatch(/minmax\(0, 1fr\) minmax\(0, 1fr\)/);
    for (const column of [".set-pdet__repos .set-rrow__role", ".set-pdet__repos .set-rrow__branch"])
      expect(rule(column)).toMatch(/width:\s*auto/);
  });
});
