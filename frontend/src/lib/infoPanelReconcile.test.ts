import { describe, it, expect } from "vitest";
import {
  resolveInfoTab,
  shouldCloseInfoOnTabChange,
  toggleInfoTab,
} from "./infoPanelReconcile";
import type { InfoPanelReconcileInputs } from "./infoPanelReconcile";

describe("shouldCloseInfoOnTabChange (#385)", () => {
  it("closes when the tab changed and the overlay is open", () => {
    expect(shouldCloseInfoOnTabChange({ prevTabId: "a", nextTabId: "b", infoOpen: true })).toBe(true);
  });

  it("stays open between a pipeline and a version of it shown read only (ADR-0088)", () => {
    expect(shouldCloseInfoOnTabChange({ prevTabId: "flow", nextTabId: "__version__flow@2", infoOpen: true })).toBe(false);
    expect(shouldCloseInfoOnTabChange({ prevTabId: "__version__flow@2", nextTabId: "__version__flow@1", infoOpen: true })).toBe(false);
    expect(shouldCloseInfoOnTabChange({ prevTabId: "__version__flow@2", nextTabId: "other", infoOpen: true })).toBe(true);
  });

  it("stays open when the tab did not change (reselect same run/tab)", () => {
    expect(shouldCloseInfoOnTabChange({ prevTabId: "a", nextTabId: "a", infoOpen: true })).toBe(false);
  });

  it("no-op when the overlay is already closed", () => {
    expect(shouldCloseInfoOnTabChange({ prevTabId: "a", nextTabId: "b", infoOpen: false })).toBe(false);
  });

  // Two runs of the SAME pipeline still differ — run tabs are keyed
  // `__run__<runId>`. This is the make-or-break edge case for #385.
  it("closes when switching between two runs of the same pipeline", () => {
    expect(
      shouldCloseInfoOnTabChange({ prevTabId: "__run__A", nextTabId: "__run__B", infoOpen: true }),
    ).toBe(true);
  });

  // #948: a Save that renames the pipeline rekeys the SAME tab (#774) — the
  // overlay still describes the tab in focus, so it stays open.
  it("stays open when the tab id change is the store's rekey of the same tab", () => {
    const rekey = { from: "demo", to: "renamed" };
    expect(shouldCloseInfoOnTabChange({ prevTabId: "demo", nextTabId: "renamed", infoOpen: true, rekey })).toBe(false);
  });

  it("still closes on a real tab switch after an earlier rekey", () => {
    const rekey = { from: "demo", to: "renamed" };
    expect(shouldCloseInfoOnTabChange({ prevTabId: "renamed", nextTabId: "other", infoOpen: true, rekey })).toBe(true);
  });

  // Full truth table — enumerate every combination (test-everything rule).
  it("matches the full truth table", () => {
    const cases: Array<[InfoPanelReconcileInputs, boolean]> = [
      [{ prevTabId: "a", nextTabId: "a", infoOpen: false }, false],
      [{ prevTabId: "a", nextTabId: "a", infoOpen: true }, false],
      [{ prevTabId: "a", nextTabId: "b", infoOpen: false }, false],
      [{ prevTabId: "a", nextTabId: "b", infoOpen: true }, true],
      [{ prevTabId: null, nextTabId: "__run__b", infoOpen: true }, true],
      [{ prevTabId: "a", nextTabId: null, infoOpen: true }, true],
      [{ prevTabId: null, nextTabId: null, infoOpen: true }, false],
      [{ prevTabId: null, nextTabId: null, infoOpen: false }, false],
    ];
    for (const [input, want] of cases) expect(shouldCloseInfoOnTabChange(input)).toBe(want);
  });
});

describe("the panel's tabs and its (i) toggle", () => {
  const template = { hasRun: false };
  const run = { hasRun: true };

  it("resolves a tab the context lacks to Info", () => {
    expect(resolveInfoTab("manager", template)).toBe("info");
    expect(resolveInfoTab("diff", template)).toBe("info");
    expect(resolveInfoTab("repositories", template)).toBe("info");
    expect(resolveInfoTab("versions", template)).toBe("info");
    expect(resolveInfoTab("versions", { hasRun: false, hasVersions: true })).toBe("versions");
    expect(resolveInfoTab("yaml", template)).toBe("yaml");
    expect(resolveInfoTab("manager", run)).toBe("manager");
  });

  it("opens on Info when closed, closes when open", () => {
    expect(toggleInfoTab({ open: false, tab: "yaml" })).toEqual({ open: true, tab: "info" });
    expect(toggleInfoTab({ open: true, tab: "manager" })).toEqual({ open: false, tab: "manager" });
  });
});

describe("resolveInfoTab on a Run without repository (CORE-383)", () => {
  it("falls back to Info for Diff, keeps the other Run tabs", () => {
    const ctx = { hasRun: true, noDiff: true };
    expect(resolveInfoTab("diff", ctx)).toBe("info");
    expect(resolveInfoTab("repositories", ctx)).toBe("repositories");
    expect(resolveInfoTab("manager", ctx)).toBe("manager");
    expect(resolveInfoTab("diff", { hasRun: true })).toBe("diff");
  });
});
