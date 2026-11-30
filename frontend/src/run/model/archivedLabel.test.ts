import { describe, expect, it } from "vitest";
import { archivedLabel } from "./archivedLabel";

describe("archivedLabel — when a Run was archived, short (CORE-377)", () => {
  const now = new Date(2026, 10, 30, 15, 0);
  const at = (d: Date) => d.toISOString();

  it("goes from now to the day", () => {
    expect(archivedLabel(at(new Date(2026, 10, 30, 14, 59, 40)), now)).toBe("now");
    expect(archivedLabel(at(new Date(2026, 10, 30, 14, 48)), now)).toBe("12m");
    expect(archivedLabel(at(new Date(2026, 10, 30, 12, 0)), now)).toBe("3h");
    expect(archivedLabel(at(new Date(2026, 10, 29, 9, 0)), now)).toBe("yesterday");
    expect(archivedLabel(at(new Date(2026, 10, 27, 9, 0)), now)).toBe("Fri");
    expect(archivedLabel(at(new Date(2026, 10, 2, 9, 0)), now)).toBe("2 Nov");
    expect(archivedLabel(at(new Date(2025, 10, 2, 9, 0)), now)).toBe("2 Nov 2025");
  });

  it("says nothing of a date that does not read", () => {
    expect(archivedLabel(undefined, now)).toBeNull();
    expect(archivedLabel("not a date", now)).toBeNull();
  });
});
