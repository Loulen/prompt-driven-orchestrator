// CORE-544: the Agrandir shortcut drives the cadre de modale's Expand: one
// command per modal, the same state and memory as its button; a modal without
// gestures is a screen.
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { installAgrandirShortcut } from "../../lib/agrandirShortcut";
import { foreground } from "../../lib/foreground";
import { MODAL_FRAME_STORAGE_PREFIX } from "./modalFrameMemory";
import { ConfirmDialog, Modal } from "./Modal";
import OverlayDialog from "../OverlayDialog";
import { forgetModalFrames } from "../../../test/modalFrame";
import { pressAgrandir } from "../../../test/agrandir";

const remembered = (key: string) => JSON.parse(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}${key}`) ?? "null");

describe("the Agrandir shortcut on a framed modal", () => {
  forgetModalFrames();
  let terminal = vi.fn();
  let cleanup = () => {};
  beforeEach(() => {
    terminal = vi.fn();
    const off = foreground.register({ kind: "target", layer: "terminal", toggle: terminal });
    const uninstall = installAgrandirShortcut();
    cleanup = () => {
      uninstall();
      off();
    };
  });
  afterEach(() => cleanup());

  it("toggles the frame's Expand of a kit Modal, remembered as its button does, never the terminal under it", () => {
    render(
      <Modal title="Notes" frameKey="notes" onClose={() => {}}>
        <input aria-label="note" />
      </Modal>,
    );
    const expand = screen.getByTestId("modal-expand");
    expect(screen.getAllByRole("button", { name: "Expand" })).toHaveLength(1);
    // Even from a text field.
    expect(pressAgrandir(screen.getByLabelText("note"))).toBe(true);
    expect(expand).toHaveAttribute("aria-pressed", "true");
    expect(remembered("notes")).toMatchObject({ maximised: true });
    // The button and the shortcut share one state.
    fireEvent.click(expand);
    expect(expand).toHaveAttribute("aria-pressed", "false");
    pressAgrandir();
    expect(expand).toHaveAttribute("aria-pressed", "true");
    pressAgrandir();
    expect(expand).toHaveAttribute("aria-pressed", "false");
    expect(remembered("notes")).toMatchObject({ maximised: false });
    expect(terminal).not.toHaveBeenCalled();
  });

  it("toggles the Expand of an OverlayDialog (New Run) and of a confirmation", () => {
    const { unmount } = render(
      <OverlayDialog title="New Run" testId="new-run" onClose={() => {}}>
        body
      </OverlayDialog>,
    );
    pressAgrandir();
    expect(screen.getByTestId("modal-expand")).toHaveAttribute("aria-pressed", "true");
    unmount();
    render(<ConfirmDialog title="Archive?" actionLabel="Archive" onConfirm={() => {}} onClose={() => {}} />);
    pressAgrandir();
    expect(screen.getByTestId("modal-expand")).toHaveAttribute("aria-pressed", "true");
    expect(terminal).not.toHaveBeenCalled();
  });

  it("aims at the highest modal only", () => {
    render(
      <>
        <Modal title="Below" data-testid="below" onClose={() => {}}>
          below
        </Modal>
        <Modal title="Above" data-testid="above" onClose={() => {}}>
          above
        </Modal>
      </>,
    );
    pressAgrandir();
    const [below, above] = screen.getAllByTestId("modal-expand");
    expect(above).toHaveAttribute("aria-pressed", "true");
    expect(below).toHaveAttribute("aria-pressed", "false");
  });

  it("aims at a confirmation opened inside a modal in the same commit, not at the modal", () => {
    render(
      <Modal title="Outer" data-testid="outer" onClose={() => {}}>
        <ConfirmDialog title="Sure?" actionLabel="Yes" data-testid="inner" onConfirm={() => {}} onClose={() => {}} />
      </Modal>,
    );
    pressAgrandir();
    const outer = screen.getByTestId("outer");
    const inner = screen.getByTestId("inner");
    expect(inner.querySelector('[data-testid="modal-expand"]')).toHaveAttribute("aria-pressed", "true");
    expect(outer.querySelector(':scope > .d-frame [data-testid="modal-expand"]')).toHaveAttribute("aria-pressed", "false");
  });

  it("leaves a modal without gestures as a screen: nothing enlarges, the terminal under it neither", () => {
    render(
      <Modal title="Token created" gestures={false} dismissable={false} onClose={() => {}}>
        secret
      </Modal>,
    );
    expect(screen.queryByTestId("modal-expand")).toBeNull();
    expect(pressAgrandir()).toBe(false);
    expect(terminal).not.toHaveBeenCalled();
  });
});

describe("the frame's Expand button", () => {
  it("ends its tooltip with the Agrandir shortcut", async () => {
    const user = userEvent.setup();
    render(
      <Modal title="Notes" onClose={() => {}}>
        body
      </Modal>,
    );
    await user.hover(screen.getByTestId("modal-expand"));
    expect((await screen.findByRole("tooltip")).textContent).toContain("Expand (Ctrl+Shift+Enter)");
  });
});
