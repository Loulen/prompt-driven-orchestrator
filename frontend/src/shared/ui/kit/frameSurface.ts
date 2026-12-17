/**
 * The cadre de modale in the foreground (CORE-544, ADR draft
 * `le-raccourci-agrandir-vise-le-premier-plan`): a framed modal is the target
 * of the Agrandir shortcut in the modal layer, and the shortcut toggles the
 * very agrandie of its Expand (same state, same memory). A modal without
 * gestures is a **screen**: the shortcut does not go through it to what is
 * under it (the node's terminal).
 */
import type { RefObject } from "react";
import { isOnScreen, type TargetSurface } from "../../lib/foreground";
import { useForegroundSurface } from "../../lib/useForegroundSurface";

/**
 * Register the framed modal `ref` points at while it is mounted and on screen;
 * `preferred` goes first when it gives a surface (a diagram inside it).
 */
export function useFrameSurface(
  ref: RefObject<HTMLElement | null>,
  enabled: boolean,
  toggle: () => void,
  preferred?: () => TargetSurface | null,
) {
  const shown = () => isOnScreen(ref.current);
  const node = () => ref.current;
  useForegroundSurface(
    enabled ? { kind: "target", layer: "modal", toggle, preferred, shown, node } : { kind: "screen", layer: "modal", shown, node },
  );
}
