import { createContext, useContext } from "react";

/**
 * Whether what is rendered here is behind another layer of the app (Settings under New
 * Run, `app/AppLayer`). `inert` keeps the pointer and the focus out, but a listener posed
 * on `window` still hears every key: it reads this, and leaves the key to what is in front.
 */
export const BehindContext = createContext(false);

export function useIsBehind(): boolean {
  return useContext(BehindContext);
}
