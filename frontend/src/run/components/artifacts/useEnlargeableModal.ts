import { useCallback, useRef, useState } from "react";
import { isOnScreen, type TargetSurface } from "../../../shared/lib/foreground";
import { useForegroundSurface } from "../../../shared/lib/useForegroundSurface";

/**
 * CORE-426: the artefact modal as an enlargeable surface of the modal layer,
 * above the node's terminal, for the Agrandir shortcut and its header button.
 * The state lives as long as the modal: it survives paging files and
 * iterations, and the modal reopens at its normal size (nothing is remembered).
 * `ref` goes on the modal's frame: it is a target only while on screen.
 * `preferred` (CORE-427): a surface inside it the shortcut aims at first (the
 * first visible diagram).
 */
export function useEnlargeableModal(preferred?: () => TargetSurface | null) {
  const [enlarged, setEnlarged] = useState(false);
  const toggle = useCallback(() => setEnlarged((e) => !e), []);
  const ref = useRef<HTMLDivElement>(null);
  useForegroundSurface({ kind: "target", layer: "modal", toggle, preferred, shown: () => isOnScreen(ref.current) });
  return { enlarged, toggle, ref };
}
