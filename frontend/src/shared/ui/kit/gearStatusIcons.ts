/**
 * « Gear status icons » (CORE-459): whether a Status icon is drawn as a gear
 * (CORE-318) or as the lucide glyph of before, running a spinner (the default).
 * The Actor's Apparence sets it (`hooks/useAppearance.ts`); every Status icon on
 * screen, an extension's included (`@pdo/extension-ui`), reads it here and
 * follows a change at once. Only the drawing changes: the status's word, its
 * tone and its size stay.
 */
import { useSyncExternalStore } from "react";

let gear = false;
const listeners = new Set<() => void>();

/** Draw the Status icons as gears (`true`) or as the glyphs of before. */
export function drawGearStatusIcons(on: boolean): void {
  if (on === gear) return;
  gear = on;
  for (const notify of listeners) notify();
}

function subscribe(notify: () => void): () => void {
  listeners.add(notify);
  return () => listeners.delete(notify);
}

const read = () => gear;

/** Whether the Status icons on screen are gears. */
export function useGearStatusIcons(): boolean {
  return useSyncExternalStore(subscribe, read, read);
}
