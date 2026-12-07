/**
 * The collapse of the side panels of the Run's page (CONTEXT.md « Mode Chat »,
 * CORE-481): the Runs list (both modes, one state), the Path (Mode Chat) and
 * the node's detail panel (Mode Canvas). A preference of the device, kept in
 * the browser like the page mode (`pageMode.ts`). Pure: the hook is
 * `hooks/usePanelCollapse.ts`.
 */

export type CollapsiblePanel = "runs" | "path" | "detail";

export const PANEL_COLLAPSE_KEYS: Record<CollapsiblePanel, string> = {
  runs: "pdo.ui.collapsed.runs",
  path: "pdo.ui.collapsed.path",
  detail: "pdo.ui.collapsed.detail",
};

/** Whether the panel is collapsed on this device; open when unknown (or an unreadable store). */
export function loadPanelCollapsed(panel: CollapsiblePanel): boolean {
  try {
    return localStorage.getItem(PANEL_COLLAPSE_KEYS[panel]) === "1";
  } catch {
    return false;
  }
}

/** Keeps the state; a disabled store leaves it to the session (the hook holds it). */
export function savePanelCollapsed(panel: CollapsiblePanel, collapsed: boolean): void {
  try {
    if (collapsed) localStorage.setItem(PANEL_COLLAPSE_KEYS[panel], "1");
    else localStorage.removeItem(PANEL_COLLAPSE_KEYS[panel]);
  } catch {
    // quota / disabled / private mode: in memory only for this session
  }
}

/**
 * The side a key toggles: `[` the left panel, `]` the right one. Nothing while
 * typing, with a modifier held, or when another handler took the key.
 */
export function panelHotkey(e: KeyboardEvent): "left" | "right" | null {
  if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return null;
  if (e.key !== "[" && e.key !== "]") return null;
  const t = e.target as HTMLElement | null;
  if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable || t.getAttribute?.("contenteditable") === "true")) {
    return null;
  }
  return e.key === "[" ? "left" : "right";
}
