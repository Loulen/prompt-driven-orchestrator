/** The Garde de fermeture of a page (ADR-0081, amendment IIP-11). */
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  hasCloseGuard,
  isLeaving,
  releaseCloseGuard,
  requestLeave,
  resetCloseGuards,
  setCloseGuard,
} from "./closeGuard";

afterEach(() => {
  resetCloseGuards();
  vi.restoreAllMocks();
});

/** A guard whose answer the test gives later. */
function deferred() {
  let answer!: (value: boolean) => void;
  let fail!: (error: unknown) => void;
  const promise = new Promise<boolean>((resolve, reject) => {
    answer = resolve;
    fail = reject;
  });
  return { guard: () => promise, answer, fail };
}

describe("requestLeave", () => {
  it("leaves at once without a guard", () => {
    const leave = vi.fn();
    requestLeave("topbar", leave);
    expect(leave).toHaveBeenCalledTimes(1);
  });

  it("leaves at once when the guard answers true, and stays on false", () => {
    const owner = {};
    const leave = vi.fn();
    const kept = vi.fn();
    setCloseGuard("topbar", owner, () => false);
    requestLeave("topbar", leave, kept);
    expect(leave).not.toHaveBeenCalled();
    expect(kept).toHaveBeenCalledTimes(1);
    setCloseGuard("topbar", owner, () => true);
    requestLeave("topbar", leave, kept);
    expect(leave).toHaveBeenCalledTimes(1);
  });

  it("waits for an asynchronous guard, then goes on with the gesture", async () => {
    const { guard, answer } = deferred();
    const leave = vi.fn();
    setCloseGuard("topbar", {}, guard);
    requestLeave("topbar", leave);
    expect(leave).not.toHaveBeenCalled();
    answer(true);
    await vi.waitFor(() => expect(leave).toHaveBeenCalledTimes(1));
  });

  it("ignores a gesture made while the guard waits", async () => {
    const { guard, answer } = deferred();
    const first = vi.fn();
    const second = vi.fn();
    setCloseGuard("topbar", {}, guard);
    requestLeave("topbar", first);
    requestLeave("topbar", second);
    answer(true);
    await vi.waitFor(() => expect(first).toHaveBeenCalledTimes(1));
    expect(second).not.toHaveBeenCalled();
  });

  it("asks the guard again once it answered false", async () => {
    const { guard, answer } = deferred();
    const kept = vi.fn();
    const guardSpy = vi.fn(guard);
    setCloseGuard("topbar", {}, guardSpy);
    requestLeave("topbar", () => {}, kept);
    answer(false);
    await vi.waitFor(() => expect(kept).toHaveBeenCalledTimes(1));
    requestLeave("topbar", () => {});
    expect(guardSpy).toHaveBeenCalledTimes(2);
  });

  it("lets the page close when the guard throws or rejects, its error in the console", async () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    const leave = vi.fn();
    setCloseGuard("topbar", {}, () => {
      throw new Error("boom");
    });
    requestLeave("topbar", leave);
    expect(leave).toHaveBeenCalledTimes(1);
    const { guard, fail } = deferred();
    setCloseGuard("topbar", {}, guard);
    requestLeave("topbar", leave);
    fail(new Error("rejected"));
    await vi.waitFor(() => expect(leave).toHaveBeenCalledTimes(2));
    expect(error).toHaveBeenCalledTimes(2);
  });

  it("keeps one guard per place: the Settings' does not hold the top bar's", () => {
    setCloseGuard("settings", {}, () => false);
    const leave = vi.fn();
    requestLeave("topbar", leave);
    expect(leave).toHaveBeenCalledTimes(1);
  });
});

describe("releaseCloseGuard", () => {
  it("drops the gesture waiting for an unmounted page: the next one goes, the late answer counts for nothing", async () => {
    const { guard, answer } = deferred();
    const owner = {};
    const late = vi.fn();
    setCloseGuard("topbar", owner, guard);
    requestLeave("topbar", late);
    expect(isLeaving("topbar")).toBe(true);
    // The browser's Back unmounted the page while its confirmation was open.
    releaseCloseGuard("topbar", owner);
    expect(isLeaving("topbar")).toBe(false);
    const next = vi.fn();
    requestLeave("topbar", next);
    expect(next).toHaveBeenCalledTimes(1);
    answer(true);
    await Promise.resolve();
    await Promise.resolve();
    expect(late).not.toHaveBeenCalled();
  });

  it("keeps the answer owed when the page only removes its guard", async () => {
    const { guard, answer } = deferred();
    const owner = {};
    const leave = vi.fn();
    setCloseGuard("topbar", owner, guard);
    requestLeave("topbar", leave);
    setCloseGuard("topbar", owner, null);
    answer(true);
    await vi.waitFor(() => expect(leave).toHaveBeenCalledTimes(1));
  });
});

describe("setCloseGuard", () => {
  it("removes the guard with null, only for its owner", () => {
    const first = {};
    const second = {};
    setCloseGuard("topbar", first, () => false);
    setCloseGuard("topbar", second, () => false);
    // The page that unmounts after the next one posed its guard leaves it in place.
    setCloseGuard("topbar", first, null);
    expect(hasCloseGuard("topbar")).toBe(true);
    setCloseGuard("topbar", second, null);
    expect(hasCloseGuard("topbar")).toBe(false);
  });
});
