/**
 * The date an output was written gives way before the row's tools (CORE-282):
 * on an image list row (name, type chip, « 2 files », size, « written 1 min
 * ago »), a date that cannot shrink pushed « Open » out of the card. The tools
 * never shrink; the date does. Its « written » prefix goes first and whole: it
 * wraps onto a second line the date's box hides, so the date is never cut
 * while the prefix still shows a stub. The exact instant stays in its tooltip.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const CSS = readFileSync(join(import.meta.dirname, "inspector.css"), "utf8");

/** The declarations of the rule whose selector list is exactly `selector`. */
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = CSS.match(new RegExp(`(?:^|\\n|\\})\\s*${escaped}\\s*\\{([^}]*)\\}`));
  if (!match) throw new Error(`no rule ${selector}`);
  return match[1];
}

describe("an output row's written date", () => {
  it("shrinks down to nothing, the tools staying in the card", () => {
    const date = rule(".ri-port__date");
    expect(date).toMatch(/flex:\s*0 1 auto/);
    expect(date).toMatch(/min-width:\s*0/);
    expect(date).toMatch(/overflow:\s*hidden/);
    expect(rule(".ri-port__tools")).toMatch(/flex:\s*none/);
  });

  it("drops its « written » prefix whole before cutting the date", () => {
    const date = rule(".ri-port__date");
    // One line high, wrapping: what does not fit goes to the hidden line.
    expect(date).toMatch(/flex-flow:\s*row-reverse wrap/);
    expect(date).toMatch(/height:\s*1lh/);
    // The date fills the line first (order 0), the prefix after it (order 1),
    // shown before it by the reversed row.
    const prefix = rule(".ri-port__date-k");
    const when = rule(".ri-port__date .d-reldate");
    expect(prefix).toMatch(/order:\s*1/);
    expect(prefix).toMatch(/flex:\s*none/);
    expect(when).toMatch(/order:\s*0/);
    expect(when).toMatch(/min-width:\s*0/);
    expect(when).toMatch(/text-overflow:\s*ellipsis/);
  });

  it("is kept before its row's path", () => {
    expect(rule(".ri-port__where--yield")).toMatch(/min-width:\s*0/);
  });
});
