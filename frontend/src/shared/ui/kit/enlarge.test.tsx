// CORE-428: the kit's dialogs enlarge, by their Expand button and by the
// Agrandir shortcut; a confirmation does not, and hides what is under it.
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { installAgrandirShortcut } from "../../lib/agrandirShortcut";
import { foreground } from "../../lib/foreground";
import { ConfirmDialog, Modal } from "./Modal";
import OverlayDialog from "../OverlayDialog";

const AGRANDIR = { key: "Enter", ctrlKey: true, shiftKey: true };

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

/** Press the chord where the focus is, and say whether the app took it. */
function press(target: Element = document.activeElement ?? document.body) {
  return !fireEvent.keyDown(target, AGRANDIR);
}

const dialogOf = (testId: string) => screen.getByTestId(testId);
const isEnlarged = (testId: string) => dialogOf(testId).classList.contains("d-dlg--enlarged");

type Kit = [string, (props: { onClose?: () => void; onSubmit?: () => void }) => ReactElement];
const KIT: Kit[] = [
  [
    "Modal",
    ({ onClose = () => {}, onSubmit }) => (
      <Modal title="Report a bug" onClose={onClose} onSubmit={onSubmit} data-testid="dlg" actions={<button>Send</button>}>
        <textarea aria-label="details" />
      </Modal>
    ),
  ],
  [
    "OverlayDialog",
    ({ onClose = () => {}, onSubmit }) => (
      <OverlayDialog title="New Run" onClose={onClose} onSubmit={onSubmit} testId="dlg" actions={<button>Launch</button>}>
        <textarea aria-label="details" />
      </OverlayDialog>
    ),
  ],
];

describe.each(KIT)("%s enlarges (CORE-428)", (_name, Dialog) => {
  it("has an Expand button before Close, the shortcut ending its tooltip", async () => {
    const user = userEvent.setup();
    render(<Dialog />);
    const head = dialogOf("dlg").querySelector(".d-frame__head")!;
    const buttons = [...head.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"));
    expect(buttons.slice(-2)).toEqual(["Expand", "Close"]);
    await user.hover(screen.getByTestId("dialog-enlarge"));
    expect((await screen.findByRole("tooltip")).textContent).toBe("Expand (Ctrl+Shift+Enter)");
  });

  it("toggles by its button: Expand, then Collapse", async () => {
    const user = userEvent.setup();
    render(<Dialog />);
    expect(isEnlarged("dlg")).toBe(false);
    await user.click(screen.getByRole("button", { name: "Expand" }));
    expect(isEnlarged("dlg")).toBe(true);
    await user.click(screen.getByRole("button", { name: "Collapse" }));
    expect(isEnlarged("dlg")).toBe(false);
  });

  it("toggles by the shortcut, a text field focused, the terminal under it untouched", () => {
    render(<Dialog />);
    const field = screen.getByLabelText("details");
    field.focus();
    expect(press(field)).toBe(true);
    expect(isEnlarged("dlg")).toBe(true);
    expect(screen.getByRole("button", { name: "Collapse" })).toBeTruthy();
    press(field);
    expect(isEnlarged("dlg")).toBe(false);
    expect(terminal).not.toHaveBeenCalled();
  });

  it("keeps Escape and Ctrl+Enter while enlarged", () => {
    const onClose = vi.fn();
    const onSubmit = vi.fn();
    render(<Dialog onClose={onClose} onSubmit={onSubmit} />);
    const field = screen.getByLabelText("details");
    press(field);
    expect(isEnlarged("dlg")).toBe(true);
    fireEvent.keyDown(field, { key: "Enter", ctrlKey: true });
    expect(onSubmit).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(field, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("is not remembered: it opens again at its size", () => {
    const { unmount } = render(<Dialog />);
    press();
    expect(isEnlarged("dlg")).toBe(true);
    unmount();
    render(<Dialog />);
    expect(isEnlarged("dlg")).toBe(false);
  });
});

describe("the backdrop of an enlarged dialog (CORE-428)", () => {
  it("still closes an OverlayDialog", () => {
    const onClose = vi.fn();
    render(
      <OverlayDialog title="New Run" onClose={onClose} testId="dlg">
        body
      </OverlayDialog>,
    );
    press();
    expect(isEnlarged("dlg")).toBe(true);
    fireEvent.mouseDown(dialogOf("dlg").parentElement!);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("still closes a Modal", () => {
    const onClose = vi.fn();
    render(
      <Modal title="Edit Project" onClose={onClose} data-testid="dlg">
        body
      </Modal>,
    );
    press();
    const dialog = dialogOf("dlg");
    fireEvent.pointerDown(dialog);
    fireEvent.pointerUp(dialog);
    fireEvent.click(dialog);
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("two dialogs stacked (CORE-428)", () => {
  it("only the highest toggles", () => {
    render(
      <>
        <OverlayDialog title="New Run" onClose={() => {}} testId="below">
          body
        </OverlayDialog>
        <Modal title="Agent profile" onClose={() => {}} data-testid="above">
          body
        </Modal>
      </>,
    );
    press();
    expect(isEnlarged("above")).toBe(true);
    expect(isEnlarged("below")).toBe(false);
  });

  it("gives the shortcut back to the one below once the highest closes", () => {
    const { rerender } = render(
      <>
        <OverlayDialog title="New Run" onClose={() => {}} testId="below">
          body
        </OverlayDialog>
        <Modal title="Agent profile" onClose={() => {}} data-testid="above">
          body
        </Modal>
      </>,
    );
    rerender(
      <OverlayDialog title="New Run" onClose={() => {}} testId="below">
        body
      </OverlayDialog>,
    );
    press();
    expect(isEnlarged("below")).toBe(true);
  });
});

describe("a confirmation (CORE-428)", () => {
  it("has no Expand button, and the shortcut does nothing: the terminal under it stays", () => {
    render(
      <ConfirmDialog title="Archive run?" actionLabel="Archive" onConfirm={() => {}} onClose={() => {}} data-testid="confirm" />,
    );
    expect(screen.queryByTestId("dialog-enlarge")).toBeNull();
    // Left to the browser: nothing to aim at.
    expect(press()).toBe(false);
    expect(dialogOf("confirm").classList.contains("d-dlg--enlarged")).toBe(false);
    expect(terminal).not.toHaveBeenCalled();
  });

  it("over a dialog, hides it from the shortcut", () => {
    render(
      <>
        <Modal title="Report a bug" onClose={() => {}} data-testid="dlg">
          body
        </Modal>
        <ConfirmDialog title="Discard the report?" actionLabel="Discard" onConfirm={() => {}} onClose={() => {}} />
      </>,
    );
    act(() => {
      press();
    });
    expect(isEnlarged("dlg")).toBe(false);
  });

  it("a Modal told not to enlarge is a screen too", () => {
    render(
      <Modal title="Secret" onClose={() => {}} enlargeable={false} data-testid="dlg">
        body
      </Modal>,
    );
    expect(screen.queryByTestId("dialog-enlarge")).toBeNull();
    expect(press()).toBe(false);
    expect(terminal).not.toHaveBeenCalled();
  });
});
