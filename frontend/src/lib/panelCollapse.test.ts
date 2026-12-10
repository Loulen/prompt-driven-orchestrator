import { afterEach, describe, expect, it } from "vitest";
import {
  PANEL_COLLAPSE_KEYS,
  loadPanelCollapsed,
  panelHotkey,
  savePanelCollapsed,
} from "./panelCollapse";

describe("the collapse preference of a side panel", () => {
  afterEach(() => localStorage.clear());

  it("is open until the person collapses it", () => {
    expect(loadPanelCollapsed("runs")).toBe(false);
    expect(loadPanelCollapsed("path")).toBe(false);
    expect(loadPanelCollapsed("detail")).toBe(false);
  });

  it("is kept on the device, one key per panel", () => {
    savePanelCollapsed("path", true);
    expect(loadPanelCollapsed("path")).toBe(true);
    expect(loadPanelCollapsed("runs")).toBe(false);
    expect(loadPanelCollapsed("detail")).toBe(false);
    savePanelCollapsed("path", false);
    expect(loadPanelCollapsed("path")).toBe(false);
  });

  it("shares the Runs list between the two modes, not the right panel", () => {
    expect(new Set(Object.values(PANEL_COLLAPSE_KEYS)).size).toBe(3);
  });

  it("reads an unknown value as open", () => {
    localStorage.setItem(PANEL_COLLAPSE_KEYS.runs, "sideways");
    expect(loadPanelCollapsed("runs")).toBe(false);
  });
});

describe("panelHotkey", () => {
  const key = (k: string, init: Partial<KeyboardEventInit> = {}, target?: HTMLElement) => {
    const e = new KeyboardEvent("keydown", { key: k, ...init });
    if (target) Object.defineProperty(e, "target", { value: target });
    return e;
  };

  it("gives `[` to the left panel and `]` to the right one", () => {
    expect(panelHotkey(key("["))).toBe("left");
    expect(panelHotkey(key("]"))).toBe("right");
    expect(panelHotkey(key("a"))).toBeNull();
  });

  it("takes AltGr, the way a French keyboard types the brackets", () => {
    expect(panelHotkey(key("[", { ctrlKey: true, altKey: true }))).toBe("left");
    const e = key("]");
    Object.defineProperty(e, "getModifierState", { value: (m: string) => m === "AltGraph" });
    expect(panelHotkey(e)).toBe("right");
  });

  it("ignores a held key, a key in a dialog, or any key while a modal is open", () => {
    expect(panelHotkey(key("[", { repeat: true }))).toBeNull();
    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    const button = document.createElement("button");
    dialog.appendChild(button);
    expect(panelHotkey(key("[", {}, button))).toBeNull();
    dialog.setAttribute("aria-modal", "true");
    document.body.appendChild(dialog);
    expect(panelHotkey(key("]"))).toBeNull();
    dialog.remove();
    expect(panelHotkey(key("]"))).toBe("right");
  });

  it("ignores the keys with a modifier or while typing", () => {
    expect(panelHotkey(key("[", { ctrlKey: true }))).toBeNull();
    expect(panelHotkey(key("]", { metaKey: true }))).toBeNull();
    expect(panelHotkey(key("[", { altKey: true }))).toBeNull();
    expect(panelHotkey(key("[", {}, document.createElement("textarea")))).toBeNull();
    expect(panelHotkey(key("[", {}, document.createElement("input")))).toBeNull();
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    expect(panelHotkey(key("]", {}, editable))).toBeNull();
  });

  it("leaves a key already handled to its handler", () => {
    const e = key("[", { cancelable: true });
    e.preventDefault();
    expect(panelHotkey(e)).toBeNull();
  });
});
