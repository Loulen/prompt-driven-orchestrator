/**
 * What the user last asked the center to show: a tab (`null` for the home), or
 * a mounted page. An opening that answers after something else was asked for no
 * longer takes the center (CORE-706).
 */

import { useMountedPages } from "../../platform/store/mountedPages";

let asked: string | null = null;
let asks = 0;

/** Ask for the tab `id`; the function returned says whether it is still the last thing asked for. */
export function askCenter(id: string | null): () => boolean {
  asked = id;
  asks += 1;
  const pages = useMountedPages.getState().asked;
  return () => asked === id && useMountedPages.getState().asked === pages;
}

/**
 * For a gesture that names its tab only after a first request (a link, a copy):
 * it counts from now, what was opening before it is given up. The function
 * returned says whether nothing was asked for since.
 */
export function askCenterSoon(): () => boolean {
  askCenter(null);
  const since = asks;
  const pages = useMountedPages.getState().asked;
  return () => asks === since && useMountedPages.getState().asked === pages;
}
