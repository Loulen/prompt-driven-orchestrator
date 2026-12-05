/**
 * The mode of the Run's page (CONTEXT.md « Mode Chat », CORE-461): Chat or
 * Canvas. A presentation of the Sélection, never a Sélection of its own: both
 * modes keep the same address (ADR-0115).
 *
 * The choice is a preference of the device, kept in the browser (not in the
 * Actor's Apparence at the daemon, unlike the node panel's mode): a phone and
 * a desktop of the same Actor do not share it. Without a choice, the width of
 * the screen decides. Pure: the hook is `hooks/usePageMode.ts`.
 */

export type PageMode = "chat" | "canvas";

/** The widest screen, in CSS px, that opens in Chat mode when nothing was chosen. */
export const NARROW_MAX_WIDTH = 768;

export const PAGE_MODE_STORAGE_KEY = "pdo.ui.pageMode";

/** The mode shown: the choice of the device, else the one the width imposes. */
export function pageModeFor(preference: PageMode | null, width: number): PageMode {
  if (preference) return preference;
  return width <= NARROW_MAX_WIDTH ? "chat" : "canvas";
}

/** The choice kept on this device; `null` when none (or an unreadable store). */
export function loadPageModePreference(): PageMode | null {
  try {
    const raw = localStorage.getItem(PAGE_MODE_STORAGE_KEY);
    return raw === "chat" || raw === "canvas" ? raw : null;
  } catch {
    return null;
  }
}

/** Keeps the choice; a disabled store leaves it to the session (the hook holds it). */
export function savePageModePreference(mode: PageMode): void {
  try {
    localStorage.setItem(PAGE_MODE_STORAGE_KEY, mode);
  } catch {
    // quota / disabled / private mode: in memory only for this session
  }
}
