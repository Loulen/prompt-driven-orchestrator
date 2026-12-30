import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(join(import.meta.dirname, "launch.css"), "utf8");

/** The declarations of the rule written with exactly this selector. */
function rule(selector: string): string {
  const at = css.indexOf(`\n  ${selector} {`);
  return at < 0 ? "" : css.slice(css.indexOf("{", at) + 1, css.indexOf("}", at));
}

describe("the Trigger detail (launch.css)", () => {
  it("gives its tabs the height of a bar: the kit's 100% would leave none to the body", () => {
    expect(rule(".tg-detail > .tg-detail__tabs")).toMatch(/height:\s*var\(--h-bar\)/);
  });

  it("writes the code of a locked guard's line at the size of its text, with no chip", () => {
    const code = rule(".tg-locked__why .d-code");
    expect(code).toMatch(/font-size:\s*inherit/);
    expect(code).toMatch(/background:\s*none/);
    expect(code).toMatch(/padding:\s*0/);
  });
});
