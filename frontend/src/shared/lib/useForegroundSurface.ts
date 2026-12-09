import { useEffect, useLayoutEffect, useRef } from "react";
import { foreground, type Surface, type TargetSurface } from "./foreground";

/**
 * Register a surface in the foreground while it is mounted and `surface` is
 * not `null`. Its gestures are read at the moment of the shortcut, so a new
 * `toggle` each render does not register it again (nor move it up its layer).
 */
export function useForegroundSurface(surface: Surface | null) {
  const latest = useRef(surface);
  useLayoutEffect(() => {
    latest.current = surface;
  });
  const layer = surface?.layer;
  const kind = surface?.kind;
  useEffect(() => {
    if (!layer || !kind) return;
    const shown = () => latest.current?.shown?.() ?? true;
    if (kind === "screen") return foreground.register({ kind, layer, shown });
    const current = (): TargetSurface | null => (latest.current?.kind === "target" ? latest.current : null);
    return foreground.register({
      kind,
      layer,
      shown,
      toggle: () => current()?.toggle(),
      preferred: () => current()?.preferred?.() ?? null,
    });
  }, [layer, kind]);
}

/**
 * A modal made by hand, with no enlarged state, registers as a **screen** of
 * the modal layer while `open`: the Agrandir shortcut neither enlarges it nor
 * reaches what is under it (CORE-428). Every new one must call it, else the
 * shortcut enlarges the node's terminal under the modal.
 */
export function useModalScreen(open = true) {
  useForegroundSurface(open ? { kind: "screen", layer: "modal" } : null);
}
