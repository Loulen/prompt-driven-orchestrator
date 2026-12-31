/**
 * The toasts above the footer of the open windows (CORE-704). jsdom lays nothing
 * out: a footer's top is the `data-foot-top` of its window, and a resize is told by hand.
 */
import { useRef, type ReactNode } from "react";
import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_UI_SCALE, setUiScale } from "../../lib/uiScale";
import { BehindContext } from "../lib/behindLayer";
import { forgetModalFrames } from "../../test/modalFrame";
import FramedDialog from "./FramedDialog";
import { Modal } from "./kit/Modal";
import { useModalFrame } from "./kit/modalFrame";
import Toaster from "./Toaster";
import { resetToasts, toast } from "./toast";

forgetModalFrames();

const FOOT = ".d-frame__foot, .art__foot";
let observers: Set<() => void>;

beforeEach(() => {
  observers = new Set();
  vi.stubGlobal("innerHeight", 900);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      private readonly tell: () => void;
      constructor(tell: () => void) {
        this.tell = tell;
      }
      observe() {
        observers.add(this.tell);
      }
      unobserve() {}
      disconnect() {
        observers.delete(this.tell);
      }
    },
  );
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const top = this.matches(FOOT) ? Number(this.closest<HTMLElement>("[data-foot-top]")?.dataset.footTop ?? NaN) : NaN;
    return Number.isNaN(top) ? new DOMRect() : new DOMRect(0, top, 500, 40);
  });
});

afterEach(() => {
  act(() => {
    resetToasts();
    setUiScale(DEFAULT_UI_SCALE);
  });
  document.documentElement.style.removeProperty("--app-zoom");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const clear = () => document.querySelector<HTMLElement>(".d-toasts")!.style.getPropertyValue("--toasts-clear");
const say = () => act(() => toast("Run id copied"));

function Framed({ top, foot = true, children }: { top: number; foot?: boolean; children?: ReactNode }) {
  return (
    <FramedDialog size="m" frameKey="t" title="T" data-foot-top={top} actions={foot && <button type="button">OK</button>}>
      {children}
    </FramedDialog>
  );
}

/** A bespoke window on the cadre de modale, with the artifact modal's footer. */
function Bespoke({ top, gestures }: { top: number; gestures?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const frame = useModalFrame(ref, { gestures });
  return (
    <div ref={ref} {...frame.rootProps} data-foot-top={top}>
      <footer className="art__foot">meta</footer>
    </div>
  );
}

const page = (windows?: ReactNode) => (
  <>
    <Toaster />
    {windows}
  </>
);

describe("the toasts and the open windows", () => {
  it("move above the footer of a window that opens, and back when it closes", () => {
    const { rerender } = render(page());
    say();
    expect(clear()).toBe("");
    rerender(page(<Framed top={850} />));
    expect(clear()).toBe("58px");
    rerender(page());
    expect(clear()).toBe("");
  });

  it("show above the footer of a window already open", () => {
    render(page(<Framed top={850} />));
    expect(clear()).toBe("");
    say();
    expect(clear()).toBe("58px");
  });

  it("follow the footer: the window resized, a footer that comes late, the browser window", () => {
    const { rerender } = render(page(<Framed top={850} foot={false} />));
    say();
    expect(clear()).toBe("");
    const resized = () => act(() => observers.forEach((tell) => tell()));
    rerender(page(<Framed top={850} />));
    resized();
    expect(clear()).toBe("58px");
    rerender(page(<Framed top={700} />));
    resized();
    expect(clear()).toBe("208px");
    vi.stubGlobal("innerHeight", 800);
    act(() => void window.dispatchEvent(new Event("resize")));
    expect(clear()).toBe("108px");
  });

  it("follow the UI scale", () => {
    const root = document.body.appendChild(document.createElement("div"));
    root.id = "root";
    const { unmount } = render(page(<Framed top={790} />), { container: root });
    say();
    act(() => setUiScale(100));
    expect(clear()).toBe("118px");
    act(() => setUiScale(110));
    expect(Number.parseFloat(clear())).toBeCloseTo(108);
    unmount();
    root.remove();
  });

  it("count the highest footer of several windows, then the one left", () => {
    const { rerender } = render(page([<Framed key="a" top={850} />, <Framed key="b" top={600} />]));
    say();
    expect(clear()).toBe("308px");
    rerender(page([<Framed key="a" top={850} />]));
    expect(clear()).toBe("58px");
  });

  it("clear the footer of a window that holds another one", () => {
    render(
      page(
        <Framed top={600}>
          <Framed top={850} />
        </Framed>,
      ),
    );
    say();
    expect(clear()).toBe("308px");
  });

  it("count the artifact modal's footer, and a window without gestures", () => {
    const { rerender } = render(page(<Bespoke top={850} />));
    say();
    expect(clear()).toBe("58px");
    rerender(page(<Bespoke key="still" top={800} gestures={false} />));
    expect(clear()).toBe("108px");
  });

  it("stay in place for a native dialog, alone or drawn inside a window", () => {
    const native = (
      <div data-foot-top={600}>
        <Modal title="Report a bug" onClose={() => {}} actions={<button type="button">Send</button>}>
          x
        </Modal>
      </div>
    );
    const { rerender } = render(page(native));
    say();
    expect(document.querySelector("dialog .d-frame__foot")).not.toBeNull();
    expect(clear()).toBe("");
    rerender(page(<Framed top={850}>{native}</Framed>));
    expect(clear()).toBe("58px");
  });

  it("stay in place for a window without a footer", () => {
    render(page(<Framed top={850} foot={false} />));
    say();
    expect(clear()).toBe("");
  });

  it("stay in place for a window behind another layer, until it is back in front", () => {
    const layer = (behind: boolean) =>
      page(
        <BehindContext value={behind}>
          <Framed top={850} />
        </BehindContext>,
      );
    const { rerender } = render(layer(true));
    say();
    expect(clear()).toBe("");
    rerender(layer(false));
    expect(clear()).toBe("58px");
    rerender(layer(true));
    expect(clear()).toBe("");
  });

  it("measure nothing without a toast", () => {
    render(page(<Framed top={850} />));
    const before = observers.size;
    say();
    expect(observers.size).toBe(before + 1);
    act(() => resetToasts());
    expect(observers.size).toBe(before);
    expect(clear()).toBe("");
  });
});
