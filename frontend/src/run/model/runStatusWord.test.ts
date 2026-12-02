import { describe, expect, it } from "vitest";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { rowStatus } from "./runStatusWord";

const run = (over: Partial<RunListEntry>) => ({ status: "completed", stalled: false, ...over }) as RunListEntry;

describe("the status a Run's row draws", () => {
  it("is its status, in words", () => {
    expect(rowStatus(run({ status: "failed" }))).toEqual({
      status: "failed",
      word: "Failed",
    });
  });

  it("is « stalled » over a stalled Run's status", () => {
    expect(rowStatus(run({ status: "running", stalled: true }))).toEqual({
      status: "stalled",
      word: "Stalled",
    });
  });

  it("reads a status this front does not know yet as running", () => {
    expect(rowStatus(run({ status: "brand_new" as RunListEntry["status"] }))).toEqual({
      status: "running",
      word: "Running",
    });
  });

  it("is, for an archived Run, the status it ended on, said archived (CORE-377)", () => {
    expect(rowStatus(run({ status: "archived", archived_from: "completed" }))).toEqual({
      status: "completed",
      word: "Completed, archived",
    });
    expect(rowStatus(run({ status: "archived", archived_from: "failed" }))).toEqual({
      status: "failed",
      word: "Failed, archived",
    });
  });

  it("is « archived » for a Run archived while it was live", () => {
    expect(rowStatus(run({ status: "archived" }))).toEqual({
      status: "archived",
      word: "Archived",
    });
  });
});
