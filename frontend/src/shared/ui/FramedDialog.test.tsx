/**
 * FramedDialog: a core dialog's box on the cadre de modale (CORE-419). The
 * caller keeps its backdrop, Escape and focus; the box brings the gestures and
 * the memory per kind of modal.
 */
import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import FramedDialog from "./FramedDialog";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../../test/modalFrame";

forgetModalFrames();

function box(props: Partial<React.ComponentProps<typeof FramedDialog>> = {}) {
  return render(
    <FramedDialog size="l" frameKey="reading" role="dialog" aria-label="Reading" title="Reading" {...props}>
      <p>Body</p>
    </FramedDialog>,
  );
}

describe("FramedDialog", () => {
  it("draws the kit's modal and wears the frame at its opening size", () => {
    box({ footerNote: "note", actions: <button type="button">OK</button> });
    const dialog = screen.getByRole("dialog", { name: "Reading" });
    expect(dialog).toHaveClass("d-dlg", "d-dlg--l");
    expectModalFrame(dialog, "l");
    expect(dialog.querySelector(".d-frame__head .d-frame__title")).toHaveTextContent("Reading");
    expect(dialog.querySelector(".d-frame__foot")).toHaveTextContent("note");
  });

  it("keeps the compact width of a confirmation, with the % chip for its zoom", () => {
    box({ size: "s", frameKey: "confirm" });
    const dialog = screen.getByRole("dialog");
    expectModalFrame(dialog, "s");
    expect(dialog.style.width).toBe("");
    expect(within(dialog).getByTestId("modal-zoom")).toHaveAttribute("aria-haspopup", "dialog");
  });

  it("closes from its ✕ only when the caller hands a close, greyed while it says why not", () => {
    const close = vi.fn();
    const { rerender } = box({ onClose: close, closeLabel: "Close import" });
    fireEvent.click(screen.getByRole("button", { name: "Close import" }));
    expect(close).toHaveBeenCalledTimes(1);
    rerender(
      <FramedDialog size="l" frameKey="reading" title="Reading" onClose={close} closeLabel="Close import" closeDisabledReason="Wait">
        <p>Body</p>
      </FramedDialog>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Close import" }));
    expect(close).toHaveBeenCalledTimes(1);
    rerender(
      <FramedDialog size="l" frameKey="reading" title="Reading">
        <p>Body</p>
      </FramedDialog>,
    );
    expect(screen.queryByRole("button", { name: "Close import" })).not.toBeInTheDocument();
  });

  it("zooms its body only, and remembers each kind of modal on its own", () => {
    const { unmount } = box({ frameKey: "agent-profile" });
    const dialog = screen.getByRole("dialog");
    fireEvent.keyDown(within(dialog).getByText("Body"), { key: "=", ctrlKey: true });
    expect(dialog.querySelector<HTMLElement>(".d-frame__body")!.style.getPropertyValue("zoom")).toBe("1.1");
    expect(dialog.querySelector<HTMLElement>(".d-frame__head")!.style.getPropertyValue("zoom")).toBe("");
    expectRememberedAs(dialog, "agent-profile");
    unmount();

    box({ frameKey: "import-skills" });
    const other = screen.getByRole("dialog");
    expect(other).not.toHaveAttribute("data-maximised");
    expect(other.querySelector<HTMLElement>(".d-frame__body")!.style.getPropertyValue("zoom")).toBe("");
  });

  it("reopens a kind of modal as it was left: agrandie, at its zoom", () => {
    const { unmount } = box({ frameKey: "agent-profile" });
    let dialog = screen.getByRole("dialog");
    fireEvent.click(within(dialog).getByTestId("modal-expand"));
    fireEvent.keyDown(within(dialog).getByText("Body"), { key: "=", ctrlKey: true });
    unmount();
    box({ frameKey: "agent-profile" });
    dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAttribute("data-maximised");
    expect(dialog.querySelector<HTMLElement>(".d-frame__body")!.style.getPropertyValue("zoom")).toBe("1.1");
  });

  it("uses the caller's ref for its gestures", () => {
    const ref = { current: null as HTMLDivElement | null };
    box({ boxRef: ref });
    expect(ref.current).toBe(screen.getByRole("dialog"));
  });
});
