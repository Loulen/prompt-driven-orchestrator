/**
 * The design system's colours for a component that hands them over as values
 * (recharts takes colours as props, never a `var(--…)`): a reader of
 * `cssColor` that is another function each time the look of the page changes.
 *
 * The React compiler keeps what a component computed for as long as what it
 * computed it from stays the same, and `cssColor("--line")` is computed from
 * nothing it can see: called on its own in a component, or beside a
 * `useTheme()` whose result nobody reads, it keeps the colours of the first
 * look for good. Read through this hook, a colour comes from its reader.
 */
import { cssColor } from "../lib/cssColor";
import type { Appearance } from "../lib/appearance";
import { useAppearance } from "./useAppearance";

export type ColorReader = (token: `--${string}`) => string;

/** What the tokens of `<html>` are painted from. */
export type Look = Pick<Appearance, "theme" | "mode" | "colourBlindStatus">;

/** The look on screen: the same object until one of its parts changes. */
export function useLook(): Look {
  const { theme, mode, colourBlindStatus } = useAppearance();
  return { theme, mode, colourBlindStatus };
}

export function useCssColor(): ColorReader {
  return readerIn(useLook());
}

/** A reader of its own for each `look`, which is all it is told apart by. */
function readerIn(look: Look): ColorReader {
  void look;
  return (token) => cssColor(token);
}
