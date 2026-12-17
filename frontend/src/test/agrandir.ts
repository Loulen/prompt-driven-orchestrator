/** Press the Agrandir shortcut, Ctrl+Shift+Enter, as the browser does (CORE-425, CORE-544). */
import { act } from "@testing-library/react";

/** Dispatch Ctrl+Shift+Enter on `target` (default the body); whether the app took it. */
export function pressAgrandir(target: EventTarget = document.body): boolean {
  const event = new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true });
  act(() => void target.dispatchEvent(event));
  return event.defaultPrevented;
}
