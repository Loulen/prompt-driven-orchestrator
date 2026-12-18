import { render, screen, fireEvent } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";
import SessionChip from "./SessionChip";

function rect(left: number, right: number): DOMRect {
  return { left, right, width: right - left, top: 0, bottom: 20, height: 20, x: left, y: 0, toJSON: () => ({}) } as DOMRect;
}

/** A bar from x = 0 to `barRight`; the notice, once shown, spans `notice`. */
function renderInBar(barRight: number, notice: [number, number]) {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this.classList.contains("ri-term-bar")) return rect(0, barRight);
    if (this.classList.contains("ri-term-bar__copy-notice")) return rect(...notice);
    return rect(0, 0);
  });
  render(
    <div className="ri-term-bar">
      <SessionChip session="pdo-run1-impl-iter-1" />
    </div>,
  );
  fireEvent.click(screen.getByTestId("term-session-chip"));
  return screen.findByTestId("term-session-notice");
}

describe("SessionChip copy notice", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    Object.defineProperty(document, "execCommand", { value: vi.fn(() => true), configurable: true });
  });

  it("stays beside the chip when the bar has room", async () => {
    const notice = await renderInBar(480, [200, 330]);
    expect(notice.style.getPropertyValue("--copy-notice-shift")).toBe("0px");
  });

  // A long Run name fills the split bar: anchored right of the chip, the notice
  // ran past the bar's edge and the panel clipped it (« Session name co »).
  it("moves left just enough to stay inside the bar", async () => {
    const notice = await renderInBar(480, [420, 550]);
    // 550 - (480 - 4) = 74 px past the bar's inner edge.
    expect(notice.style.getPropertyValue("--copy-notice-shift")).toBe("-74px");
  });

  it("never moves past the bar's left edge", async () => {
    const notice = await renderInBar(100, [40, 170]);
    expect(notice.style.getPropertyValue("--copy-notice-shift")).toBe("-36px");
  });
});
