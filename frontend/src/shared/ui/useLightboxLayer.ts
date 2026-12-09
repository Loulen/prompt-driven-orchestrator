import { useEffect } from "react";
import { useForegroundSurface } from "../lib/useForegroundSurface";

/**
 * A surface opened large over a modal (an image, a diagram): the foreground's
 * lightbox layer, so the Agrandir shortcut closes it, and Escape closes it.
 * The modal under it owns Escape too, on `window` as well, where
 * `stopPropagation` does not reach: the modal ignores Escape while such a
 * surface is open (its own guard), so one Escape closes one layer.
 */
export function useLightboxLayer(onClose: () => void) {
  useForegroundSurface({ kind: "target", layer: "lightbox", toggle: onClose });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
}
