import { useMemo } from "react";
import {
  contributionElementId,
  effectiveDefaults,
  SURFACE_OF_LOCATION,
  type ElementDeviations,
  type Surface,
} from "../../lib/appearance";
import type { UiLocation } from "../generated/UiLocation";
import { elementsAt } from "./catalogue";
import { useExtensions, type LoadedExtension } from "./store";

/** An extension's contribution a switch of Settings › Appearance hides. */
export interface HideableContribution {
  /** Its element id, `<surface>.ext.<extension id>:<contribution id>`. */
  id: string;
  /** « Extension name · label ». */
  label: string;
  location: UiLocation;
  /** Its extension declares it hidden until the user shows it (API 0.38). */
  hiddenByDefault: boolean;
}

/**
 * The contributions the loaded extensions draw at `locations`, one Élément
 * masquable of `surface` each, in the catalogue's order. Their `when` is not
 * evaluated: a switch exists whether or not the contribution marks a given entity.
 */
export function hideableContributions(
  extensions: LoadedExtension[],
  surface: Surface,
  locations: readonly UiLocation[],
): HideableContribution[] {
  return locations.flatMap((location) =>
    elementsAt(extensions, location)
      .filter((element) => element.Component !== null)
      .map((element) => ({
        id: contributionElementId(surface, element.key),
        label: `${element.extension.name} · ${element.contribution.label}`,
        location,
        hiddenByDefault: element.contribution.hidden_by_default === true,
      })),
  );
}

/** {@link hideableContributions} of the loaded extensions. */
export function useHideableContributions(surface: Surface, locations: readonly UiLocation[]): HideableContribution[] {
  const extensions = useExtensions();
  return useMemo(() => hideableContributions(extensions, surface, locations), [extensions, surface, locations]);
}

/**
 * The effective defaults of the Apparence for the loaded extensions: the
 * core's, plus « hidden » for each contribution at a masquable location (one of
 * `SURFACE_OF_LOCATION`) that declares `hidden_by_default`. Elsewhere the
 * declaration is ignored.
 */
export function declaredDefaults(extensions: LoadedExtension[]): ElementDeviations {
  const hidden = Object.entries(SURFACE_OF_LOCATION).flatMap(([location, surface]) =>
    elementsAt(extensions, location as UiLocation)
      .filter((element) => element.contribution.hidden_by_default === true)
      .map((element) => contributionElementId(surface as Surface, element.key)),
  );
  return effectiveDefaults(hidden);
}

/** {@link declaredDefaults} of the loaded extensions: the defaults every reader of the Apparence reads. */
export function useElementDefaults(): ElementDeviations {
  const extensions = useExtensions();
  return useMemo(() => declaredDefaults(extensions), [extensions]);
}
