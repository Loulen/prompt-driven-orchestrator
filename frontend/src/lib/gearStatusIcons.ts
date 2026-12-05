/**
 * « Gear status icons » (CORE-459): Settings › Appearance, on by default, a
 * field of the Actor's Apparence (ADR-0096). On, every Status icon is a gear
 * (CORE-318, ADR-0121); off, it is the lucide glyph of before, running a
 * spinner. Only the drawing changes: the status's word, its colour and its
 * size stay. The kit draws it (`shared/ui/kit/gearStatusIcons.ts`); the
 * Apparence store sets it there.
 *
 * This browser keeps a copy under {@link GEAR_STATUS_ICONS_STORAGE_KEY}, so a
 * reload draws the choice before the daemon answers. Only a stored `"false"`
 * turns it off.
 */

export const GEAR_STATUS_ICONS_STORAGE_KEY = "pdo.ui.gearStatusIcons";

/** The label of the switch, and its tooltip. */
export const GEAR_STATUS_ICONS_LABEL = "Gear status icons";
export const GEAR_STATUS_ICONS_HELP =
  "Draws the status of a Run, a node or a Trigger as a gear, the status's shape in its centre. Off: the icons of before, a running Run as a spinner. Colours and names do not change.";

/** The stored copy; absent, unknown or unreadable → on. */
export function loadGearStatusIcons(): boolean {
  try {
    return localStorage.getItem(GEAR_STATUS_ICONS_STORAGE_KEY) !== "false";
  } catch {
    return true;
  }
}

export function saveGearStatusIcons(on: boolean): void {
  try {
    if (on) localStorage.removeItem(GEAR_STATUS_ICONS_STORAGE_KEY);
    else localStorage.setItem(GEAR_STATUS_ICONS_STORAGE_KEY, "false");
  } catch {
    // quota / disabled / private mode → in-memory only for this session
  }
}
