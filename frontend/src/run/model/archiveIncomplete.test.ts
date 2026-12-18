import { describe, expect, it } from "vitest";
import type { ArchiveIncomplete } from "../../shared/generated/ArchiveIncomplete";
import {
  incompleteCountLabel,
  incompleteDetail,
  incompleteRowLine,
  reclaimedToast,
  whatIsLeft,
} from "./archiveIncomplete";

const GB = 1024 ** 3;
const incomplete: ArchiveIncomplete = {
  cause: "Removing the run folder failed: Permission denied (os error 13) on /r/.pdo/runs/r1/worktree/target",
  left_on_disk: ["/r/.pdo/runs/r1"],
  bytes_left: 1.4 * GB,
  at: "2026-12-17T09:42:00Z",
};

describe("archive incomplete words", () => {
  it("says the size left on the row", () => {
    expect(incompleteRowLine(incomplete)).toEqual({ label: "Archive incomplete · ", left: "1.4 GB left on disk" });
    expect(incompleteRowLine({ ...incomplete, bytes_left: undefined }).left).toBe("folders left on disk");
  });

  it("says what is left, the run folder first", () => {
    expect(whatIsLeft(incomplete)).toBe("1.4 GB left on disk · Run folder /r/.pdo/runs/r1");
    expect(whatIsLeft({ ...incomplete, left_on_disk: ["/r/a", "/m/b"] })).toBe(
      "1.4 GB left on disk · Run folder /r/a, /m/b",
    );
  });

  it("says the cause and the last attempt", () => {
    const now = Date.parse("2026-12-17T10:23:00Z");
    expect(incompleteDetail(incomplete, now)).toBe(`${incomplete.cause} · last attempt 41 min ago`);
  });

  it("counts and toasts", () => {
    expect(incompleteCountLabel(2)).toBe("2 archive incomplete: disk not reclaimed");
    expect(reclaimedToast(1.4 * GB)).toBe("Archive completed · 1.4 GB reclaimed");
    expect(reclaimedToast(undefined)).toBe("Archive completed");
  });
});
