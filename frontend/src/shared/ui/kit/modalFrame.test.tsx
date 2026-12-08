/**
 * The cadre de modale (CORE-273) on the kit's Modal: resize, Expand, Zoom de
 * modale, their shortcuts, and the memory per kind of modal.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { clickBackdrop } from "../../../test/clickBackdrop";
import { Select } from "./Select";
import { ConfirmDialog, Modal } from "./Modal";
import { MODAL_FRAME_STORAGE_PREFIX, resetModalFrameMemory } from "./modalFrameMemory";

afterEach(() => {
  localStorage.clear();
  resetModalFrameMemory();
});

function open(props: Partial<React.ComponentProps<typeof Modal>> = {}) {
  const close = vi.fn();
  const view = render(
    <Modal title="Report a bug" size="l" data-testid="bug-report" onClose={close} {...props}>
      <input aria-label="Title" />
    </Modal>,
  );
  const dialog = screen.getByRole("dialog", { name: "Report a bug" });
  return { ...view, close, dialog };
}

const body = (dialog: HTMLElement) => dialog.querySelector<HTMLElement>(".d-frame__body")!;
const zoomOf = (dialog: HTMLElement) => body(dialog).style.getPropertyValue("zoom") || "1";
const grip = (dialog: HTMLElement, g: string) => dialog.querySelector<HTMLElement>(`[data-grip="${g}"]`)!;

/** The modal's box, as the engine would measure it. */
function measured(dialog: HTMLElement, width: number, height: number) {
  dialog.getBoundingClientRect = () => ({ x: 100, y: 100, left: 100, top: 100, width, height, right: 100 + width, bottom: 100 + height, toJSON: () => ({}) });
}

describe("the cadre de modale on the kit's Modal", () => {
  it("opens at its size's width: l the reading width, s and m their compact ones", () => {
    const { dialog, unmount } = open();
    expect(dialog).toHaveClass("d-dlg--l", "d-framed");
    expect(dialog.style.width).toBe("");
    unmount();
    const css = readFileSync(join(import.meta.dirname, "kit.css"), "utf8");
    expect(css).toMatch(/\.d-dlg--l,\s*\.d-framed--l \{\s*width: min\(1280px, calc\(85vw \/ var\(--app-zoom, 1\)\)\);/);
    expect(css).toMatch(/\.d-dlg--s,\s*\.d-framed--s \{\s*width: 380px;/);
    expect(css).toMatch(/\.d-dlg--m,\s*\.d-framed--m \{\s*width: 500px;/);
    expect(css).toMatch(/max-height: min\(calc\(90dvh \/ var\(--app-zoom, 1\)\)/);
  });

  it("resizes centred from an edge: twice the pointer's way, within the window and above a minimum", () => {
    const { dialog } = open();
    measured(dialog, 600, 400);
    fireEvent.pointerDown(grip(dialog, "e"), { clientX: 700, clientY: 300 });
    fireEvent.pointerMove(grip(dialog, "e"), { clientX: 750, clientY: 300 });
    expect(dialog.style.width).toBe("700px");
    expect(screen.getByTestId("modal-size")).toHaveTextContent("700 × 400");
    expect(document.documentElement).toHaveAttribute("data-d-resizing");
    fireEvent.pointerUp(grip(dialog, "e"), { clientX: 750, clientY: 300 });
    expect(dialog.style.width).toBe("700px");
    expect(dialog.style.height).toBe("");
    expect(screen.queryByTestId("modal-size")).toBeNull();
    expect(document.documentElement).not.toHaveAttribute("data-d-resizing");

    // Way past the window (1024 × 768 in the tests): window minus the margin.
    fireEvent.pointerDown(grip(dialog, "se"), { clientX: 800, clientY: 500 });
    fireEvent.pointerUp(grip(dialog, "se"), { clientX: 2000, clientY: 2000 });
    expect(dialog.style.width).toBe("992px");
    expect(dialog.style.height).toBe("704px");
    // Way under the minimum, from the left edge.
    fireEvent.pointerDown(grip(dialog, "w"), { clientX: 100, clientY: 300 });
    fireEvent.pointerUp(grip(dialog, "w"), { clientX: 900, clientY: 300 });
    expect(dialog.style.width).toBe("280px");
  });

  it("lets go of the page and keeps the size before the gesture when the pointer is lost", () => {
    const { dialog } = open();
    measured(dialog, 600, 400);
    fireEvent.pointerDown(grip(dialog, "e"), { clientX: 700, clientY: 300 });
    fireEvent.pointerMove(grip(dialog, "e"), { clientX: 750, clientY: 300 });
    expect(dialog.style.width).toBe("700px");
    fireEvent.lostPointerCapture(grip(dialog, "e"));
    expect(dialog.style.width).toBe("");
    expect(document.documentElement).not.toHaveAttribute("data-d-resizing");
  });

  it("leaves the shortcuts of a framed dialog nested in its body to that dialog", () => {
    render(
      <Modal title="Outer" size="l" onClose={() => {}}>
        <Modal title="Inner" size="s" onClose={() => {}}>
          <input aria-label="Inner field" />
        </Modal>
      </Modal>,
    );
    const outer = screen.getByRole("dialog", { name: "Outer" });
    const inner = screen.getByRole("dialog", { name: "Inner" });
    fireEvent.keyDown(within(inner).getByRole("textbox"), { key: "=", ctrlKey: true });
    expect(zoomOf(inner)).toBe("1.1");
    expect(zoomOf(outer)).toBe("1");
  });

  it("gives back the opening size on a double-click on a grip", () => {
    const { dialog } = open();
    measured(dialog, 600, 400);
    fireEvent.pointerDown(grip(dialog, "s"), { clientX: 400, clientY: 500 });
    fireEvent.pointerUp(grip(dialog, "s"), { clientX: 400, clientY: 550 });
    expect(dialog.style.height).toBe("500px");
    fireEvent.doubleClick(grip(dialog, "s"));
    expect(dialog.style.height).toBe("");
    expect(dialog.style.width).toBe("");
  });

  it("does not close on a resize released over the backdrop; Escape, ✕ and the backdrop still close", async () => {
    const user = userEvent.setup();
    const { dialog, close } = open();
    measured(dialog, 600, 400);
    fireEvent.pointerDown(grip(dialog, "e"), { clientX: 700, clientY: 300 });
    fireEvent.pointerUp(dialog, { clientX: 900, clientY: 300 });
    fireEvent.click(dialog);
    expect(close).not.toHaveBeenCalled();
    clickBackdrop(dialog);
    expect(close).toHaveBeenCalledTimes(1);
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    expect(close).toHaveBeenCalledTimes(2);
    fireEvent.keyDown(within(dialog).getByRole("textbox"), { key: "Escape" });
    expect(close).toHaveBeenCalledTimes(3);
  });

  it("expands by its button and comes back by a double-click on the title bar, its grips hidden meanwhile", async () => {
    const user = userEvent.setup();
    const { dialog } = open();
    measured(dialog, 600, 400);
    fireEvent.pointerDown(grip(dialog, "e"), { clientX: 700, clientY: 300 });
    fireEvent.pointerUp(grip(dialog, "e"), { clientX: 720, clientY: 300 });
    const expand = screen.getByTestId("modal-expand");
    expect(expand).toHaveAttribute("aria-pressed", "false");
    await user.click(expand);
    expect(expand).toHaveAttribute("aria-pressed", "true");
    expect(dialog).toHaveClass("d-framed--max");
    expect(dialog.style.width).toBe("");
    expect(dialog.querySelector("[data-grip]")).toBeNull();
    // A double-click on a button of the bar is the button's.
    fireEvent.doubleClick(within(dialog).getByRole("button", { name: "Close" }));
    expect(dialog).toHaveClass("d-framed--max");
    fireEvent.doubleClick(screen.getByRole("heading", { name: "Report a bug" }));
    expect(dialog).not.toHaveClass("d-framed--max");
    expect(dialog.style.width).toBe("640px");
    expect(expand).toHaveAttribute("aria-pressed", "false");
  });

  it("zooms the body by − and +, shows the percentage, resets on a click on it, within 50–200 %", async () => {
    const user = userEvent.setup();
    const { dialog } = open();
    const reset = screen.getByTestId("modal-zoom-reset");
    expect(reset).toHaveTextContent("100%");
    expect(reset).toHaveAttribute("data-off");
    for (let i = 0; i < 5; i++) await user.click(screen.getByTestId("modal-zoom-in"));
    expect(reset).toHaveTextContent("150%");
    expect(reset).not.toHaveAttribute("data-off");
    expect(zoomOf(dialog)).toBe("1.5");
    // Head and foot keep their size: only the body zooms.
    expect(dialog.querySelector<HTMLElement>(".d-frame__head")!.style.getPropertyValue("zoom")).toBe("");
    await user.click(reset);
    expect(reset).toHaveTextContent("100%");
    expect(zoomOf(dialog)).toBe("1");
    for (let i = 0; i < 8; i++) await user.click(screen.getByTestId("modal-zoom-out"));
    expect(reset).toHaveTextContent("50%");
    expect(screen.getByTestId("modal-zoom-out")).toBeDisabled();
  });

  it("takes Ctrl+= / − / 0 inside the modal only, and leaves them to the browser elsewhere", () => {
    const { dialog } = open();
    const field = within(dialog).getByRole("textbox");
    expect(fireEvent.keyDown(field, { key: "=", ctrlKey: true })).toBe(false);
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("110%");
    fireEvent.keyDown(field, { key: "-", ctrlKey: true });
    fireEvent.keyDown(field, { key: "-", ctrlKey: true });
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("90%");
    fireEvent.keyDown(field, { key: "0", ctrlKey: true });
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("100%");
    // Outside the modal: not taken.
    expect(fireEvent.keyDown(document.body, { key: "=", ctrlKey: true })).toBe(true);
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("100%");
    // Without Ctrl: typing.
    expect(fireEvent.keyDown(field, { key: "=" })).toBe(true);
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("100%");
  });

  it("zooms on Ctrl+wheel over the modal, not over its backdrop", () => {
    const { dialog } = open();
    measured(dialog, 600, 400);
    expect(fireEvent.wheel(within(dialog).getByRole("textbox"), { deltaY: -100, ctrlKey: true })).toBe(false);
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("110%");
    fireEvent.wheel(body(dialog), { deltaY: 100, ctrlKey: true });
    fireEvent.wheel(body(dialog), { deltaY: 100, ctrlKey: true });
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("90%");
    // The backdrop (the dialog element, outside its box).
    expect(fireEvent.wheel(dialog, { deltaY: -100, ctrlKey: true, clientX: 10, clientY: 10 })).toBe(true);
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("90%");
    // A wheel without Ctrl scrolls.
    expect(fireEvent.wheel(body(dialog), { deltaY: -100 })).toBe(true);
  });

  it("reopens as it was left for the same key, even after a reload, and at the defaults for another", async () => {
    const user = userEvent.setup();
    const first = open();
    measured(first.dialog, 600, 400);
    fireEvent.pointerDown(grip(first.dialog, "e"), { clientX: 700, clientY: 300 });
    fireEvent.pointerUp(grip(first.dialog, "e"), { clientX: 750, clientY: 300 });
    await user.click(screen.getByTestId("modal-zoom-in"));
    await user.click(screen.getByTestId("modal-expand"));
    first.unmount();

    const again = open();
    expect(again.dialog).toHaveClass("d-framed--max");
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("110%");
    await user.click(screen.getByTestId("modal-expand"));
    expect(again.dialog.style.width).toBe("700px");
    again.unmount();

    // A reload: only the browser's store is left.
    resetModalFrameMemory();
    expect(JSON.parse(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}bug-report`)!)).toEqual({ width: 700, maximised: false, zoom: 110 });
    const reloaded = open();
    expect(reloaded.dialog.style.width).toBe("700px");
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("110%");
    reloaded.unmount();

    const other = open({ "data-testid": "delete-pipeline" });
    expect(other.dialog.style.width).toBe("");
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("100%");
  });

  it("brings a remembered size larger than the window back inside it", () => {
    localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}bug-report`, JSON.stringify({ width: 3000, height: 2000, maximised: false, zoom: 100 }));
    const { dialog } = open();
    expect(dialog.style.width).toBe("992px");
    expect(dialog.style.height).toBe("704px");
  });

  it("opens at the defaults on a corrupt or refused store, without an error", () => {
    localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}bug-report`, "{oops");
    const { dialog, unmount } = open();
    expect(dialog.style.width).toBe("");
    unmount();
    const get = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    const set = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    try {
      const again = open();
      fireEvent.keyDown(within(again.dialog).getByRole("textbox"), { key: "=", ctrlKey: true });
      expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("110%");
    } finally {
      get.mockRestore();
      set.mockRestore();
    }
  });

  it("is not remembered without a key, the frameKey wins over the test id", async () => {
    const user = userEvent.setup();
    const bare = open({ "data-testid": undefined });
    await user.click(screen.getByTestId("modal-zoom-in"));
    bare.unmount();
    expect(localStorage.length).toBe(0);
    const keyed = open({ frameKey: "bugs" });
    await user.click(screen.getByTestId("modal-zoom-in"));
    keyed.unmount();
    expect(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}bugs`)).not.toBeNull();
    expect(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}bug-report`)).toBeNull();
  });

  it("reads the memory of the new kind when its key changes while open", async () => {
    const user = userEvent.setup();
    const close = () => {};
    const { rerender } = render(
      <Modal title="Artifact" size="l" frameKey="a" onClose={close}>
        x
      </Modal>,
    );
    await user.click(screen.getByTestId("modal-zoom-in"));
    rerender(
      <Modal title="Artifact" size="l" frameKey="b" onClose={close}>
        x
      </Modal>,
    );
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("100%");
    rerender(
      <Modal title="Artifact" size="l" frameKey="a" onClose={close}>
        x
      </Modal>,
    );
    expect(screen.getByTestId("modal-zoom-reset")).toHaveTextContent("110%");
  });

  it("has no grip, no control and no zoom with its gestures off", () => {
    const { dialog } = open({ gestures: false });
    expect(dialog.querySelector("[data-grip]")).toBeNull();
    expect(screen.queryByTestId("modal-expand")).toBeNull();
    expect(screen.queryByTestId("modal-zoom")).toBeNull();
    expect(fireEvent.keyDown(within(dialog).getByRole("textbox"), { key: "=", ctrlKey: true })).toBe(true);
    fireEvent.doubleClick(screen.getByRole("heading", { name: "Report a bug" }));
    expect(dialog).not.toHaveClass("d-framed--max");
    expect(zoomOf(dialog)).toBe("1");
  });

  it("a compact modal shows the % alone, which opens the Modal zoom popover", async () => {
    const user = userEvent.setup();
    render(<ConfirmDialog title="Delete pipeline grill?" actionLabel="Delete" onConfirm={() => {}} onClose={() => {}} data-testid="delete-pipeline" />);
    const dialog = screen.getByRole("dialog", { name: "Delete pipeline grill?" });
    expect(screen.queryByTestId("modal-zoom-in")).toBeNull();
    expect(screen.getByTestId("modal-expand")).toBeInTheDocument();
    const chip = screen.getByRole("button", { name: "Modal zoom 100%" });
    await user.click(chip);
    const panel = await screen.findByRole("dialog", { name: "Modal zoom" });
    expect(panel).toHaveTextContent("this kind of modal, this browser");
    await user.click(within(panel).getByRole("radio", { name: "150%" }));
    expect(chip).toHaveTextContent("150%");
    expect(zoomOf(dialog)).toBe("1.5");
    await user.click(within(panel).getByTestId("modal-zoom-in"));
    // 160 is between two presets: it gets a segment of its own.
    expect(within(panel).getByRole("radio", { name: "160%" })).toHaveAttribute("aria-checked", "true");
  });

  it("opens the Modal zoom popover without the tooltip of the control it focuses", async () => {
    const user = userEvent.setup();
    render(<ConfirmDialog title="Delete pipeline grill?" actionLabel="Delete" onConfirm={() => {}} onClose={() => {}} data-testid="delete-pipeline" />);
    await user.click(screen.getByRole("button", { name: "Modal zoom 100%" }));
    const panel = await screen.findByRole("dialog", { name: "Modal zoom" });
    await waitFor(() => expect(within(panel).getByTestId("modal-zoom-out")).toHaveFocus());
    // Past the tooltip's delay: the focus the popover moved by code opens no bubble.
    await new Promise((r) => setTimeout(r, 400));
    expect(screen.queryByText(/^Zoom out/)).toBeNull();
  });

  it("opens a Select in a zoomed body into the dialog, outside the zoom", async () => {
    const user = userEvent.setup();
    render(
      <Modal title="Report a bug" size="l" data-testid="bug-report" onClose={() => {}}>
        <Select
          label="Send to"
          value="core"
          onChange={() => {}}
          options={[
            { value: "core", label: "PDO core" },
            { value: "pm", label: "Extension PM" },
          ]}
        />
      </Modal>,
    );
    const dialog = screen.getByRole("dialog", { name: "Report a bug" });
    fireEvent.keyDown(body(dialog), { key: "=", ctrlKey: true });
    fireEvent.keyDown(body(dialog), { key: "=", ctrlKey: true });
    expect(zoomOf(dialog)).toBe("1.2");
    await user.click(within(dialog).getByRole("button", { name: "Send to" }));
    const list = await screen.findByRole("listbox");
    expect(dialog).toContainElement(list);
    expect(body(dialog)).not.toContainElement(list);
  });
});
