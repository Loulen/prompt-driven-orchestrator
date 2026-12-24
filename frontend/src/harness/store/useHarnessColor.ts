import { useLook, type Look } from "../../hooks/useCssColor";
import { harnessColor } from "../model/color";

/**
 * {@link harnessColor} for a component: another function each time the look
 * of the page changes, so that the React compiler reads the colours again
 * (see `useCssColor`).
 */
export function useHarnessColor(): (name: string) => string {
  return readerIn(useLook());
}

function readerIn(look: Look): (name: string) => string {
  void look;
  return (name) => harnessColor(name);
}
