import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";
import {
  PANEL_COLLAPSE_KEYS,
  panelHotkey,
  readPanelCollapsed,
  savePanelCollapsed,
  type CollapsiblePanel,
} from "../lib/panelCollapse";
import { NARROW_MAX_WIDTH } from "../lib/pageMode";
import { cssViewport } from "../shared/ui/zoom";

// The state of this session, for a store that cannot keep it.
const sessionState = new Map<CollapsiblePanel, boolean>();
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());
const KEYS = new Set(Object.values(PANEL_COLLAPSE_KEYS));

/** Forgets the states of this session (tests). */
export function resetPanelCollapse(): void {
  sessionState.clear();
  emit();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  const onStorage = (e: StorageEvent) => {
    if (e.key === null || KEYS.has(e.key)) listener();
  };
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}

/** The store when it can be read (another tab may have changed it), else this session's state. */
function collapsedNow(panel: CollapsiblePanel): boolean {
  return readPanelCollapsed(panel) ?? sessionState.get(panel) ?? false;
}

/**
 * Whether a side panel of the Run's page is collapsed (CORE-481), and its
 * toggle. Kept on the device; every user of the same panel follows.
 */
export function usePanelCollapse(panel: CollapsiblePanel): {
  collapsed: boolean;
  setCollapsed: (collapsed: boolean) => void;
  toggle: () => void;
} {
  const collapsed = useSyncExternalStore(
    subscribe,
    () => collapsedNow(panel),
    () => false,
  );
  const setCollapsed = useCallback(
    (next: boolean) => {
      sessionState.set(panel, next);
      savePanelCollapsed(panel, next);
      emit();
    },
    [panel],
  );
  const toggle = useCallback(() => setCollapsed(!collapsedNow(panel)), [panel, setCollapsed]);
  return { collapsed, setCollapsed, toggle };
}

function subscribeResize(listener: () => void): () => void {
  window.addEventListener("resize", listener);
  return () => window.removeEventListener("resize", listener);
}

/**
 * A phone-width screen (the width that opens in Mode Chat): its side zones are
 * drawers, never collapsed, and the collapse keys do nothing there.
 */
export function useNarrowScreen(): boolean {
  return useSyncExternalStore(
    subscribeResize,
    () => cssViewport().width <= NARROW_MAX_WIDTH,
    () => false,
  );
}

/** `[` toggles `left`, `]` toggles `right`, while `enabled` (see `panelHotkey`). */
export function usePanelHotkeys(left: () => void, right: () => void, enabled = true): void {
  const ref = useRef({ left, right });
  useEffect(() => {
    ref.current = { left, right };
  });
  useEffect(() => {
    if (!enabled) return;
    const onKey = (e: KeyboardEvent) => {
      const side = panelHotkey(e);
      if (!side) return;
      e.preventDefault();
      ref.current[side]();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [enabled]);
}
