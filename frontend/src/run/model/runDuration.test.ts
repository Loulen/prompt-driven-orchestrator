import { renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { runStart, useRunDuration } from "./runDuration";

const created = "2026-12-04T10:00:00Z";

describe("a Run its Runner prepares (CORE-442)", () => {
  it("was created and has not started: no start, no duration", () => {
    expect(runStart({ status: "preparing", started_at: created })).toEqual({
      label: "Created",
      at: created,
      ranFrom: null,
      waitedMs: null,
    });
    const { result } = renderHook(() => useRunDuration(created, null, "preparing"));
    expect(result.current).toBeNull();
  });

  it("started from its creation once its first node runs", () => {
    expect(runStart({ status: "running", started_at: created }).label).toBe("Started");
    const { result } = renderHook(() => useRunDuration(created, "2026-12-04T10:01:00Z", "completed"));
    expect(result.current).toBe(60_000);
  });
});
