/**
 * The enlarged state of the kit's dialogs (`Modal`, `OverlayDialog`), CONTEXT.md
 * › *Raccourcis clavier et surfaces agrandies*: the Expand button (`./enlarge`)
 * and the Agrandir shortcut take the dialog to the screen less 16 px, then
 * bring it back. Nothing is remembered: a dialog opens at its size.
 */
import * as React from "react";
import { useForegroundSurface } from "../../lib/useForegroundSurface";

export interface EnlargedDialog {
  enlarged: boolean;
  toggle: () => void;
}

/**
 * Register the dialog in the foreground's modal layer while it is mounted: a
 * target the shortcut enlarges and collapses, or, when it cannot enlarge (a
 * confirmation), a screen that hides what is under it.
 */
export function useEnlargedDialog(enlargeable: boolean): EnlargedDialog {
  const [enlarged, setEnlarged] = React.useState(false);
  const toggle = React.useCallback(() => setEnlarged((was) => !was), []);
  useForegroundSurface(enlargeable ? { kind: "target", layer: "modal", toggle } : { kind: "screen", layer: "modal" });
  return { enlarged: enlargeable && enlarged, toggle };
}
