import { afterEach, beforeEach, describe, it, expect, vi } from "vitest";
import { createPortal } from "react-dom";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Plus } from "lucide-react";
import { IconButton } from "./kit";
import { useState } from "react";
import OverlayDialog from "./OverlayDialog";
import { MODAL_FRAME_STORAGE_PREFIX, resetModalFrameMemory } from "./kit/modalFrameMemory";

describe("OverlayDialog", () => {
  it("focuses the control marked data-autofocus", () => {
    render(
      <OverlayDialog title="New Run" onClose={vi.fn()}>
        <input aria-label="first" />
        <input aria-label="name" data-autofocus="" />
      </OverlayDialog>,
    );
    expect(screen.getByLabelText("name")).toHaveFocus();
  });

  it("falls back to the body's first control when the autofocus target is disabled", () => {
    render(
      <OverlayDialog title="New Run" onClose={vi.fn()}>
        <input aria-label="name" data-autofocus="" disabled />
        <input type="checkbox" aria-label="auto" />
      </OverlayDialog>,
    );
    expect(screen.getByLabelText("auto")).toHaveFocus();
  });

  it("hands the focus back to the opener on close", () => {
    const opener = document.createElement("button");
    document.body.appendChild(opener);
    opener.focus();
    const { unmount } = render(
      <OverlayDialog title="New Run" onClose={vi.fn()}>
        <input aria-label="name" data-autofocus="" />
      </OverlayDialog>,
    );
    expect(opener).not.toHaveFocus();
    unmount();
    expect(opener).toHaveFocus();
    opener.remove();
  });

  // The form renders its first state, then the opening intent swaps a section
  // (the Run name for a Trigger's) or disables the focused control: the focus
  // must not fall to the page, where Tab, Escape and Ctrl+Enter miss the dialog.
  /**
   * FP of CORE-227: after Launch closed New Run, a « New run » tooltip stood
   * over the Run row the tour had just lit. The focus handed back to the opener
   * is the dialog's doing, not a keyboard user's: it opens no tooltip.
   */
  it("hands the focus back without opening the opener's tooltip", async () => {
    function Host() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <IconButton icon={Plus} label="New run" onClick={() => setOpen(true)} />
          {open && (
            <OverlayDialog title="New Run" onClose={() => setOpen(false)}>
              <button type="button" onClick={() => setOpen(false)}>
                Run
              </button>
            </OverlayDialog>
          )}
        </>
      );
    }
    const user = userEvent.setup();
    render(<Host />);
    await user.click(screen.getByRole("button", { name: "New run" }));
    await user.click(screen.getByRole("button", { name: "Run" }));
    expect(screen.getByRole("button", { name: "New run" })).toHaveFocus();
    await act(() => new Promise((resolve) => setTimeout(resolve, 450)));
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("takes the focus back when the focused control goes away after the opening", async () => {
    let swap!: () => void;
    function Form() {
      const [mode, setMode] = useState<"run" | "trigger">("run");
      swap = () => setMode("trigger");
      return mode === "run" ? <input key="run" aria-label="run name" data-autofocus="" /> : <input key="trigger" aria-label="trigger name" data-autofocus="" />;
    }
    render(
      <OverlayDialog title="Edit Trigger" onClose={vi.fn()}>
        <Form />
      </OverlayDialog>,
    );
    expect(screen.getByLabelText("run name")).toHaveFocus();
    await act(async () => swap());
    expect(screen.getByLabelText("trigger name")).toHaveFocus();
  });

  it("takes the focus back when the focused control is disabled after the opening", async () => {
    let disable!: () => void;
    function Form() {
      const [auto, setAuto] = useState(false);
      disable = () => setAuto(true);
      return (
        <>
          <input aria-label="name" data-autofocus="" disabled={auto} />
          <input type="checkbox" aria-label="auto" />
        </>
      );
    }
    render(
      <OverlayDialog title="New Run" onClose={vi.fn()}>
        <Form />
      </OverlayDialog>,
    );
    expect(screen.getByLabelText("name")).toHaveFocus();
    await act(async () => disable());
    expect(screen.getByLabelText("auto")).toHaveFocus();
  });

  it("does not take back a focus that leaves a field, even when the form changes with it", async () => {
    function Form() {
      const [focused, setFocused] = useState(false);
      return (
        <>
          <input aria-label="name" data-autofocus="" />
          <input aria-label="repo" onFocus={() => setFocused(true)} onBlur={() => setFocused(false)} />
          {!focused && <span>short path</span>}
        </>
      );
    }
    render(
      <OverlayDialog title="New Run" onClose={vi.fn()}>
        <Form />
      </OverlayDialog>,
    );
    act(() => screen.getByLabelText("repo").focus());
    expect(screen.queryByText("short path")).toBeNull();
    await act(async () => screen.getByLabelText("repo").blur());
    expect(screen.getByText("short path")).toBeInTheDocument();
    expect(screen.getByLabelText("repo")).not.toHaveFocus();
    expect(screen.getByLabelText("name")).not.toHaveFocus();
  });

  it("leaves the focus where the user put it", async () => {
    let add!: () => void;
    function Form() {
      const [more, setMore] = useState(false);
      add = () => setMore(true);
      return (
        <>
          <input aria-label="name" data-autofocus="" />
          <input aria-label="other" />
          {more && <span>loaded</span>}
        </>
      );
    }
    render(
      <OverlayDialog title="New Run" onClose={vi.fn()}>
        <Form />
      </OverlayDialog>,
    );
    screen.getByLabelText("other").focus();
    await act(async () => add());
    expect(screen.getByLabelText("other")).toHaveFocus();
  });
});

/**
 * CORE-705: a menu or a panel opened from the form is drawn in the app's root,
 * outside the dialog's box. When it goes away with the focus in it, the focus
 * falls to the page, where Ctrl+Enter, Escape and Tab miss the dialog.
 */
describe("OverlayDialog when a layer closes with the focus in it", () => {
  let root: HTMLElement;
  beforeEach(() => {
    root = document.createElement("div");
    root.id = "root";
    document.body.appendChild(root);
  });
  afterEach(() => root.remove());

  type FormState = { layer: boolean; trigger: "button" | "text" | "gone"; hint: boolean };
  /** A form whose trigger has opened a layer, the focus in that layer. */
  const openLayer = () => {
    let set!: (next: Partial<FormState>) => void;
    function Form() {
      const [state, setState] = useState<FormState>({ layer: true, trigger: "button", hint: true });
      set = (next) => setState((s) => ({ ...s, ...next }));
      return (
        <>
          <input aria-label="name" data-autofocus="" />
          {state.trigger !== "gone" && <div tabIndex={state.trigger === "button" ? 0 : undefined}>trigger</div>}
          {state.hint && <span>inherits</span>}
          {state.layer && createPortal(<button type="button">row</button>, root)}
        </>
      );
    }
    const onSubmit = vi.fn();
    const onClose = vi.fn();
    render(
      <OverlayDialog title="New Run" onClose={onClose} onSubmit={onSubmit}>
        <Form />
      </OverlayDialog>,
      { container: root.appendChild(document.createElement("div")) },
    );
    act(() => screen.getByText("trigger").focus());
    act(() => screen.getByText("row").focus());
    return { onSubmit, onClose, set: (next: Partial<FormState>) => act(async () => set(next)) };
  };

  it("gives the focus back to the control the layer was opened from", async () => {
    const { set, onSubmit, onClose } = openLayer();
    await set({ layer: false });
    expect(screen.getByText("trigger")).toHaveFocus();
    fireEvent.keyDown(document.activeElement!, { key: "Enter", ctrlKey: true });
    expect(onSubmit).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("gives it back to that control when the pick also removes something from the form", async () => {
    const { set } = openLayer();
    await set({ layer: false, hint: false });
    expect(screen.getByText("trigger")).toHaveFocus();
  });

  it("falls back to the first control when that control is gone", async () => {
    const { set } = openLayer();
    await set({ layer: false, trigger: "gone" });
    expect(screen.getByLabelText("name")).toHaveFocus();
  });

  it("falls back to the first control when that control takes no focus any more", async () => {
    const { set } = openLayer();
    await set({ layer: false, trigger: "text" });
    expect(screen.getByLabelText("name")).toHaveFocus();
  });

  it("leaves alone a focus lost by a layer it does not own", async () => {
    openLayer();
    act(() => screen.getByText("trigger").focus());
    const foreign = root.appendChild(document.createElement("button"));
    act(() => foreign.focus());
    await act(async () => foreign.remove());
    expect(document.body).toHaveFocus();
  });
});

/** CORE-418: the overlay dialog (New Run) wears the cadre de modale. */
describe("OverlayDialog in the cadre de modale", () => {
  afterEach(() => {
    localStorage.clear();
    resetModalFrameMemory();
  });
  const body = (d: HTMLElement) => d.querySelector<HTMLElement>(".d-frame__body")!;
  const openIt = (onClose = vi.fn()) => {
    const view = render(
      <OverlayDialog title="New Run" testId="new-run-modal" onClose={onClose} footerNote="note">
        <input aria-label="name" data-autofocus="" />
      </OverlayDialog>,
    );
    return { ...view, dialog: screen.getByRole("dialog", { name: "New Run" }), onClose };
  };

  it("opens at the reading width with the grips, Zoom de modale and Expand before ✕", () => {
    const { dialog } = openIt();
    expect(dialog).toHaveClass("d-dlg--l", "d-framed", "d-framed--l");
    expect(dialog.querySelectorAll("[data-grip]")).toHaveLength(8);
    const expand = screen.getByTestId("modal-expand");
    expect(screen.getByTestId("modal-zoom")).toBeInTheDocument();
    const close = screen.getByRole("button", { name: "Close" });
    expect(expand.compareDocumentPosition(close) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("zooms the body only, and reopens at the zoom and agrandie left, under its own key", () => {
    const { dialog, unmount } = openIt();
    fireEvent.keyDown(screen.getByLabelText("name"), { key: "=", ctrlKey: true });
    expect(body(dialog).style.getPropertyValue("zoom")).toBe("1.1");
    expect(dialog.querySelector<HTMLElement>(".d-frame__head")!.style.getPropertyValue("zoom")).toBe("");
    fireEvent.doubleClick(dialog.querySelector(".d-frame__head")!);
    expect(dialog).toHaveAttribute("data-maximised");
    unmount();
    expect(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}new-run-modal`)).not.toBeNull();
    const again = openIt();
    expect(body(again.dialog).style.getPropertyValue("zoom")).toBe("1.1");
    expect(again.dialog).toHaveAttribute("data-maximised");
  });

  it("still closes on Escape and the backdrop, not on a resize released over it", () => {
    const { dialog, onClose } = openIt();
    const scrim = dialog.parentElement!;
    fireEvent.mouseDown(dialog.querySelector('[data-grip="e"]')!);
    fireEvent.mouseUp(scrim);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.mouseDown(scrim);
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(screen.getByLabelText("name"), { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(2);
  });
});
