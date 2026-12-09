import { createContext, useContext } from "react";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import type { BlockHead } from "./injected/catalog";

/** A live artifact enlarged from its frame, read like the frame (CORE-482). */
export interface LiveExpand {
  artifact: LiveArtifactIO;
  /** The frame's caption. */
  title: string;
  /** The component the artifact is, alone in its file; `null` otherwise. */
  head: BlockHead | null;
  /** The Réponse its form already has, or `null`. */
  answer: string | null;
  /** The file it is written in and the time of the write: a phone's frame leaves them to the panel (CORE-484). */
  file?: string;
  time?: string | null;
}

/** Where a section's live components send Expand: the page's enlarged panel; none, no Expand. */
export const LiveExpandContext = createContext<((expand: LiveExpand) => void) | null>(null);

export function useLiveExpand(): ((expand: LiveExpand) => void) | null {
  return useContext(LiveExpandContext);
}
