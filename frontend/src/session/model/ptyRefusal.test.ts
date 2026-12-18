import { describe, expect, it } from "vitest";
import { ApiError } from "../../shared/http/client";
import { refusalOfAccess, TERMINAL_UNAVAILABLE } from "./ptyRefusal";

describe("refusalOfAccess", () => {
  it("reads the Phrase de refus of a refused access", () => {
    const error = new ApiError("x", {
      status: 403,
      body: { error: "operation_refused", reason: "pilot", sentence: "You can't pilot this here." },
    });
    expect(refusalOfAccess(error)).toBe("You can't pilot this here.");
  });

  it("says a concealed terminal is not available, without naming why", () => {
    expect(refusalOfAccess(new ApiError("not found", { status: 404 }))).toBe(TERMINAL_UNAVAILABLE);
  });

  it("refuses nothing when the daemon could not be asked or broke down", () => {
    expect(refusalOfAccess(new TypeError("Failed to fetch"))).toBeNull();
    expect(refusalOfAccess(new ApiError("boom", { status: 500 }))).toBeNull();
  });
});
