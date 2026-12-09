import { describe, expect, it } from "vitest";
import { isTyping, label, matches, platformOf } from "./shortcuts";

function key(init: KeyboardEventInit, target?: EventTarget): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  if (target) Object.defineProperty(event, "target", { value: target });
  return event;
}

describe("matches", () => {
  it("takes Ctrl+Shift+Enter and ⌘+Shift+Enter alike", () => {
    expect(matches("agrandir", key({ key: "Enter", ctrlKey: true, shiftKey: true }))).toBe(true);
    expect(matches("agrandir", key({ key: "Enter", metaKey: true, shiftKey: true }))).toBe(true);
  });

  it("compares the key without its case", () => {
    expect(matches("agrandir", key({ key: "ENTER", ctrlKey: true, shiftKey: true }))).toBe(true);
  });

  it("refuses Alt, so AltGr never fires it", () => {
    expect(matches("agrandir", key({ key: "Enter", ctrlKey: true, shiftKey: true, altKey: true }))).toBe(false);
  });

  it("needs every modifier of the chord", () => {
    expect(matches("agrandir", key({ key: "Enter", shiftKey: true }))).toBe(false);
    expect(matches("agrandir", key({ key: "Enter", ctrlKey: true }))).toBe(false);
    expect(matches("agrandir", key({ key: "m", ctrlKey: true, shiftKey: true }))).toBe(false);
  });

  it("holds while the user types: in a field and in xterm", () => {
    const field = document.createElement("textarea");
    const xterm = document.createElement("textarea");
    xterm.className = "xterm-helper-textarea";
    expect(matches("agrandir", key({ key: "Enter", ctrlKey: true, shiftKey: true }, field))).toBe(true);
    expect(matches("agrandir", key({ key: "Enter", ctrlKey: true, shiftKey: true }, xterm))).toBe(true);
  });

  it("leaves an IME composition alone", () => {
    expect(matches("agrandir", key({ key: "Enter", ctrlKey: true, shiftKey: true, isComposing: true }))).toBe(false);
  });
});

describe("label", () => {
  it("draws the chord in symbols on a Mac", () => {
    expect(label("agrandir", "mac")).toBe("⌘⇧↩");
  });

  it("spells it out elsewhere", () => {
    expect(label("agrandir", "other")).toBe("Ctrl+Shift+Enter");
  });
});

describe("platformOf", () => {
  it("knows a Mac by its platform or its user agent", () => {
    expect(platformOf({ platform: "MacIntel", userAgent: "" })).toBe("mac");
    expect(platformOf({ platform: "", userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)" })).toBe("mac");
    expect(platformOf({ platform: "Linux x86_64", userAgent: "Mozilla/5.0 (X11; Linux x86_64)" })).toBe("other");
  });
});

describe("isTyping", () => {
  it("is true in a text field, a text area, a select and an editable zone", () => {
    const input = document.createElement("input");
    const textarea = document.createElement("textarea");
    const select = document.createElement("select");
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    const inside = document.createElement("span");
    editable.appendChild(inside);
    for (const el of [input, textarea, select, editable, inside]) expect(isTyping(el)).toBe(true);
  });

  it("is true in the xterm terminal", () => {
    const term = document.createElement("div");
    term.className = "xterm";
    const screen = document.createElement("div");
    term.appendChild(screen);
    const helper = document.createElement("textarea");
    helper.className = "xterm-helper-textarea";
    expect(isTyping(screen)).toBe(true);
    expect(isTyping(helper)).toBe(true);
  });

  it("is false on a button, a checkbox, the body or nothing", () => {
    const checkbox = document.createElement("input");
    checkbox.type = "checkbox";
    const off = document.createElement("div");
    off.setAttribute("contenteditable", "false");
    expect(isTyping(document.createElement("button"))).toBe(false);
    expect(isTyping(checkbox)).toBe(false);
    expect(isTyping(off)).toBe(false);
    expect(isTyping(document.body)).toBe(false);
    expect(isTyping(null)).toBe(false);
  });
});
