import { act, fireEvent } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { vi } from "vitest";

/**
 * The real xterm in a browser without layout. A cell is 0.6 × 1.2 times the font size, as the
 * terminal's own font draws it; every pane measures `area`. The rest (the fit, the grid, the
 * mouse, the selection, the escape sequences) is xterm's.
 */
export function layTerminalsOut(area = { width: 652, height: 390 }) {
  const opened = vi.spyOn(Terminal.prototype, "open");
  const observers = new Set<() => void>();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      readonly notify: () => void;
      constructor(notify: () => void) {
        this.notify = notify;
      }
      observe() {
        observers.add(this.notify);
      }
      unobserve() {}
      disconnect() {
        observers.delete(this.notify);
      }
    },
  );
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} }));

  const measures = (el: HTMLElement) => el.classList.contains("xterm-char-measure-element");
  const font = (el: HTMLElement) => Number.parseFloat(el.style.fontSize);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    return measures(this) ? (this.textContent?.length ?? 0) * font(this) * 0.6 : 0;
  });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
    return measures(this) ? font(this) * 1.2 : 0;
  });
  // jsdom reads every style sheet of the page at each computed style, and each terminal writes one of
  // hundreds of colour rules. Neither is worth its time here: the sheet is not parsed, and a pane's
  // style is its size and what its element says.
  const computed = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((el, pseudo) => {
    const pane = el.classList.contains("ri-term-screen");
    if (!pane && !el.closest(".xterm")) return computed(el, pseudo);
    const own = (el as HTMLElement).style;
    return { getPropertyValue: (name: string) => (pane && (name === "width" || name === "height") ? `${area[name]}px` : own.getPropertyValue(name) || (name.startsWith("padding") ? "0px" : "")) } as CSSStyleDeclaration;
  });
  const create = document.createElement.bind(document);
  vi.spyOn(document, "createElement").mockImplementation((tag: string, options?: ElementCreationOptions) => {
    const el = create(tag, options);
    if (tag === "style") el.setAttribute("type", "text/not-parsed");
    return el;
  });

  const terminals = {
    area,
    /** Every terminal opened, in order. */
    get all(): Terminal[] {
      return opened.mock.contexts as Terminal[];
    },
    get last(): Terminal {
      const term = terminals.all.at(-1);
      if (!term) throw new Error("no terminal was opened");
      return term;
    },
    /** The pane now measures this. */
    resize: (to: Partial<typeof area>) =>
      act(async () => {
        Object.assign(area, to);
        for (const notify of [...observers]) notify();
        await vi.advanceTimersByTimeAsync(20);
      }),
  };
  return terminals;
}

/** The grid of a terminal: `80x24 at 13.2px`. */
export const gridOf = (term: Terminal) => `${term.cols}x${term.rows} at ${Number(term.options.fontSize!.toFixed(2))}px`;

/** What the terminal shows, a string per row, without the empty rows under the last one. */
export function rowsOf(term: Terminal): string[] {
  const buffer = term.buffer.active;
  const rows = Array.from({ length: term.rows }, (_, y) => buffer.getLine(buffer.viewportY + y)?.translateToString(true) ?? "(no line)");
  while (rows.length > 0 && rows.at(-1) === "") rows.pop();
  return rows;
}

/** What a person does on a terminal, with the events a browser sends. Positions are `[column, row]`, from 0. */
export const hands = {
  at(term: Terminal, [x, y]: [number, number]) {
    const { cell } = (term as unknown as { _core: { _renderService: { dimensions: { css: { cell: { width: number; height: number } } } } } })._core
      ._renderService.dimensions.css;
    return { clientX: x * cell.width, clientY: (y + 0.5) * cell.height };
  },
  /** Drag from one cell to another; returns whether the pane's mousedown was left to the browser. */
  drag(term: Terminal, from: [number, number], to: [number, number], init: MouseEventInit = {}) {
    const screen = term.element!.querySelector(".xterm-screen")!;
    const left = fireEvent.mouseDown(screen, { ...hands.at(term, from), buttons: 1, detail: 1, ...init });
    fireEvent.mouseMove(screen, { ...hands.at(term, to), buttons: 1, ...init });
    fireEvent.mouseUp(screen, { ...hands.at(term, to), ...init });
    return left;
  },
  /** Move the pointer over a cell, no button held. */
  hover(term: Terminal, to: [number, number]) {
    fireEvent.mouseMove(term.element!.querySelector(".xterm-screen")!, { ...hands.at(term, to), buttons: 0 });
  },
  /** Turn the wheel over the pane; returns whether the page kept the event for itself. */
  wheel(term: Terminal, deltaY: number, init: WheelEventInit = {}) {
    return !fireEvent.wheel(term.element!.querySelector(".xterm-screen")!, { ...hands.at(term, [3, 1]), deltaY, ...init });
  },
  /** Press a key in the terminal; returns whether the page consumed it. */
  press(term: Terminal, key: string, init: KeyboardEventInit = {}) {
    const code = { Enter: 13, Escape: 27 }[key] ?? key.toUpperCase().charCodeAt(0);
    const left = fireEvent.keyDown(term.textarea!, { key, keyCode: code, ...init });
    if (left && key.length === 1 && !init.ctrlKey && !init.metaKey) fireEvent.keyPress(term.textarea!, { key, charCode: key.charCodeAt(0), ...init });
    fireEvent.keyUp(term.textarea!, { key, keyCode: code, ...init });
    return !left;
  },
};

/** A paste as the browser sends it; returns whether the page consumed it. */
export function paste(target: Element, files: File[], text = "") {
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.assign(event, { clipboardData: { files, getData: () => text } });
  act(() => void target.dispatchEvent(event));
  return event.defaultPrevented;
}
