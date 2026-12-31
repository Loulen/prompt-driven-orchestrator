/**
 * New Run and the surfaces under the top bar (Settings, Stats, the Marketplace, an
 * extension's page) can be open together: the last one opened is in front, the other
 * stays mounted behind it, inert, with what was typed in it.
 */

/** Which of the two was opened last. */
export type Front = "newRun" | "surface";

/** What the shell knows of the surfaces' side: which was opened last, and how to raise New Run. */
export interface SurfaceOrder {
  front: Front;
  surfaceOpen: boolean;
  /** New Run was opened, or asked for again: it is in front. */
  raiseNewRun: () => void;
}

/** Which of the two is behind the other: none unless both are open. */
export function layersBehind({
  front,
  newRunOpen,
  surfaceOpen,
}: {
  front: Front;
  newRunOpen: boolean;
  surfaceOpen: boolean;
}): { newRun: boolean; surface: boolean } {
  const both = newRunOpen && surfaceOpen;
  return { newRun: both && front === "surface", surface: both && front === "newRun" };
}
