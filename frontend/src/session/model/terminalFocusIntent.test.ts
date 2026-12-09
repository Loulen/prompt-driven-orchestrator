import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  FOCUS_INTENT_TTL_MS,
  armTerminalFocus,
  armTerminalFocusOnMouse,
  consumeTerminalFocus,
  resetTerminalFocusIntent,
} from "./terminalFocusIntent";

describe("terminalFocusIntent", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    resetTerminalFocusIntent();
    document.body.innerHTML = '<button id="b"></button><input id="i" />';
  });
  afterEach(() => vi.useRealTimers());

  const el = (id: string) => document.getElementById(id) as HTMLElement;

  it("is not armed by default", () => {
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("a mouse click arms it, once", () => {
    armTerminalFocusOnMouse({ detail: 1, currentTarget: el("b") });
    expect(consumeTerminalFocus()).toBe(true);
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("a keyboard activation (detail 0) does not arm it", () => {
    armTerminalFocusOnMouse({ detail: 0, currentTarget: el("b") });
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("lapses after the TTL", () => {
    armTerminalFocus(el("b"));
    vi.advanceTimersByTime(FOCUS_INTENT_TTL_MS + 1);
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("holds when the focus is still on the trigger", () => {
    el("b").focus();
    armTerminalFocus(el("b"));
    expect(consumeTerminalFocus()).toBe(true);
  });

  it("does not steal the focus from a field the user went to", () => {
    armTerminalFocus(el("b"));
    el("i").focus();
    expect(consumeTerminalFocus()).toBe(false);
  });
});
