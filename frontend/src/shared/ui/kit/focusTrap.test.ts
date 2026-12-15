import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";
import { keepTabInside } from "./focusTrap";

// jsdom lays nothing out: every element counts as shown here.
beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "offsetParent", {
    configurable: true,
    get() {
      return this.parentNode;
    },
  });
});
afterAll(() => {
  delete (HTMLElement.prototype as { offsetParent?: unknown }).offsetParent;
});

function tab(shiftKey = false) {
  return new KeyboardEvent("keydown", { key: "Tab", shiftKey, cancelable: true });
}

function setup() {
  document.body.innerHTML = `
    <button id="page">page</button>
    <div id="box" tabindex="-1">
      <button id="first">first</button>
      <input id="mid" />
      <button id="last">last</button>
    </div>`;
  const $ = (id: string) => document.getElementById(id) as HTMLElement;
  return { box: $("box"), page: $("page"), first: $("first"), mid: $("mid"), last: $("last") };
}

describe("keepTabInside", () => {
  afterEach(() => (document.body.innerHTML = ""));

  it("wraps past the last control to the first, and before the first to the last", () => {
    const { box, first, last } = setup();
    last.focus();
    const forward = tab();
    expect(keepTabInside(forward, box)).toBe(true);
    expect(forward.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(first);
    const back = tab(true);
    expect(keepTabInside(back, box)).toBe(true);
    expect(document.activeElement).toBe(last);
  });

  it("leaves a Tab between two controls inside to the browser", () => {
    const { box, first } = setup();
    first.focus();
    const event = tab();
    expect(keepTabInside(event, box)).toBe(false);
    expect(event.defaultPrevented).toBe(false);
    expect(document.activeElement).toBe(first);
  });

  it("brings a focus left on the page into the box: the first control, the last with Shift", () => {
    const { box, page, first, last } = setup();
    page.focus();
    expect(keepTabInside(tab(), box)).toBe(true);
    expect(document.activeElement).toBe(first);
    page.focus();
    expect(keepTabInside(tab(true), box)).toBe(true);
    expect(document.activeElement).toBe(last);
  });

  // A popover of the dialog is portalled outside its box: its Tab is its own.
  it("leaves a Tab from a popover drawn outside the box to the browser", () => {
    const { box } = setup();
    const pop = document.createElement("div");
    pop.className = "d-pop";
    pop.innerHTML = `<input id="in-pop" /><input />`;
    document.body.appendChild(pop);
    const field = document.getElementById("in-pop") as HTMLElement;
    field.focus();
    const event = tab();
    expect(keepTabInside(event, box)).toBe(false);
    expect(event.defaultPrevented).toBe(false);
    expect(document.activeElement).toBe(field);
  });

  it("ignores any other key", () => {
    const { box, page } = setup();
    page.focus();
    expect(keepTabInside(new KeyboardEvent("keydown", { key: "a" }), box)).toBe(false);
    expect(document.activeElement).toBe(page);
  });
});
