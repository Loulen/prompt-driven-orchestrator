import type { Terminal } from "@xterm/xterm";

/**
 * Tells `onChange` whether something is selected in `term`. Returns the cleanup.
 *
 * xterm's own event is not enough: xterm compares a new selection with the
 * bounds it last announced, which `clearSelection()` (a copy, a typed key) does
 * not reset, so it says nothing when the same cells are selected again. The end
 * of a mouse gesture therefore asks it too. Both listeners are on `document`,
 * since a drag may end outside the terminal, and in the bubble phase: on macOS
 * a right-click selects a word in xterm's own `contextmenu` listener, which has
 * to run first (and whose menu may keep the `mouseup` from the page).
 */
export function wireSelection(term: Terminal, onChange: (hasSelection: boolean) => void): () => void {
  const report = () => onChange(term.hasSelection());
  const selection = term.onSelectionChange(report);
  document.addEventListener("mouseup", report);
  document.addEventListener("contextmenu", report);
  return () => {
    selection.dispose();
    document.removeEventListener("mouseup", report);
    document.removeEventListener("contextmenu", report);
  };
}
