// Where the condition pills of a canvas sit, once each edge has placed its own. Every
// edge writes there; only a « limit reached » pill reads it and gives way, so that no
// two pills wait for one another.
import { useCallback, useLayoutEffect, useMemo, useSyncExternalStore } from "react";
import { useStoreApi } from "@xyflow/react";
import type { Rect } from "../../lib/orthogonalRouter";

interface PlacedPill {
  edgeIndex: number;
  isLimit: boolean;
  box: Rect;
}

/** The pills of one canvas. `all` is replaced at each change, never modified. */
interface PlacedPills {
  all: readonly PlacedPill[];
  readers: Set<() => void>;
}

const NONE: readonly PlacedPill[] = [];
/** By canvas: the `getState` of its xyflow store, the one part of it all its edges share. */
const byCanvas = new WeakMap<object, PlacedPills>();

function useCanvasPills(): PlacedPills {
  const canvas = useStoreApi().getState;
  let pills = byCanvas.get(canvas);
  if (!pills) byCanvas.set(canvas, (pills = { all: NONE, readers: new Set() }));
  return pills;
}

function write(pills: PlacedPills, all: readonly PlacedPill[]) {
  pills.all = all;
  pills.readers.forEach((read) => read());
}

/** The pills the one of `edgeIndex` gives way to: none unless it is a « limit reached »
 *  one, and of two of those, the later one gives way. */
export function usePillsToAvoid(edgeIndex: number, isLimit: boolean): Rect[] {
  const pills = useCanvasPills();
  const subscribe = useCallback(
    (read: () => void) => {
      if (!isLimit) return () => {};
      pills.readers.add(read);
      return () => void pills.readers.delete(read);
    },
    [pills, isLimit],
  );
  const all = useSyncExternalStore(subscribe, () => (isLimit ? pills.all : NONE));
  return useMemo(
    () => all.filter((p) => p.edgeIndex !== edgeIndex && (!p.isLimit || p.edgeIndex < edgeIndex)).map((p) => p.box),
    [all, edgeIndex],
  );
}

/** Tells the canvas where the pill of `edgeIndex` sits; `null` when it has none. */
export function usePlacedPill(edgeIndex: number, isLimit: boolean, box: Rect | null) {
  const pills = useCanvasPills();
  const { x, y, width, height } = box ?? { x: 0, y: 0, width: 0, height: 0 };
  useLayoutEffect(() => {
    if (width === 0) return;
    const placed: PlacedPill = { edgeIndex, isLimit, box: { x, y, width, height } };
    write(pills, [...pills.all, placed]);
    return () => write(pills, pills.all.filter((p) => p !== placed));
  }, [pills, edgeIndex, isLimit, x, y, width, height]);
}
