/**
 * `AnchoredPanel` in a box that clips its anchor (the scrolling body of a
 * Modal above its foot): where it opens, and which scroll closes it.
 */
import { act, fireEvent, render, screen } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AnchoredPanel } from "./layer";

type Box = { top: number; bottom: number; left: number; right: number };

/** Screen rects by test id; the panel has its own. jsdom lays nothing out. */
function layout(boxes: Record<string, Box>, panel: Box) {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const b = this.classList.contains("d-pop") ? panel : boxes[this.dataset.testid ?? ""];
    const { top, bottom, left, right } = b ?? { top: 0, bottom: 0, left: 0, right: 0 };
    return { top, bottom, left, right, x: left, y: top, width: right - left, height: bottom - top, toJSON() {} } as DOMRect;
  });
}

function Harness({ open = true, onClose = () => {} }: { open?: boolean; onClose?: () => void }) {
  const anchor = useRef<HTMLSpanElement>(null);
  return (
    <div data-testid="body" style={{ overflow: "auto" }}>
      <span data-testid="anchor" ref={anchor}>
        Attach
      </span>
      <AnchoredPanel anchor={anchor} open={open} onClose={onClose} role="dialog" aria-label="Pick">
        <button type="button">New</button>
      </AnchoredPanel>
    </div>
  );
}

/** Opened once the anchor is mounted, as a click on it does. */
function openPanel(onClose = () => {}) {
  const { rerender } = render(<Harness open={false} onClose={onClose} />);
  rerender(<Harness onClose={onClose} />);
}

afterEach(() => vi.restoreAllMocks());

describe("AnchoredPanel in a box that clips its anchor", () => {
  // The window is 1024 x 768 in jsdom; the body of the Modal ends at 600,
  // its foot lies under it, outside the scrolling box.
  const boxes = {
    body: { top: 100, bottom: 600, left: 0, right: 800 },
    anchor: { top: 560, bottom: 580, left: 100, right: 200 },
  };
  const panel = { top: 0, bottom: 100, left: 0, right: 200 };

  it("flips up when it would cover what lies under the box, though the window has room", () => {
    layout(boxes, panel);
    openPanel();
    const pop = screen.getByRole("dialog", { name: "Pick" });
    expect(pop.dataset.side).toBe("top");
    expect(pop.style.top).toBe("458px");
    expect(pop.style.maxHeight).toBe("");
  });

  it("opens down when the box has room under the anchor", () => {
    layout({ ...boxes, anchor: { top: 200, bottom: 220, left: 100, right: 200 } }, panel);
    openPanel();
    const pop = screen.getByRole("dialog", { name: "Pick" });
    expect(pop.dataset.side).toBe("bottom");
    expect(pop.style.top).toBe("222px");
  });

  it("falls back on the window when the box has room on neither side", () => {
    layout({ ...boxes, body: { top: 540, bottom: 600, left: 0, right: 800 } }, panel);
    openPanel();
    const pop = screen.getByRole("dialog", { name: "Pick" });
    expect(pop.dataset.side).toBe("bottom");
    expect(pop.style.top).toBe("582px");
  });

  it("stays open on a scroll that left the anchor where the panel was placed", () => {
    // The scroll that brought the anchor into view before the click is
    // delivered at the next frame, after the panel opened.
    layout(boxes, panel);
    const onClose = vi.fn();
    openPanel(onClose);
    act(() => {
      fireEvent.scroll(screen.getByTestId("body"));
    });
    expect(onClose).not.toHaveBeenCalled();
  });

  it("closes on a scroll that moves the anchor", () => {
    layout(boxes, panel);
    const onClose = vi.fn();
    openPanel(onClose);
    layout({ ...boxes, anchor: { top: 500, bottom: 520, left: 100, right: 200 } }, panel);
    act(() => {
      fireEvent.scroll(screen.getByTestId("body"));
    });
    expect(onClose).toHaveBeenCalledOnce();
  });
});
