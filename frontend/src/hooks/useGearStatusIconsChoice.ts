/**
 * « Gear status icons » (CORE-459) as the Settings row reads and writes it: a
 * field of the Actor's Apparence (`useAppearance`), which the store hands to the
 * kit at the change, so every Status icon on screen follows at once.
 */
import { updateAppearance, useAppearance } from "./useAppearance";

export function setGearStatusIcons(on: boolean): void {
  updateAppearance((appearance) => ({ ...appearance, gearStatusIcons: on }));
}

export function useGearStatusIconsChoice(): { gearStatusIcons: boolean; setGearStatusIcons: (on: boolean) => void } {
  const { gearStatusIcons } = useAppearance();
  return { gearStatusIcons, setGearStatusIcons };
}
