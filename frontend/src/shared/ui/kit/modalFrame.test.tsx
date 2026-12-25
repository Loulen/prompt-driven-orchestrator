// The frame every window wears: resize, expand, zoom, their keys, and what each kind of window
// remembers. `Modal`, `OverlayDialog` and `FramedDialog` wear the same one.
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { pressAgrandir } from "../../../test/agrandir";
import { settle } from "../../../test/daemon";
import { table } from "../../../test/table";
import { foreground } from "../../lib/foreground";
import { installAgrandirShortcut } from "../../lib/agrandirShortcut";
import FramedDialog from "../FramedDialog";
import OverlayDialog from "../OverlayDialog";
import { ConfirmDialog, Modal, Select } from "./index";
import { type ModalFrameState, readModalFrame, resetModalFrameMemory, stepModalZoom, writeModalFrame } from "./modalFrameMemory";

/** The browser tells a window its own width when it changes. */
let measure: (() => void)[] = [];
beforeEach(() => {
  vi.useFakeTimers();
  measure = [];
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(changed: () => void) {
        measure.push(changed);
      }
      observe() {}
      disconnect() {}
    },
  );
});
afterEach(() => {
  cleanup();
  localStorage.clear();
  resetModalFrameMemory();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const stored = (key: string) => JSON.parse(localStorage.getItem(`pdo.modal.${key}`) ?? "null");
const grip = (dialog: Element, side: string) => dialog.querySelector<HTMLElement>(`:scope > [data-grip="${side}"]`)!;
const zoomOf = (el: Element | null) => (el as HTMLElement).style.getPropertyValue("zoom");
/** A window as it stands: its size, its zoom, expanded or not. */
const stands = (dialog: HTMLElement) => ({
  width: dialog.style.width,
  height: dialog.style.height,
  zoom: zoomOf(dialog.querySelector(".d-frame__body")),
  expanded: dialog.hasAttribute("data-maximised"),
});
const opened = { width: "", height: "", zoom: "", expanded: false };
/** The box the browser would measure: 600 x 400 at 100, 100. */
const boxed = (dialog: HTMLElement) => (dialog.getBoundingClientRect = () => new DOMRect(100, 100, 600, 400));

const Report = (props: Partial<React.ComponentProps<typeof Modal>>) => (
  <Modal title="Report a bug" size="l" data-testid="bug-report" onClose={() => {}} {...props}>
    <input aria-label="Title" />
  </Modal>
);
const theDialog = (name = "Report a bug") => screen.getByRole("dialog", { name });

it("resizes from its eight grips, centred: twice the pointer's way, inside the page and above a minimum", () => {
  const closed = vi.fn();
  render(<Report onClose={closed} />);
  const dialog = theDialog();
  boxed(dialog);
  const drag = (side: string, dx: number, dy: number, end: "pointerUp" | "lostPointerCapture" | "pointerCancel" = "pointerUp") => {
    const g = grip(dialog, side);
    fireEvent.pointerDown(g, { clientX: 500, clientY: 300 });
    fireEvent.pointerMove(g, { clientX: 500 + dx, clientY: 300 + dy });
    const during = [dialog.style.width, dialog.style.height, screen.getByTestId("modal-size").textContent, document.documentElement.style.getPropertyValue("--d-resize-cursor")];
    fireEvent[end](g, { clientX: 500 + dx, clientY: 300 + dy });
    expect([screen.queryByTestId("modal-size"), document.documentElement.hasAttribute("data-d-resizing")]).toEqual([null, false]);
    const after = [dialog.style.width, dialog.style.height];
    fireEvent.doubleClick(g);
    expect(stands(dialog)).toEqual(opened);
    return [...during, ...after];
  };
  const wide = ["700px", "", "700 × 400"];
  const tall = ["", "500px", "600 × 500"];
  const both = ["700px", "500px", "700 × 500"];
  table<[string, number, number, "lostPointerCapture"?], unknown[]>(
    {
      "the right edge": [["e", 50, 90], [...wide, "ew-resize", "700px", ""]],
      "the left edge": [["w", -50, 90], [...wide, "ew-resize", "700px", ""]],
      "the bottom edge": [["s", 90, 50], [...tall, "ns-resize", "", "500px"]],
      "the top edge": [["n", 90, -50], [...tall, "ns-resize", "", "500px"]],
      "a corner": [["se", 50, 50], [...both, "nwse-resize", "700px", "500px"]],
      "the one across": [["nw", -50, -50], [...both, "nwse-resize", "700px", "500px"]],
      "the other two": [["ne", 50, -50], [...both, "nesw-resize", "700px", "500px"]],
      "and the last": [["sw", -50, 50], [...both, "nesw-resize", "700px", "500px"]],
      // The page is 1024 x 768 here: a margin stays around the window.
      "past the page": [["se", 1500, 1500], ["992px", "704px", "992 × 704", "nwse-resize", "992px", "704px"]],
      "under the minimum": [["se", -500, -500], ["280px", "160px", "280 × 160", "nwse-resize", "280px", "160px"]],
      "the pointer is lost: the size before": [["e", 50, 0, "lostPointerCapture"], [...wide, "ew-resize", "", ""]],
    },
    ([side, dx, dy, end]) => drag(side, dx, dy, end),
  );
  // A zoom stays through a resize.
  fireEvent.click(screen.getByTestId("modal-zoom-in"));
  const g = grip(dialog, "e");
  fireEvent.pointerDown(g, { clientX: 500, clientY: 300 });
  fireEvent.pointerUp(g, { clientX: 550, clientY: 300 });
  expect(stands(dialog)).toEqual({ ...opened, width: "700px", zoom: "1.1" });
  fireEvent.doubleClick(g);
  // Only the main button drags; a release over the backdrop closes nothing.
  fireEvent.pointerDown(grip(dialog, "e"), { clientX: 700, clientY: 300, button: 2 });
  expect(screen.queryByTestId("modal-size")).toBeNull();
  fireEvent.pointerDown(grip(dialog, "e"), { clientX: 700, clientY: 300 });
  fireEvent.pointerUp(dialog, { clientX: 900, clientY: 300 });
  fireEvent.click(dialog);
  expect(closed).not.toHaveBeenCalled();
  // Gone in the middle of a drag, it lets go of the page.
  expect(document.documentElement).toHaveAttribute("data-d-resizing");
  cleanup();
  expect(document.documentElement).not.toHaveAttribute("data-d-resizing");
});

it("zooms its body alone, by its buttons, Ctrl and + − 0, or Ctrl and the wheel, from 50 to 200 %, and leaves the rest to the browser", () => {
  render(<Report />);
  const dialog = theDialog();
  boxed(dialog);
  const field = screen.getByLabelText("Title");
  const body = dialog.querySelector(".d-frame__body")!;
  const at = (name: string) => screen.getByTestId(`modal-zoom-${name}`);
  const key = (el: Element, k: string, more: object = { ctrlKey: true }) => fireEvent.keyDown(el, { key: k, ...more });
  const wheel = (el: Element, deltaY: number, more: object = { ctrlKey: true }) => fireEvent.wheel(el, { deltaY, clientX: 200, clientY: 200, ...more });
  const times = (n: number, gesture: () => unknown) => Array.from({ length: n }, gesture).at(-1);
  // [the gesture, the zoom after it, whether the browser keeps it too]
  const steps: [string, () => unknown, number, boolean?][] = [
    ["Ctrl =", () => key(field, "="), 110, false],
    ["Ctrl +", () => key(field, "+"), 120, false],
    ["Cmd −", () => key(field, "-", { metaKey: true }), 110, false],
    ["the keypad's −", () => key(field, "Subtract", { code: "NumpadSubtract", ctrlKey: true }), 100, false],
    ["Ctrl −", () => key(field, "-"), 90, false],
    ["Ctrl 0", () => key(field, "0"), 100, false],
    ["typing +", () => key(field, "+", {}), 100, true],
    ["AltGr", () => key(field, "0", { ctrlKey: true, altKey: true }), 100, true],
    ["Ctrl = outside of it", () => key(document.body, "="), 100, true],
    ["Ctrl and a notch of the wheel", () => wheel(body, -100), 110, false],
    ["a trackpad's small moves add up", () => (wheel(body, -20), wheel(body, -20)), 110, false],
    ["to a notch", () => wheel(body, -20), 120, false],
    ["back, counted from nothing", () => (wheel(body, -40), wheel(body, 40)), 120, false],
    ["one notch down", () => wheel(body, 20), 110, false],
    ["the wheel alone scrolls", () => wheel(body, -100, {}), 110, true],
    ["over its backdrop", () => wheel(dialog, -100, { ctrlKey: true, clientX: 10, clientY: 10 }), 110, true],
    ["its buttons", () => times(20, () => fireEvent.click(at("in"))), 200],
    ["the percentage resets", () => fireEvent.click(at("reset")), 100],
    ["down to the end", () => times(20, () => fireEvent.click(at("out"))), 50],
  ];
  const got = steps.map(([name, gesture, , kept]) => {
    const left = gesture();
    const shown = Number(screen.getByTestId("modal-zoom").dataset.zoom);
    // What it says is what the body gets; its title bar keeps its size.
    expect([zoomOf(body), at("reset").textContent, at("reset").hasAttribute("data-off"), zoomOf(dialog.querySelector(".d-frame__head"))]).toEqual([
      shown === 100 ? "" : String(shown / 100),
      `${shown}%`,
      shown === 100,
      "",
    ]);
    return [name, shown, ...(kept === undefined ? [] : [left])];
  });
  expect(got).toEqual(steps.map(([name, , zoom, kept]) => [name, zoom, ...(kept === undefined ? [] : [kept])]));
  expect([at("out"), at("in")].map((b) => (b as HTMLButtonElement).disabled)).toEqual([true, false]);
  times(20, () => fireEvent.click(at("in")));
  expect([at("out"), at("in")].map((b) => (b as HTMLButtonElement).disabled)).toEqual([false, true]);

  // From any zoom, a step lands on a ten.
  table<[number, 1 | -1], number>({ "75 up": [[75, 1], 80], "75 down": [[75, -1], 70], "200 up": [[200, 1], 200], "50 down": [[50, -1], 50], unreadable: [[Number.NaN, 1], 110] }, ([z, dir]) =>
    stepModalZoom(z, dir),
  );
});

it("a narrow window shows the percentage alone, which opens the zoom; a list opened inside a zoomed body stays out of the zoom", async () => {
  render(<ConfirmDialog title="Delete pipeline grill?" actionLabel="Delete" onConfirm={() => {}} onClose={() => {}} data-testid="delete-pipeline" />);
  const dialog = theDialog("Delete pipeline grill?");
  const chip = () => screen.getByRole("button", { name: /^Modal zoom \d+%$/ });
  expect([chip().textContent, chip().getAttribute("aria-haspopup"), screen.queryByTestId("modal-zoom-in")]).toEqual(["100%", "dialog", null]);
  fireEvent.click(chip());
  await settle(1000);
  const panel = theDialog("Modal zoom");
  // The focus the panel took opens no bubble over it.
  expect([document.activeElement, screen.queryByRole("tooltip")]).toEqual([within(panel).getByTestId("modal-zoom-out"), null]);
  expect(panel).toHaveTextContent("this kind of modal, this browser");
  const choices = () => within(panel).getAllByRole("radio").map((r) => (r.getAttribute("aria-checked") === "true" ? `(${r.textContent})` : r.textContent)).join(" ");
  expect(choices()).toBe("75% (100%) 125% 150% 200%");
  fireEvent.click(within(panel).getByRole("radio", { name: "150%" }));
  expect([choices(), chip().textContent, stands(dialog).zoom]).toEqual(["75% 100% 125% (150%) 200%", "150%", "1.5"]);
  // Between two of them, a zoom gets a place of its own.
  fireEvent.click(within(panel).getByTestId("modal-zoom-in"));
  expect([choices(), chip().textContent]).toEqual(["75% 100% 125% 150% (160%) 200%", "160%"]);

  // The window grows past 600 px: the zoom is on its bar.
  dialog.getBoundingClientRect = () => new DOMRect(0, 0, 640, 300);
  act(() => measure.forEach((changed) => changed()));
  expect(screen.getByTestId("modal-zoom")).toHaveAttribute("role", "group");
  cleanup();

  render(
    <Modal title="Report a bug" size="l" onClose={() => {}}>
      <Select label="Send to" value="core" onChange={() => {}} options={[{ value: "core", label: "PDO core" }]} />
    </Modal>,
  );
  fireEvent.keyDown(screen.getByRole("button", { name: "Send to" }), { key: "=", ctrlKey: true });
  fireEvent.click(screen.getByRole("button", { name: "Send to" }));
  const list = screen.getByRole("listbox");
  expect([stands(theDialog()).zoom, theDialog().contains(list), theDialog().querySelector(".d-frame__body")!.contains(list)]).toEqual(["1.1", true, false]);
});

it("expands by its button, its title bar or the shortcut, one state for the three, and comes back at its size", async () => {
  const under = vi.fn();
  const off = foreground.register({ kind: "target", layer: "terminal", toggle: under });
  const uninstall = installAgrandirShortcut();
  try {
    render(<Report />);
    const dialog = theDialog();
    boxed(dialog);
    fireEvent.pointerDown(grip(dialog, "e"), { clientX: 700, clientY: 300 });
    fireEvent.pointerUp(grip(dialog, "e"), { clientX: 720, clientY: 300 });
    const expand = screen.getByRole("button", { name: "Expand" });
    const title = screen.getByRole("heading", { name: "Report a bug" });
    const steps: [string, () => unknown, boolean][] = [
      ["its button", () => fireEvent.click(expand), true],
      ["a double-click on a button of the bar is the button's", () => fireEvent.doubleClick(screen.getByRole("button", { name: "Close" })), true],
      ["a double-click on the title bar", () => fireEvent.doubleClick(title), false],
      ["the shortcut, from a field", () => expect(pressAgrandir(screen.getByLabelText("Title"))).toBe(true), true],
      ["a zoom leaves it so", () => (fireEvent.click(screen.getByTestId("modal-zoom-in")), fireEvent.click(screen.getByTestId("modal-zoom-out"))), true],
      ["its button again", () => fireEvent.click(expand), false],
    ];
    const got = steps.map(([name, gesture]) => {
      gesture();
      const { expanded } = stands(dialog);
      expect([expand.getAttribute("aria-pressed"), dialog.querySelectorAll("[data-grip]").length, dialog.style.width, stored("bug-report").maximised]).toEqual(
        expanded ? ["true", 0, "", true] : ["false", 8, "640px", false],
      );
      return [name, expanded];
    });
    expect(got).toEqual(steps.map(([name, , expanded]) => [name, expanded]));
    fireEvent.pointerEnter(expand);
    fireEvent.pointerMove(expand);
    await settle(1000);
    expect(screen.getByRole("tooltip")).toHaveTextContent("Expand (Ctrl+Shift+Enter)Or double-click the title bar");
    cleanup();

    // The highest window alone answers, one opened inside another in the same instant included.
    const expanded = () => screen.getAllByRole("dialog").map((d) => `${d.getAttribute("aria-label")} ${d.hasAttribute("data-maximised")}`);
    const stacks: [React.ReactElement, string[]][] = [
      [<><Report title="Below" /><Report title="Above" data-testid="above" /></>, ["Below false", "Above true"]],
      [
        <Modal title="Outer" onClose={() => {}}>
          <ConfirmDialog title="Sure?" actionLabel="Yes" onConfirm={() => {}} onClose={() => {}} />
        </Modal>,
        ["Outer false", "Sure? true"],
      ],
      [<OverlayDialog title="New Run" onClose={() => {}}>body</OverlayDialog>, ["New Run true"]],
      // A window without the frame is a screen: it hides what is under, and nothing answers.
      [<Report title="Token created" gestures={false} />, ["Token created false"]],
    ];
    for (const [ui, answer] of stacks) {
      const { unmount } = render(ui);
      pressAgrandir();
      expect(expanded()).toEqual(answer);
      unmount();
    }
    expect(under).not.toHaveBeenCalled();
  } finally {
    uninstall();
    off();
  }
});

it("a window without its gestures has no grip, no expand and no zoom, and one inside another has its own", () => {
  render(<Report gestures={false} />);
  const dialog = theDialog();
  expect([dialog.querySelectorAll("[data-grip]").length, within(dialog).getAllByRole("button").map((b) => b.getAttribute("aria-label"))]).toEqual([0, ["Close"]]);
  expect(fireEvent.keyDown(screen.getByLabelText("Title"), { key: "=", ctrlKey: true })).toBe(true);
  fireEvent.doubleClick(screen.getByRole("heading"));
  expect(stands(dialog)).toEqual(opened);
  cleanup();

  render(
    <Modal title="Outer" onClose={() => {}}>
      <Report />
    </Modal>,
  );
  fireEvent.keyDown(screen.getByLabelText("Title"), { key: "=", ctrlKey: true });
  fireEvent.wheel(screen.getByLabelText("Title"), { deltaY: -100, ctrlKey: true });
  expect([stands(theDialog()).zoom, stands(theDialog("Outer")).zoom]).toEqual(["1.2", ""]);
});

it("each kind of window opens as it was left, after a reload too; one without a name of its own forgets", () => {
  const frames: [string, (key?: string) => React.ReactElement][] = [
    ["Modal", (key) => <Report data-testid={undefined} frameKey={key} />],
    ["OverlayDialog", (key) => <OverlayDialog title="Report a bug" frameKey={key} onClose={() => {}}><input aria-label="Title" /></OverlayDialog>],
    ["FramedDialog", (key) => <FramedDialog role="dialog" aria-label="Report a bug" title="Report a bug" size="l" frameKey={key!} footerNote="note"><input aria-label="Title" /></FramedDialog>],
  ];
  for (const [name, ui] of frames) {
    const left = { width: 700, maximised: true, zoom: 110 };
    let { unmount } = render(ui("reports"));
    boxed(theDialog());
    fireEvent.pointerDown(grip(theDialog(), "e"), { clientX: 700, clientY: 300 });
    fireEvent.pointerUp(grip(theDialog(), "e"), { clientX: 750, clientY: 300 });
    fireEvent.keyDown(screen.getByLabelText("Title"), { key: "=", ctrlKey: true });
    fireEvent.doubleClick(screen.getByRole("heading"));
    unmount();
    expect([name, stored("reports")]).toEqual([name, left]);

    // A reload: only what the browser stored is left.
    resetModalFrameMemory();
    const view = render(ui("reports"));
    expect([name, stands(theDialog())]).toEqual([name, { ...opened, zoom: "1.1", expanded: true }]);
    expect([name, ...[...theDialog().classList].filter((c) => c.startsWith("d-"))]).toEqual([name, "d-dlg", "d-dlg--l", "d-framed", "d-framed--l", "d-framed--max"]);
    fireEvent.click(screen.getByTestId("modal-expand"));
    expect(theDialog().style.width).toBe("700px");
    // Its kind changes while it is open: the other one's memory, then its own again.
    view.rerender(ui("changelog"));
    expect([name, stands(theDialog())]).toEqual([name, opened]);
    view.rerender(ui("reports"));
    expect(stands(theDialog())).toEqual({ ...opened, width: "700px", zoom: "1.1" });
    view.unmount();
    localStorage.clear();
    resetModalFrameMemory();

    ({ unmount } = render(ui()));
    fireEvent.click(screen.getByTestId("modal-zoom-in"));
    expect([name, localStorage.length]).toEqual([name, 0]);
    unmount();
  }
  // Both sides, to the pixel.
  writeModalFrame("logs", { maximised: false, zoom: 100, width: 700.4, height: 500.6 });
  resetModalFrameMemory();
  expect(readModalFrame("logs", { width: 1600, height: 1000 })).toEqual({ maximised: false, zoom: 100, width: 700, height: 501 });
  localStorage.clear();
  // By default a window is named by its test id; `frameKey` wins over it.
  for (const [props, key] of [[{}, "bug-report"], [{ frameKey: "bugs" }, "bugs"]] as const) {
    const { unmount } = render(<Report {...props} />);
    fireEvent.click(screen.getByTestId("modal-zoom-in"));
    expect(Object.keys(localStorage)).toEqual([`pdo.modal.${key}`]);
    unmount();
    localStorage.clear();
  }
});

it("reads back only what a window can wear: a broken memory, one too large or too small, a browser that stores nothing", () => {
  const page = { width: 1600, height: 1000 };
  const usual: ModalFrameState = { maximised: false, zoom: 100 };
  table<[raw: string | null, viewport?: { width: number; height: number }], ModalFrameState>(
    {
      "nothing yet": [[null], usual],
      "not JSON": [["{oops"], usual],
      "not a memory": [["42"], usual],
      "of the wrong types": [['{"width":"wide","height":-4,"zoom":"big","maximised":"yes"}'], usual],
      "as it was left": [['{"width":900,"height":600,"zoom":150,"maximised":true}'], { width: 900, height: 600, zoom: 150, maximised: true }],
      "larger than the page": [['{"width":2400,"height":1400}', { width: 1000, height: 700 }], { ...usual, width: 968, height: 636 }],
      "smaller than a window": [['{"width":10,"height":10}'], { ...usual, width: 280, height: 160 }],
      "zoomed too far": [['{"zoom":400}'], { ...usual, zoom: 200 }],
      "not enough": [['{"zoom":10}'], { ...usual, zoom: 50 }],
    },
    ([raw, viewport = page]) => {
      if (raw === null) localStorage.clear();
      else localStorage.setItem("pdo.modal.k", raw);
      return readModalFrame("k", viewport);
    },
  );
  expect([readModalFrame(undefined, page), readModalFrame("other", page)]).toEqual([usual, usual]);
  localStorage.clear();
  // A window opens inside its page, whatever screen it was left on.
  localStorage.setItem("pdo.modal.bug-report", '{"width":3000,"height":2000}');
  render(<Report />);
  expect(stands(theDialog())).toEqual({ ...opened, width: "992px", height: "704px" });
  cleanup();
  localStorage.clear();
  resetModalFrameMemory();

  // The browser refuses: the window still zooms, and remembers until the page goes.
  const refuse = () => {
    throw new Error("denied");
  };
  vi.spyOn(Storage.prototype, "getItem").mockImplementation(refuse);
  vi.spyOn(Storage.prototype, "setItem").mockImplementation(refuse);
  const { unmount } = render(<Report />);
  fireEvent.click(screen.getByTestId("modal-zoom-in"));
  unmount();
  render(<Report />);
  expect(stands(theDialog())).toEqual({ ...opened, zoom: "1.1" });
  writeModalFrame("none", { maximised: false, zoom: 130 }, undefined);
  expect(readModalFrame("none", page, undefined).zoom).toBe(130);
});

it("a drawn dialog on the frame: its title, its foot, its cross only when it can close, and its box for its caller", () => {
  const closed = vi.fn();
  const boxRef = { current: null as HTMLDivElement | null };
  const dialog = (more: Partial<React.ComponentProps<typeof FramedDialog>>) => (
    <FramedDialog size="s" frameKey="reading" role="dialog" aria-label="Reading" title={<i>Reading</i>} titleText="Reading" boxRef={boxRef} {...more}>
      <p>Body</p>
    </FramedDialog>
  );
  const { rerender } = render(dialog({ onClose: closed, closeLabel: "Close import", footerNote: "note", actions: <button type="button">OK</button>, overlay: <b>Drop it here</b> }));
  const box = theDialog("Reading");
  expect(box.firstElementChild!.textContent).toBe("Drop it here");
  expect(boxRef.current).toBe(box);
  expect([...box.classList].filter((c) => c.startsWith("d-"))).toEqual(["d-dlg", "d-dlg--s", "d-framed", "d-framed--s"]);
  expect([box.querySelector(":scope > .d-frame > .d-frame__head > .d-frame__title")!.getAttribute("title"), box.querySelector(":scope > .d-frame > .d-frame__foot")!.textContent]).toEqual(["Reading", "noteOK"]);
  const cross = () => screen.queryByRole("button", { name: "Close import" });
  fireEvent.click(cross()!);
  rerender(dialog({ onClose: closed, closeLabel: "Close import", closeDisabledReason: "Wait" }));
  expect(box.querySelector("footer")).toBeNull();
  fireEvent.click(cross()!);
  expect(closed).toHaveBeenCalledOnce();
  rerender(dialog({ closeLabel: "Close import" }));
  expect(cross()).toBeNull();
  // The controls come before the cross, on every window of the frame.
  cleanup();
  render(<Report />);
  expect(within(theDialog()).getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["Zoom out", "Modal zoom 100%, reset to 100%", "Zoom in", "Expand", "Close"]);
  // The widths it opens at are the stylesheet's.
  const css = readFileSync(join(import.meta.dirname, "kit.css"), "utf8");
  const width = (size: string) => new RegExp(`\\.d-dlg--${size},\\s*\\.d-framed--${size} \\{\\s*width: ([^;]+);`).exec(css)?.[1];
  expect(["s", "m", "l"].map(width)).toEqual(["380px", "500px", "min(1280px, calc(85vw / var(--app-zoom, 1)))"]);
  expect(css).toMatch(/max-height: min\(calc\(90dvh \/ var\(--app-zoom, 1\)\)/);
});
