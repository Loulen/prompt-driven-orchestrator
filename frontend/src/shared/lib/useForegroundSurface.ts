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
    const node = () => latest.current?.node?.() ?? null;
    if (kind === "screen") return foreground.register({ kind, layer, shown, node });
    const current = (): TargetSurface | null => (latest.current?.kind === "target" ? latest.current : null);
    return foreground.register({
      kind,
      layer,
      shown,
      node,
      toggle: () => current()?.toggle(),
      preferred: () => current()?.preferred?.() ?? null,
    });
  }, [layer, kind]);
}

/**
 * A modal made by hand, with no cadre de modale: a **screen** of the modal
 * layer, it hides what is under it from the Agrandir shortcut without being
 * its target (the kit's `Modal` and `OverlayDialog` get theirs from
 * `useModalFrame`).
 */
export function useModalScreen() {
  useForegroundSurface({ kind: "screen", layer: "modal" });
}
