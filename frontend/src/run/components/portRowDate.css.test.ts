/**
 * The date an output was written gives way before the row's tools (CORE-282):
 * on an image list row (name, type chip, « 2 files », size, « written 1 min
 * ago »), a date that cannot shrink pushed « Open » out of the card. The tools
 * never shrink; the date does: its « written » prefix first, then the date
 * itself, each with an ellipsis. The exact instant stays in its tooltip.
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

  it("drops its « written » prefix before the date", () => {
    const prefix = rule(".ri-port__date-k");
    const when = rule(".ri-port__date .d-reldate");
    const shrink = (decl: string) => Number(decl.match(/flex:\s*\S+\s+(\d+)/)?.[1]);
    expect(shrink(prefix)).toBeGreaterThan(shrink(when));
    for (const decl of [prefix, when]) {
      expect(decl).toMatch(/min-width:\s*0/);
      expect(decl).toMatch(/text-overflow:\s*ellipsis/);
    }
  });
});
