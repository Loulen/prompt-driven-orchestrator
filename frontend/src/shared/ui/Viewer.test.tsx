import { render, screen, fireEvent, act } from "@testing-library/react";
import { afterEach, describe, it, expect, vi } from "vitest";

import Viewer from "./Viewer";
import { installAgrandirShortcut } from "../lib/agrandirShortcut";
import { foreground } from "../lib/foreground";
import { pressAgrandir } from "../../test/agrandir";
import { imageVisuals } from "./visual";

const images = (...srcs: string[]) => imageVisuals(srcs);
const src = () => screen.getByTestId("viewer-image").getAttribute("src");
const zoomOf = () => Number(screen.getByTestId("viewer-content").getAttribute("data-zoom"));
const transformOf = () => (screen.getByTestId("viewer-content") as HTMLElement).style.transform;
const isDisabled = (id: string) => (screen.getByTestId(id) as HTMLButtonElement).disabled;

/** A genuine click on the stage: press, release and click at the same spot. */
function clickStage(x = 10, y = 10) {
  const stage = screen.getByTestId("viewer-stage");
  fireEvent.pointerDown(stage, { clientX: x, clientY: y });
  fireEvent.pointerUp(stage, { clientX: x, clientY: y });
  fireEvent.click(stage, { clientX: x, clientY: y });
}

/** The image reports its natural size, as a browser does on load. */
function loadImage(width: number, height: number) {
  const img = screen.getByTestId("viewer-image");
  Object.defineProperty(img, "naturalWidth", { configurable: true, value: width });
  Object.defineProperty(img, "naturalHeight", { configurable: true, value: height });
  fireEvent.load(img);
}

/** A stage of `width` × `height` screen pixels (jsdom lays nothing out). */
function stageSize(width: number, height: number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(width);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(height);
}

afterEach(() => vi.restoreAllMocks());

describe("Viewer", () => {
  it("renders the image at the given index", () => {
    render(<Viewer visuals={images("/runs/r1/artifact?path=a.png")} index={0} onClose={() => {}} />);
    expect(src()).toBe("/runs/r1/artifact?path=a.png");
    expect(screen.getByRole("dialog")).toHaveAttribute("aria-modal", "true");
  });

  describe("closing", () => {
    it("closes on Escape, without the event reaching a parent", () => {
      const onClose = vi.fn();
      const parent = vi.fn();
      // A parent modal listens on `window` too, registered before the viewer opens.
      window.addEventListener("keydown", parent);
      render(<Viewer visuals={images("/x.png", "/y.png")} index={0} onClose={onClose} />);
      fireEvent.keyDown(window, { key: "ArrowRight" });
      fireEvent.keyDown(window, { key: "Escape" });
      window.removeEventListener("keydown", parent);
      expect(onClose).toHaveBeenCalledTimes(1);
      expect(parent).not.toHaveBeenCalled();
    });

    // CORE-544: the Visionneuse is the foreground's top layer; the shortcut closes it, as Escape.
    it("closes on the Agrandir shortcut, over a modal, and gives the focus back to the opener", () => {
      const modal = vi.fn();
      const offModal = foreground.register({ kind: "target", layer: "modal", toggle: modal });
      const uninstall = installAgrandirShortcut();
      const opener = document.createElement("button");
      document.body.appendChild(opener);
      opener.focus();
      try {
        let open = true;
        const onClose = vi.fn(() => (open = false));
        const { rerender } = render(<Viewer visuals={images("/x.png")} index={0} onClose={onClose} />);
        expect(pressAgrandir()).toBe(true);
        expect(onClose).toHaveBeenCalledTimes(1);
        expect(modal).not.toHaveBeenCalled();
        rerender(open ? <Viewer visuals={images("/x.png")} index={0} onClose={onClose} /> : <></>);
        expect(document.activeElement).toBe(opener);
      } finally {
        uninstall();
        offModal();
        opener.remove();
      }
    });

    it("closes on a click on the backdrop made without moving", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/x.png")} index={0} onClose={onClose} />);
      clickStage();
      expect(onClose).toHaveBeenCalledTimes(1);
    });

    it("stays open after a drag that ends on the backdrop", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/x.png")} index={0} onClose={onClose} />);
      const stage = screen.getByTestId("viewer-stage");
      fireEvent.pointerDown(stage, { clientX: 10, clientY: 10 });
      fireEvent.pointerUp(stage, { clientX: 40, clientY: 10 });
      fireEvent.click(stage, { clientX: 40, clientY: 10 });
      expect(onClose).not.toHaveBeenCalled();
    });

    it("stays open when the visual itself is clicked", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/x.png")} index={0} onClose={onClose} />);
      const img = screen.getByTestId("viewer-image");
      fireEvent.pointerDown(img);
      fireEvent.pointerUp(img);
      fireEvent.click(img);
      expect(onClose).not.toHaveBeenCalled();
    });

    it("stays open when a press on the visual is released over the backdrop", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/x.png")} index={0} onClose={onClose} />);
      const stage = screen.getByTestId("viewer-stage");
      fireEvent.pointerDown(screen.getByTestId("viewer-image"));
      fireEvent.pointerUp(stage);
      fireEvent.click(stage);
      expect(onClose).not.toHaveBeenCalled();
    });

    it("closes via the ✕ button", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/x.png")} index={0} onClose={onClose} />);
      fireEvent.click(screen.getByTestId("viewer-close"));
      expect(onClose).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId("viewer-close")).toHaveAttribute("aria-label", "Close");
    });

    it("does not close on unrelated keys", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/x.png")} index={0} onClose={onClose} />);
      fireEvent.keyDown(window, { key: "a" });
      expect(onClose).not.toHaveBeenCalled();
    });

    it("removes its keydown listener on unmount", () => {
      const onClose = vi.fn();
      const { unmount } = render(<Viewer visuals={images("/x.png", "/y.png")} index={0} onClose={onClose} />);
      unmount();
      fireEvent.keyDown(window, { key: "Escape" });
      fireEvent.keyDown(window, { key: "ArrowRight" });
      expect(onClose).not.toHaveBeenCalled();
    });

    it("takes the focus and gives it back to the opener on close", () => {
      const opener = document.createElement("button");
      document.body.appendChild(opener);
      opener.focus();
      const { unmount } = render(<Viewer visuals={images("/x.png")} index={0} onClose={() => {}} />);
      expect(document.activeElement).toBe(screen.getByTestId("viewer"));
      unmount();
      expect(document.activeElement).toBe(opener);
      opener.remove();
    });
  });

  describe("series", () => {
    it("ArrowRight advances, ArrowLeft retreats", () => {
      render(<Viewer visuals={images("/a.png", "/b.png", "/c.png")} index={1} onClose={() => {}} />);
      fireEvent.keyDown(window, { key: "ArrowRight" });
      expect(src()).toBe("/c.png");
      fireEvent.keyDown(window, { key: "ArrowLeft" });
      fireEvent.keyDown(window, { key: "ArrowLeft" });
      expect(src()).toBe("/a.png");
    });

    it("clamps at both ends (no wrap)", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/a.png", "/b.png")} index={1} onClose={onClose} />);
      fireEvent.keyDown(window, { key: "ArrowRight" });
      expect(src()).toBe("/b.png");
      fireEvent.keyDown(window, { key: "ArrowLeft" });
      fireEvent.keyDown(window, { key: "ArrowLeft" });
      expect(src()).toBe("/a.png");
      expect(onClose).not.toHaveBeenCalled();
    });

    it("is inert for a single visual: no chevrons nor counter, the zoom bar stays", () => {
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      fireEvent.keyDown(window, { key: "ArrowRight" });
      expect(src()).toBe("/a.png");
      expect(screen.queryByTestId("viewer-prev")).toBeNull();
      expect(screen.queryByTestId("viewer-next")).toBeNull();
      expect(screen.queryByTestId("viewer-counter")).toBeNull();
      expect(screen.getByTestId("viewer-bar")).toBeInTheDocument();
    });

    it("shows « N of M » and chevrons whose disabled state tracks the ends", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/a.png", "/b.png", "/c.png")} index={0} onClose={onClose} />);
      expect(screen.getByTestId("viewer-counter").textContent).toBe("1 of 3");
      expect(isDisabled("viewer-prev")).toBe(true);
      fireEvent.click(screen.getByTestId("viewer-next"));
      expect(screen.getByTestId("viewer-counter").textContent).toBe("2 of 3");
      expect(src()).toBe("/b.png");
      fireEvent.click(screen.getByTestId("viewer-next"));
      expect(screen.getByTestId("viewer-counter").textContent).toBe("3 of 3");
      expect(isDisabled("viewer-next")).toBe(true);
      expect(isDisabled("viewer-prev")).toBe(false);
      expect(onClose).not.toHaveBeenCalled();
    });

    it("keeps two identical images as two visuals", () => {
      render(<Viewer visuals={images("/a.png", "/a.png")} index={1} onClose={() => {}} />);
      expect(screen.getByTestId("viewer-counter").textContent).toBe("2 of 2");
    });
  });

  describe("zoom", () => {
    it("opens fitted: the whole image within a 48 px margin", () => {
      stageSize(1000, 800);
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      loadImage(2000, 1000);
      // min((1000 - 96) / 2000, (800 - 96) / 1000) = 0.452, centred.
      expect(zoomOf()).toBeCloseTo(0.452);
      expect(transformOf()).toBe("translate(48px, 174px) scale(0.452)");
      expect(screen.getByTestId("viewer-percent").textContent).toBe("45%");
      expect(isDisabled("viewer-fit")).toBe(true);
      expect(isDisabled("viewer-zoom-out")).toBe(true);
    });

    it("never fits a small image past its natural size", () => {
      stageSize(1000, 800);
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      loadImage(200, 100);
      expect(zoomOf()).toBe(1);
      expect(transformOf()).toBe("translate(400px, 350px) scale(1)");
      expect(screen.getByTestId("viewer-percent").textContent).toBe("100%");
    });

    it("zooms in and out with the buttons, never below the fitted view", () => {
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      expect(zoomOf()).toBe(1);
      fireEvent.click(screen.getByTestId("viewer-zoom-in"));
      expect(zoomOf()).toBeCloseTo(1.2);
      expect(screen.getByTestId("viewer-percent").textContent).toBe("120%");
      expect(isDisabled("viewer-zoom-out")).toBe(false);
      expect(isDisabled("viewer-fit")).toBe(false);
      fireEvent.click(screen.getByTestId("viewer-zoom-out"));
      expect(zoomOf()).toBeCloseTo(1);
      expect(isDisabled("viewer-zoom-out")).toBe(true);
    });

    it("keeps the focus in the Visionneuse when the focused button turns disabled", () => {
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      fireEvent.click(screen.getByTestId("viewer-zoom-in"));
      const fit = screen.getByTestId("viewer-fit");
      fit.focus();
      fireEvent.click(fit);
      expect(isDisabled("viewer-fit")).toBe(true);
      expect(document.activeElement).toBe(screen.getByTestId("viewer"));
    });

    it("takes the focus back when the browser drops it on the body as Zoom out turns disabled", () => {
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      fireEvent.click(screen.getByTestId("viewer-zoom-in"));
      // Chrome blurs a focused button that turns disabled: the focus lands on <body>.
      (document.activeElement as HTMLElement).blur();
      expect(document.activeElement).toBe(document.body);
      fireEvent.click(screen.getByTestId("viewer-zoom-out"));
      expect(isDisabled("viewer-zoom-out")).toBe(true);
      expect(document.activeElement).toBe(screen.getByTestId("viewer"));
    });

    it("caps the zoom at 8 × the fitted view", () => {
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      for (let i = 0; i < 20; i++) fireEvent.click(screen.getByTestId("viewer-zoom-in"));
      expect(zoomOf()).toBeCloseTo(8);
      expect(isDisabled("viewer-zoom-in")).toBe(true);
    });

    it("Fit brings the zoomed view back to the fitted one", () => {
      stageSize(1000, 800);
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      loadImage(2000, 1000);
      const fitted = transformOf();
      fireEvent.click(screen.getByTestId("viewer-zoom-in"));
      expect(transformOf()).not.toBe(fitted);
      fireEvent.click(screen.getByTestId("viewer-fit"));
      expect(transformOf()).toBe(fitted);
      expect(isDisabled("viewer-fit")).toBe(true);
    });

    it("keeps a pinch over the zoom bar from zooming the page", () => {
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      expect(fireEvent.wheel(screen.getByTestId("viewer-bar"), { deltaY: -10, ctrlKey: true })).toBe(false);
      expect(fireEvent.wheel(screen.getByTestId("viewer-bar"), { deltaY: -10 })).toBe(true);
    });

    it("zooms on the wheel, and keeps the browser from zooming the page on a pinch", () => {
      render(<Viewer visuals={images("/a.png")} index={0} onClose={() => {}} />);
      const stage = screen.getByTestId("viewer-stage");
      // fireEvent returns false when the default was prevented.
      expect(fireEvent.wheel(stage, { deltaY: -100 })).toBe(false);
      expect(zoomOf()).toBeGreaterThan(1);
      const before = zoomOf();
      expect(fireEvent.wheel(stage, { deltaY: -10, ctrlKey: true })).toBe(false);
      expect(zoomOf()).toBeGreaterThan(before);
    });

    it("pans on a drag, without closing", () => {
      const onClose = vi.fn();
      render(<Viewer visuals={images("/a.png")} index={0} onClose={onClose} />);
      const stage = screen.getByTestId("viewer-stage");
      // d3 follows the drag on `event.view`, which jsdom will not take in the init.
      const mouse = (type: string, target: Element | Window, clientX: number, clientY: number) => {
        const e = new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, button: 0 });
        Object.defineProperty(e, "view", { value: window });
        fireEvent(target, e);
      };
      mouse("mousedown", stage, 10, 10);
      mouse("mousemove", window, 60, 30);
      mouse("mouseup", window, 60, 30);
      expect(transformOf()).toBe("translate(50px, 20px) scale(1)");
      expect(onClose).not.toHaveBeenCalled();
    });

    it("comes back fitted on a change of visual", () => {
      stageSize(1000, 800);
      render(<Viewer visuals={images("/a.png", "/b.png")} index={0} onClose={() => {}} />);
      loadImage(2000, 1000);
      fireEvent.click(screen.getByTestId("viewer-zoom-in"));
      fireEvent.click(screen.getByTestId("viewer-zoom-in"));
      act(() => {
        fireEvent.keyDown(window, { key: "ArrowRight" });
      });
      // The zoom of the previous image is gone, the new one waits for its size, hidden.
      expect(zoomOf()).toBe(1);
      expect((screen.getByTestId("viewer-content") as HTMLElement).style.visibility).toBe("hidden");
      loadImage(500, 400);
      expect((screen.getByTestId("viewer-content") as HTMLElement).style.visibility).toBe("");
      expect(zoomOf()).toBe(1);
      expect(transformOf()).toBe("translate(250px, 200px) scale(1)");
      expect(isDisabled("viewer-fit")).toBe(true);
    });
  });
});
