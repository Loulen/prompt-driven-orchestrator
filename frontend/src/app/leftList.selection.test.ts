/** CORE-772: Shift+click on a range highlights no text in Runs, Triggers and Pipelines; the rename field keeps its own. */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, it } from "vitest";

const CSS = readFileSync(join(import.meta.dirname, "leftList.css"), "utf8");

/** The declarations of the rule whose selector is exactly `selector`. */
function rule(selector: string): string {
  const start = CSS.indexOf(`\n  ${selector} {`);
  expect(start, selector).toBeGreaterThan(-1);
  return CSS.slice(start, CSS.indexOf("}", start));
}

it("the rows are not selectable as text, the rename field is", () => {
  expect(rule(".lp-row")).toMatch(/user-select: none;/);
  expect(rule(".lp-rename")).toMatch(/user-select: text;/);
});
