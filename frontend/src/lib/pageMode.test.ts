import { afterEach, describe, expect, it } from "vitest";
import {
  NARROW_MAX_WIDTH,
  loadPageModePreference,
  pageModeFor,
  savePageModePreference,
} from "./pageMode";

describe("pageModeFor", () => {
  it("keeps the person's choice, whatever the width", () => {
    expect(pageModeFor("chat", 1920)).toBe("chat");
    expect(pageModeFor("canvas", 360)).toBe("canvas");
  });

  it("imposes the Chat mode on a narrow screen without a choice", () => {
    expect(pageModeFor(null, 390)).toBe("chat");
    expect(pageModeFor(null, NARROW_MAX_WIDTH)).toBe("chat");
  });

  it("keeps the Canvas mode on a wide screen without a choice", () => {
    expect(pageModeFor(null, NARROW_MAX_WIDTH + 1)).toBe("canvas");
    expect(pageModeFor(null, 1440)).toBe("canvas");
  });
});

describe("the stored preference", () => {
  afterEach(() => localStorage.clear());

  it("is none until a choice is saved", () => {
    expect(loadPageModePreference()).toBeNull();
  });

  it("is kept on the device", () => {
    savePageModePreference("chat");
    expect(loadPageModePreference()).toBe("chat");
    savePageModePreference("canvas");
    expect(loadPageModePreference()).toBe("canvas");
  });

  it("reads an unknown value as no choice", () => {
    localStorage.setItem("pdo.ui.pageMode", "sideways");
    expect(loadPageModePreference()).toBeNull();
  });
});
