import { describe, expect, it } from "vitest";
import { runLabel, sessionChipLabel, sessionCopyNotice, terminalTitle } from "./terminalIdentity";

describe("terminalTitle", () => {
  it("names the Run first, then the subject", () => {
    expect(terminalTitle("US 5", "design")).toBe("US 5 › design");
  });

  it("falls back to the subject when the Run has no name", () => {
    expect(terminalTitle(null, "Shell")).toBe("Shell");
    expect(terminalTitle(undefined, "Shell")).toBe("Shell");
    expect(terminalTitle("  ", "Shell")).toBe("Shell");
  });
});

describe("runLabel", () => {
  it("is null when the name is blank or is the run id", () => {
    expect(runLabel("r-1", "r-1")).toBeNull();
    expect(runLabel("", "r-1")).toBeNull();
    expect(runLabel(null, "r-1")).toBeNull();
  });

  it("trims a real name", () => {
    expect(runLabel(" US 5 ", "r-1")).toBe("US 5");
  });
});

describe("sessionChipLabel", () => {
  const session = "pdo-20261102-163157-15c4172-grill-iter-1";

  it("gives the full tmux session name", () => {
    expect(sessionChipLabel(session, null)).toContain(session);
  });

  it("says when the name was copied, and keeps it readable when copy failed", () => {
    expect(sessionChipLabel(session, "copied")).toBe("Session name copied");
    expect(sessionChipLabel(session, "failed")).toContain(session);
  });
});

describe("sessionCopyNotice", () => {
  it("says what the copy did, in the bar, and nothing before", () => {
    expect(sessionCopyNotice(null)).toBeNull();
    expect(sessionCopyNotice("copied")).toBe("Session name copied");
    expect(sessionCopyNotice("failed")).toBe("Copy failed");
  });
});
