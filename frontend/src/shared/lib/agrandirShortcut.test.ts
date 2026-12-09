import { afterEach, describe, expect, it, vi } from "vitest";
import { installAgrandirShortcut } from "./agrandirShortcut";
import { createForegroundRegistry } from "./foreground";
import { installReadOnlyGuard } from "../../lib/tourReadOnly";

const chord = (init: KeyboardEventInit = {}) =>
  new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true, ...init });

describe("installAgrandirShortcut", () => {
  let uninstall = () => {};
  afterEach(() => {
    uninstall();
    document.body.innerHTML = "";
  });

  it("toggles the surface in the foreground and keeps the keystroke from the field", () => {
    const registry = createForegroundRegistry();
    const toggle = vi.fn();
    registry.register({ kind: "target", layer: "terminal", toggle });
    uninstall = installAgrandirShortcut(document, registry);
    const field = document.createElement("textarea");
    document.body.appendChild(field);
    const fieldKeys = vi.fn();
    field.addEventListener("keydown", fieldKeys);
    const event = chord();
    field.dispatchEvent(event);
    expect(toggle).toHaveBeenCalledTimes(1);
    expect(event.defaultPrevented).toBe(true);
    expect(fieldKeys).not.toHaveBeenCalled();
  });

  it("leaves the keystroke to the browser without a target", () => {
    uninstall = installAgrandirShortcut(document, createForegroundRegistry());
    const event = chord();
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it("does nothing under a screen", () => {
    const registry = createForegroundRegistry();
    const toggle = vi.fn();
    registry.register({ kind: "target", layer: "terminal", toggle });
    registry.register({ kind: "screen", layer: "modal" });
    uninstall = installAgrandirShortcut(document, registry);
    const event = chord();
    document.body.dispatchEvent(event);
    expect(toggle).not.toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(false);
  });

  it("toggles once for a held chord, and ignores other keys", () => {
    const registry = createForegroundRegistry();
    const toggle = vi.fn();
    registry.register({ kind: "target", layer: "terminal", toggle });
    uninstall = installAgrandirShortcut(document, registry);
    document.body.dispatchEvent(chord());
    const repeat = chord({ repeat: true });
    document.body.dispatchEvent(repeat);
    document.body.dispatchEvent(chord({ shiftKey: false }));
    expect(toggle).toHaveBeenCalledTimes(1);
    expect(repeat.defaultPrevented).toBe(true);
  });

  it("obeys the tour's read-only guard like any other keystroke", () => {
    const registry = createForegroundRegistry();
    const toggle = vi.fn();
    registry.register({ kind: "target", layer: "terminal", toggle });
    uninstall = installAgrandirShortcut(document, registry);
    const region = document.createElement("div");
    const field = document.createElement("textarea");
    region.appendChild(field);
    document.body.appendChild(region);
    const removeGuard = installReadOnlyGuard(() => ({ regions: [region], open: [], explore: [] }));
    try {
      field.dispatchEvent(chord());
      expect(toggle).not.toHaveBeenCalled();
      // Outside the read-only area, the shortcut works.
      document.body.dispatchEvent(chord());
      expect(toggle).toHaveBeenCalledTimes(1);
    } finally {
      removeGuard();
    }
  });
});
