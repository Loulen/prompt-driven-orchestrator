import { describe, it, expect } from "vitest";
import { newestWritten } from "./nodeDetailFormat";

describe("newestWritten", () => {
  it("is the newest date of the existing files", () => {
    expect(
      newestWritten([
        { exists: true, modified_at: "2026-12-17T10:00:00.000Z" },
        { exists: true, modified_at: "2026-12-17T12:00:00.000Z" },
        { exists: true, modified_at: "2026-12-17T11:00:00.000Z" },
      ]),
    ).toBe("2026-12-17T12:00:00.000Z");
  });

  it("skips missing files, files without a date and unreadable dates", () => {
    expect(
      newestWritten([
        { exists: false, modified_at: "2026-12-18T00:00:00.000Z" },
        { exists: true },
        { exists: true, modified_at: "nope" },
        { exists: true, modified_at: "2026-12-17T10:00:00.000Z" },
      ]),
    ).toBe("2026-12-17T10:00:00.000Z");
  });

  it("is undefined when no file carries a date", () => {
    expect(newestWritten([])).toBeUndefined();
    expect(newestWritten([{ exists: true }, { exists: false, modified_at: "2026-12-17T10:00:00.000Z" }])).toBeUndefined();
  });
});
