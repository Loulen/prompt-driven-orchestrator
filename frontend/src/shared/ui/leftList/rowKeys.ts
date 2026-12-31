import type { KeyboardEvent } from "react";

/** What a focused row does with the keyboard: open, rename, fold, unfold. */
const ROW_KEYS = new Set(["Enter", " ", "F2", "ArrowLeft", "ArrowRight"]);

/**
 * The `onKeyDown` of a control inside a row of the left panel: the keys of the
 * row stay off the row. Any other key passes: the control keeps the focus after
 * a click, and the app's shortcuts listen on `window`.
 */
export function keepRowKeys(event: KeyboardEvent) {
  if (ROW_KEYS.has(event.key)) event.stopPropagation();
}
