import { describe, expect, it } from "vitest";
import { AGENT_MIN_ROWS, withMinRows } from "./minRows";

describe("withMinRows", () => {
  it("gives an area too short the fewest rows, its columns kept", () => {
    expect(withMinRows({ cols: 58, rows: 5 }, AGENT_MIN_ROWS)).toEqual({ cols: 58, rows: AGENT_MIN_ROWS });
  });

  it("leaves an area tall enough, or a terminal with no such floor", () => {
    expect(withMinRows({ cols: 58, rows: 17 }, AGENT_MIN_ROWS)).toEqual({ cols: 58, rows: 17 });
    expect(withMinRows({ cols: 58, rows: 5 }, 0)).toEqual({ cols: 58, rows: 5 });
  });

  it("makes no size out of an area not measured yet", () => {
    expect(withMinRows(undefined, AGENT_MIN_ROWS)).toBeUndefined();
    expect(withMinRows({ cols: 0, rows: 0 }, AGENT_MIN_ROWS)).toEqual({ cols: 0, rows: 0 });
    expect(withMinRows({ cols: NaN, rows: NaN }, AGENT_MIN_ROWS)).toEqual({ cols: NaN, rows: NaN });
  });
});
