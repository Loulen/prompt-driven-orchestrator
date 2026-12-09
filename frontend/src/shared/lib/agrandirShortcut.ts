import { useEffect } from "react";
import { foreground as appForeground, type ForegroundRegistry } from "./foreground";
import { matches } from "./shortcuts";

/**
 * The one listener of the Agrandir shortcut: on its chord, the surface in the
 * foreground enlarges or collapses, and the keystroke goes no further (xterm,
 * a field, the enlarged terminal's own keyboard never see it). Without a
 * target the keystroke is left untouched: it stays the browser's.
 *
 * Capture phase on `document`: after the capture listeners of `window` (the
 * tour's read-only guard refuses it there like any other keystroke, ADR draft
 * `le-raccourci-agrandir-vise-le-premier-plan`), before every element's own
 * handlers and React's root.
 */
export function installAgrandirShortcut(doc: Document = document, registry: ForegroundRegistry = appForeground) {
  const onKey = (event: KeyboardEvent) => {
    if (!matches("agrandir", event)) return;
    const target = registry.resolve();
    if (!target) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    // A held chord toggles once.
    if (!event.repeat) target.toggle();
  };
  doc.addEventListener("keydown", onKey, true);
  return () => doc.removeEventListener("keydown", onKey, true);
}

/** Mount the Agrandir shortcut for the app's lifetime (once, in `App`). */
export function useAgrandirShortcut() {
  useEffect(() => installAgrandirShortcut(), []);
}
