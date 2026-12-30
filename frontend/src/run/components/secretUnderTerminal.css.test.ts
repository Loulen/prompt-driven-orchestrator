/**
 * The card of a requested secret, under the Terminal, leaves the terminal its
 * place (CORE-701): in a short window the card kept its whole height, and the
 * terminal, the only one to shrink, was left with nothing. The terminal has a
 * floor, the card is laid out low, and what does not fit of it scrolls.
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

describe("the secret's card under the terminal", () => {
  it("shrinks and scrolls, the terminal keeping a floor", () => {
    const under = rule(".ri-session__under");
    expect(under).toMatch(/flex:\s*0 1 auto/);
    expect(under).toMatch(/min-height:\s*0/);
    expect(under).toMatch(/overflow-y:\s*auto/);
    // Half at most: in a panel dragged very low, the card keeps some place too.
    expect(rule(".ri-session__body:has(+ .ri-session__under)")).toMatch(/min-height:\s*min\(\d+px, 50%\)/);
  });

  it("sets the field and its buttons on one line, what explains them last", () => {
    expect(rule(".ri-session__under .ri-qc")).toMatch(/grid-template-columns:\s*auto 1fr auto/);
    expect(rule(".ri-session__under .ri-qc > .ri-secret__field")).toMatch(/grid-column:\s*1 \/ 3/);
    expect(rule(".ri-session__under .ri-qc > .ri-qc__foot")).toMatch(/grid-column:\s*3/);
    // The scroll cuts the explanation first, never the field, nor what tells
    // someone who cannot answer why they have none.
    expect(rule(".ri-session__under .ri-qc > .ri-qc__hint:not(.ri-secret__reader)")).toMatch(/order:\s*1/);
  });
});
