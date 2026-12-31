import { useMountedPages } from "../../platform/store/mountedPages";
import { useEditStore } from "./editStore";

/**
 * Changes when the tab in front is asked for again, or a mounted page is asked
 * for: what was still opening is given up (CORE-706), and nothing else says so
 * when the center does not change.
 */
export function useFrontAsked(): number {
  const tab = useEditStore((s) => s.frontAsked);
  const pages = useMountedPages((s) => s.asked);
  return tab + pages;
}
