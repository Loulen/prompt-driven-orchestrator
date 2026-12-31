/**
 * The error of a repository that cannot be added reads whole in Settings ›
 * Projects (CORE-729): the remedy comes last in the sentence, so a rule that
 * keeps the message on one line cuts it first. The message wraps instead, and
 * breaks inside a path or a URL, which has no space to break on.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const SRC = join(import.meta.dirname, "../../..");
const LAUNCH = readFileSync(join(SRC, "run/components/newRun/launch.css"), "utf8");
const SETTINGS = readFileSync(join(SRC, "settings/settings.css"), "utf8");

/** The declarations of the rule of `css` whose selector list is exactly `selector`. */
function rule(css: string, selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = css.match(new RegExp(`(?:^|\\n|\\})\\s*${escaped}\\s*\\{([^}]*)\\}`));
  if (!match) throw new Error(`no rule ${selector}`);
  return match[1];
}

describe("the error of a repository that cannot be added", () => {
  it.each([
    ["a clone", LAUNCH, ".ln-cform__err"],
    ["a new empty repository", SETTINGS, ".set-cform__err"],
    ["a local folder", SETTINGS, ".set-wrap"],
  ])("is never cut to one line: %s", (_way, css, selector) => {
    const error = rule(css, selector);
    expect(error).not.toMatch(/nowrap/);
    expect(error).not.toMatch(/ellipsis/);
    expect(error).not.toMatch(/overflow:\s*hidden/);
  });

  it.each([
    // The clone's error is an `.ln-err` too, which carries the break.
    ["a clone", LAUNCH, ".ln-err"],
    ["a new empty repository", SETTINGS, ".set-cform__err"],
    ["a local folder", SETTINGS, ".set-wrap"],
  ])("breaks inside a long path: %s", (_way, css, selector) => {
    expect(rule(css, selector)).toMatch(/overflow-wrap:\s*anywhere/);
  });
});
