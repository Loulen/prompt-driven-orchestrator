import { useEffect, useRef, useState } from "react";
import type { SettingsPosition } from "./surfaceProps";

/** A position asked while Settings is open (API 0.61), applied once per `nonce`. */
export type NavigateRequest = { nonce: number; position: SettingsPosition } | null | undefined;

/**
 * Where each page of Settings lands: the section last seen per category (story 17), and
 * the position a programmatic entry asked, the mount's (`initialPosition`), then each one
 * applied in place (`navigateRequest`, API 0.61), the draft untouched. `landing.nonce`
 * asks the pages to land again, pulsed. The host already left an extension's page on
 * screen through its close guard (IIP-11); `show(category)` puts the category on screen.
 * A request older than this mount (the surface remounted since) is not replayed.
 */
export function useLanding(
  initialPosition: SettingsPosition | undefined,
  navigateRequest: NavigateRequest,
  show: (category: string) => void,
) {
  const [lastSection, setLastSection] = useState<Partial<Record<string, string>>>(() =>
    initialPosition?.section ? { [initialPosition.category]: initialPosition.section } : {},
  );
  const [landing, setLanding] = useState<{ nonce: number; position?: SettingsPosition }>(() => ({
    nonce: 0,
    position: initialPosition,
  }));
  // Applied from the effect below as `useCloseRequest` applies its request: through a ref,
  // the latest render's `show`.
  const apply = useRef((position: SettingsPosition) => {
    void position;
  });
  useEffect(() => {
    apply.current = (position) => {
      show(position.category);
      // Without a section, the category's top: what was remembered there is dropped.
      setLastSection((current) => ({ ...current, [position.category]: position.section }));
      setLanding((current) => ({ nonce: current.nonce + 1, position }));
    };
  });
  const handled = useRef(navigateRequest?.nonce);
  useEffect(() => {
    if (!navigateRequest || navigateRequest.nonce === handled.current) return;
    handled.current = navigateRequest.nonce;
    apply.current(navigateRequest.position);
  }, [navigateRequest]);

  /** The scroll-spy's section of `category`, remembered. */
  const rememberSection = (category: string, section: string) =>
    setLastSection((current) => (current[category] === section ? current : { ...current, [category]: section }));

  return { lastSection, rememberSection, landing };
}
