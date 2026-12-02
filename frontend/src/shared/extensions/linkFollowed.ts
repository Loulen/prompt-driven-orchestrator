/**
 * The links the app follows itself (`followDeepLink`, `followInPlace`), and
 * the address each was followed from: a link that gives the address back to
 * the screen it was followed from reads it (`takeFollowedFrom`).
 */

/**
 * Follow the deep link `link` from the entry on show, without a new one (a
 * screen shown again over the Sélection, « Back » taken).
 */
export function followInPlace(link: string): void {
  noteFollowed(link);
  window.history.replaceState(window.history.state, "", link);
  window.dispatchEvent(new HashChangeEvent("hashchange"));
}

/** The last link the app followed: the address it was followed from, and the one it reached. */
let followed: { from: string; to: string } | null = null;

/** Note that the app follows `link` from the address on show (`to` as the address bar will say it). */
export function noteFollowed(link: string): void {
  followed = { from: window.location.hash, to: new URL(link, window.location.href).hash };
}

/**
 * The address the link now in the address bar was followed from, when the app
 * followed it (`followDeepLink`, `followInPlace`); `null` otherwise (typed,
 * or written by an extension's page). Told once: a link that gives the address
 * back to the screen it was followed from (Stats' tab, an unknown Pipeline)
 * keeps that screen's own, a node's link included (`#/runs/<id>/nodes/<node>`).
 */
export function takeFollowedFrom(): string | null {
  const last = followed;
  followed = null;
  return last && last.to === window.location.hash ? last.from : null;
}
