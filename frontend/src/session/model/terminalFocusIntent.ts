/**
 * CORE-494: a mouse click that shows a terminal gives it the keyboard focus.
 * The click arms an intent; the terminal that opens next consumes it. A
 * keyboard activation never arms one (nobody's focus is stolen), but the Run
 * shell window, a modal, which arms it however it was opened. An
 * intent that nobody consumed soon enough lapses, so a later remount with no
 * click (a refetch) never takes the focus.
 */

/** How long an armed intent lives: the Manager mounts after a Run refetch. */
export const FOCUS_INTENT_TTL_MS = 10_000;

let armed: { at: number; trigger: Element | null } | null = null;

/** True for a click made with a pointer (`detail` is 0 for Enter / Space). */
export function isMouseClick(e: { detail: number }): boolean {
  return e.detail > 0;
}

/** Arm the intent; `trigger` is the element that was clicked. */
export function armTerminalFocus(trigger: Element | null = document.activeElement): void {
  armed = { at: Date.now(), trigger };
}

/** Arm only when the click came from a mouse. */
export function armTerminalFocusOnMouse(e: { detail: number; currentTarget: EventTarget | null }): void {
  if (isMouseClick(e)) armTerminalFocus(e.currentTarget instanceof Element ? e.currentTarget : null);
}

/**
 * Whether the terminal that opens now takes the focus; consumes the intent.
 * Not when it lapsed, nor when the user moved the focus to somewhere else than
 * the body or the clicked element in the meantime.
 */
export function consumeTerminalFocus(): boolean {
  const intent = armed;
  armed = null;
  if (!intent || Date.now() - intent.at > FOCUS_INTENT_TTL_MS) return false;
  const active = document.activeElement;
  return (
    active === null ||
    active === document.body ||
    active === intent.trigger ||
    !intent.trigger?.isConnected ||
    active.closest(".xterm") !== null
  );
}

/** Drop an intent nobody consumed: a window closed before its terminal opened. */
export function resetTerminalFocusIntent(): void {
  armed = null;
}
