/**
 * A dialog wears the cadre de modale (CORE-273): its grips, Expand and the
 * Zoom de modale, at its opening size; and its memory key.
 */
import { fireEvent, within } from "@testing-library/react";
import { afterEach, expect } from "vitest";
import { MODAL_FRAME_STORAGE_PREFIX, resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";

/** Each test opens its modals with nothing remembered. */
export function forgetModalFrames(): void {
  afterEach(() => {
    for (const key of Object.keys(localStorage)) if (key.startsWith(MODAL_FRAME_STORAGE_PREFIX)) localStorage.removeItem(key);
    resetModalFrameMemory();
  });
}

/** The dialog carries the frame: eight grips, Expand, the zoom control, at its opening size. */
export function expectModalFrame(dialog: HTMLElement, size: "s" | "m" | "l"): void {
  expect(dialog).toHaveClass("d-framed", `d-framed--${size}`);
  expect(dialog.querySelectorAll(":scope > [data-grip]")).toHaveLength(8);
  expect(within(dialog).getByTestId("modal-expand")).toBeInTheDocument();
  expect(within(dialog).getByTestId("modal-zoom")).toBeInTheDocument();
}

/** The dialog remembers itself under `frameKey`: Expand it, the key holds it agrandie. */
export function expectRememberedAs(dialog: HTMLElement, frameKey: string): void {
  fireEvent.click(within(dialog).getByTestId("modal-expand"));
  const raw = localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}${frameKey}`);
  expect(raw ? JSON.parse(raw) : null).toMatchObject({ maximised: true });
}
