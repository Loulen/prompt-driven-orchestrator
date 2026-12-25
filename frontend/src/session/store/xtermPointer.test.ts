import { afterEach, beforeEach, describe, it, expect, vi } from "vitest";
import type { Terminal } from "@xterm/xterm";
import { wirePointerAndKeys } from "./xtermPointer";

/** A Terminal double holding the custom key handler that wirePointerAndKeys attaches. */
function fakeTerminal() {
  let handler: ((ev: KeyboardEvent) => boolean) | undefined;
  const term = {
    modes: { mouseTrackingMode: "none" },
    hasSelection: vi.fn(() => false),
    getSelection: vi.fn(() => ""),
    getSelectionPosition: vi.fn((): unknown => undefined),
    clearSelection: vi.fn(),
    input: vi.fn(),
    attachCustomKeyEventHandler: (h: (ev: KeyboardEvent) => boolean) => {
      handler = h;
    },
  };
  const container = document.createElement("div");
  const cleanup = wirePointerAndKeys(term as unknown as Terminal, container);
  return { term, container, cleanup, press: (ev: KeyboardEvent) => handler!(ev) };
}

const enter = (type: string, init: KeyboardEventInit = {}) =>
  new KeyboardEvent(type, { key: "Enter", cancelable: true, ...init });

describe("wirePointerAndKeys key handler (CORE-284)", () => {
  it("sends ESC CR once for Shift+Enter and keeps xterm from sending \\r", () => {
    const { term, press } = fakeTerminal();
    const down = enter("keydown", { shiftKey: true });
    expect(press(down)).toBe(false);
    expect(down.defaultPrevented).toBe(true);
    expect(press(enter("keypress", { shiftKey: true }))).toBe(false);
    expect(press(enter("keyup", { shiftKey: true }))).toBe(false);
    expect(term.input).toHaveBeenCalledTimes(1);
    expect(term.input).toHaveBeenCalledWith("\x1b\r");
  });

  it("leaves plain Enter and Alt+Enter to xterm", () => {
    const { term, press } = fakeTerminal();
    expect(press(enter("keydown"))).toBe(true);
    expect(press(enter("keydown", { altKey: true }))).toBe(true);
    expect(term.input).not.toHaveBeenCalled();
  });
});

/** A native `copy` event whose clipboardData records what was set. */
function copyEvent() {
  const setData = vi.fn();
  const ev = new Event("copy", { bubbles: true, cancelable: true }) as ClipboardEvent;
  Object.defineProperty(ev, "clipboardData", { value: { setData } });
  return { ev, setData };
}

const answer = "● Voici la commande :\n  sudo systemctl restart docker\n    --now   ";
const cleaned = "Voici la commande :\nsudo systemctl restart docker\n  --now";

describe("wirePointerAndKeys copy (#1046)", () => {
  let writeText: ReturnType<typeof vi.fn>;
  beforeEach(() => {
    Object.defineProperty(navigator, "platform", { value: "Linux x86_64", configurable: true });
    writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  });
  afterEach(() => {
    Object.defineProperty(navigator, "clipboard", { value: undefined, configurable: true });
    // `platform` lives on Navigator.prototype: drop the own override.
    delete (navigator as { platform?: string }).platform;
    vi.useRealTimers();
  });

  const select = (term: ReturnType<typeof fakeTerminal>["term"], text = answer) => {
    term.hasSelection.mockReturnValue(true);
    term.getSelection.mockReturnValue(text);
  };

  it.each([
    ["Linux x86_64", { ctrlKey: true }],
    ["MacIntel", { metaKey: true }],
  ])("on %s the shortcut writes the cleaned selection itself and consumes the key", (platform, mod) => {
    Object.defineProperty(navigator, "platform", { value: platform, configurable: true });
    const { term, press } = fakeTerminal();
    select(term);
    const ev = new KeyboardEvent("keydown", { key: "c", cancelable: true, ...mod });
    expect(press(ev)).toBe(false);
    expect(ev.defaultPrevented).toBe(true);
    expect(writeText).toHaveBeenCalledWith(cleaned);
    expect(term.clearSelection).toHaveBeenCalled();
  });

  it("Ctrl+C without a selection stays SIGINT and writes nothing", () => {
    const { press } = fakeTerminal();
    expect(press(new KeyboardEvent("keydown", { key: "c", ctrlKey: true }))).toBe(true);
    expect(writeText).not.toHaveBeenCalled();
  });

  it("Ctrl+V is still handed to the browser's paste", () => {
    const { press } = fakeTerminal();
    expect(press(new KeyboardEvent("keydown", { key: "v", ctrlKey: true }))).toBe(false);
  });

  it("a native copy event carries the cleaned selection, ahead of xterm", () => {
    const { term, container } = fakeTerminal();
    select(term);
    const { ev, setData } = copyEvent();
    container.dispatchEvent(ev);
    expect(setData).toHaveBeenCalledWith("text/plain", cleaned);
    expect(ev.defaultPrevented).toBe(true);
  });

  it("a late native copy after the shortcut keeps the copied text, never an empty string", () => {
    vi.useFakeTimers();
    const { term, container, press } = fakeTerminal();
    select(term);
    press(new KeyboardEvent("keydown", { key: "c", ctrlKey: true, cancelable: true }));
    term.hasSelection.mockReturnValue(false);
    term.getSelection.mockReturnValue("");
    vi.advanceTimersByTime(50);
    const { ev, setData } = copyEvent();
    container.dispatchEvent(ev);
    expect(setData).toHaveBeenCalledWith("text/plain", cleaned);
    expect(ev.defaultPrevented).toBe(true);
  });

  it("a native copy without a selection, long after any shortcut, is left alone", () => {
    vi.useFakeTimers();
    const { term, container, press } = fakeTerminal();
    select(term);
    press(new KeyboardEvent("keydown", { key: "c", ctrlKey: true, cancelable: true }));
    term.hasSelection.mockReturnValue(false);
    vi.advanceTimersByTime(5000);
    const { ev, setData } = copyEvent();
    container.dispatchEvent(ev);
    expect(setData).not.toHaveBeenCalled();
    expect(ev.defaultPrevented).toBe(false);
  });

  it("the cleanup removes the copy listener", () => {
    const { term, container, cleanup } = fakeTerminal();
    select(term);
    cleanup();
    const { ev, setData } = copyEvent();
    container.dispatchEvent(ev);
    expect(setData).not.toHaveBeenCalled();
  });
});

describe("wirePointerAndKeys wheel on a grid taller than its area", () => {
  function area(scrollTop: number, overflowY = "auto") {
    const { term, container } = fakeTerminal();
    term.modes.mouseTrackingMode = "any";
    container.style.overflowY = overflowY;
    Object.defineProperties(container, { scrollHeight: { value: 200 }, clientHeight: { value: 80 } });
    container.scrollTop = scrollTop;
    const screen = container.appendChild(document.createElement("div"));
    const reached = vi.fn();
    screen.addEventListener("wheel", reached);
    const wheel = (deltaY: number) => {
      reached.mockClear();
      const e = new WheelEvent("wheel", { deltaY, bubbles: true, cancelable: true });
      screen.dispatchEvent(e);
      return { reachedPane: reached.mock.calls.length > 0, prevented: e.defaultPrevented };
    };
    document.body.append(container);
    return wheel;
  }

  it("scrolls the area first, then the pane once the area is at its end", () => {
    const atBottom = area(120);
    expect(atBottom(-50)).toEqual({ reachedPane: false, prevented: false });
    expect(atBottom(50)).toEqual({ reachedPane: true, prevented: false });
    const atTop = area(0);
    expect(atTop(-50)).toEqual({ reachedPane: true, prevented: false });
    expect(atTop(50)).toEqual({ reachedPane: false, prevented: false });
  });

  it("leaves the wheel to the pane when the area does not scroll", () => {
    expect(area(0, "")(50)).toEqual({ reachedPane: true, prevented: false });
  });
});
