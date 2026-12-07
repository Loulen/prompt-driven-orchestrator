import { createContext, useContext } from "react";

/**
 * The one frame an injected component sits in, in the Mode Chat's thread
 * (CORE-482): its header already says the kind and the caption and holds the
 * component's own tools. Inside it, a component draws no border nor caption of
 * its own. Outside a frame (an artifact viewer), a component keeps both.
 */
export interface ComponentFrameSlot {
  /** Where the component's tools go in the header; `null` until mounted. */
  tools: HTMLElement | null;
}

export const ComponentFrameContext = createContext<ComponentFrameSlot | null>(null);

/** The frame around the component, `null` when it stands alone. */
export function useComponentFrame(): ComponentFrameSlot | null {
  return useContext(ComponentFrameContext);
}
