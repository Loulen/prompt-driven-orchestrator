import { useCallback, useMemo, useRef } from "react";

export const MIN_SIZE_PX = 100;
const MIN_SIZE_PCT = 5;

const STORAGE_KEYS = {
  run: "pdo.layout.run",
  edit: "pdo.layout.edit",
} as const;

export type Layout = Record<string, number>;

export function clampLayout(layout: Layout, minPct: number): Layout {
  const entries = Object.entries(layout);
  const clamped = entries.map(
    ([k, v]) => [k, Math.max(v, minPct)] as const,
  );
  const sum = clamped.reduce((a, [, v]) => a + v, 0);
  if (Math.abs(sum - 100) < 0.01) {
    return Object.fromEntries(clamped);
  }

  const excess = sum - 100;
  const flexible = clamped.filter(([, v]) => v > minPct);
  const flexibleTotal = flexible.reduce((a, [, v]) => a + v, 0);

  if (flexibleTotal <= 0) {
    const scale = 100 / sum;
    return Object.fromEntries(
      clamped.map(([k, v]) => [k, +(v * scale).toFixed(2)]),
    );
  }

  return Object.fromEntries(
    clamped.map(([k, v]) => {
      if (v <= minPct) return [k, v];
      return [k, +(v - excess * (v / flexibleTotal)).toFixed(2)];
    }),
  );
}

function isValidLayout(parsed: unknown, panelIds: string[]): parsed is Layout {
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return false;
  }
  const obj = parsed as Record<string, unknown>;
  return panelIds.every(
    (id) => typeof obj[id] === "number" && (obj[id] as number) >= 0,
  );
}

function loadLayout(
  key: string,
  panelIds: string[],
  defaults: Layout,
  restore?: (stored: Layout) => Layout,
): Layout {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return defaults;
    const parsed: unknown = JSON.parse(raw);
    if (!isValidLayout(parsed, panelIds)) return defaults;
    const stored = clampLayout(parsed, MIN_SIZE_PCT);
    return restore ? restore(stored) : stored;
  } catch {
    return defaults;
  }
}

/** Below this percentage a collapsible panel counts as collapsed (collapsedSize is 0%). */
const COLLAPSED_PCT = 0.5;

/** A panel the app collapses on its own, and the panel that takes its width meanwhile. */
export interface CollapsiblePanel {
  panelId: string;
  absorbInto: string;
}

/**
 * The layout to persist when `panel` may be collapsed (#949). A collapsed
 * panel's zero width is never written: it keeps its last expanded width from
 * `persisted`, taken back from the panel that absorbed it, so a later expand —
 * or a reload — restores the width the user chose. The other panels' sizes (a
 * drag on another handle while collapsed) still go through. Returns
 * `persisted` unchanged when the absorbing panel is too small to give it back.
 * `scale` (the group's old width over its width now) keeps the panel's pixels when
 * the group changed since `persisted` was taken: another window (CORE-595), or a
 * rail beside it (CORE-697).
 */
export function keepCollapsedWidth(
  next: Layout,
  persisted: Layout,
  panel: CollapsiblePanel,
  scale = 1,
): Layout {
  const { panelId, absorbInto } = panel;
  if ((next[panelId] ?? 0) > COLLAPSED_PCT) return next;
  const saved = persisted[panelId];
  if (saved === undefined) return persisted;
  const width = +(saved * scale).toFixed(2);
  const absorbed = (next[absorbInto] ?? 0) - width;
  if (absorbed < MIN_SIZE_PCT) return persisted;
  return { ...next, [panelId]: width, [absorbInto]: +absorbed.toFixed(2) };
}

/** What `useResizableLayout` may do beyond loading and saving the layout. */
export interface ResizableLayoutOptions {
  /** The panels the app collapses on its own. */
  collapsible?: CollapsiblePanel | CollapsiblePanel[];
  /** Adapts a stored layout to the group's width before it is used. */
  restore?: (stored: Layout) => Layout;
  /**
   * The panel group's width now, the one the layout's shares are of: a collapsed panel
   * keeps its pixels, not its share, when the group changes before it reopens. Without it,
   * a share stays a share.
   */
  groupWidth?: () => number;
}

export function useResizableLayout(
  mode: "run" | "edit",
  panelIds: string[],
  defaultSizes: Layout,
  { collapsible, restore, groupWidth }: ResizableLayoutOptions = {},
) {
  const key = STORAGE_KEYS[mode];

  const defaultLayout = useMemo(
    () => loadLayout(key, panelIds, defaultSizes, restore),
    [key, panelIds, defaultSizes, restore],
  );

  // The last persisted layout — the source of a collapsed panel's width — and the
  // width of the group it is in shares of.
  const persistedRef = useRef(defaultLayout);
  const widthRef = useRef(groupWidth?.() ?? 0);
  /** The group's old width over its width now: 1 when either is unknown. */
  const scale = useCallback(() => {
    const now = groupWidth?.() ?? 0;
    return now > 0 && widthRef.current > 0 ? widthRef.current / now : 1;
  }, [groupWidth]);
  // One key for the dependencies: the panels, in order.
  const collapsibleKey = JSON.stringify(
    collapsible == null ? [] : Array.isArray(collapsible) ? collapsible : [collapsible],
  );

  const onLayoutChanged = useCallback(
    (layout: Layout) => {
      const panels = JSON.parse(collapsibleKey) as CollapsiblePanel[];
      const ratio = scale();
      const toStore = panels.reduce(
        (next, panel) => keepCollapsedWidth(next, persistedRef.current, panel, ratio),
        layout,
      );
      // A layout kept as it was (a collapsed width the canvas could not give back) is still
      // in the shares of the group it was taken in.
      if (toStore !== persistedRef.current) widthRef.current = groupWidth?.() ?? 0;
      persistedRef.current = toStore;
      localStorage.setItem(key, JSON.stringify(toStore));
    },
    [key, collapsibleKey, scale, groupWidth],
  );

  /** The last persisted (expanded) size of a panel, in percent of the group now. */
  const persistedSize = useCallback(
    (panelId: string): number | undefined => {
      const size = persistedRef.current[panelId];
      return size === undefined ? undefined : +(size * scale()).toFixed(2);
    },
    [scale],
  );

  /** The width of the group the last persisted layout is in shares of. */
  const persistedWidth = useCallback(() => widthRef.current, []);

  return { defaultLayout, onLayoutChanged, persistedSize, persistedWidth, minSizePx: MIN_SIZE_PX };
}
