/**
 * The address bar's moves, as the app shell's links follow them. The browser
 * announces one move of the fragment twice: `location.hash = …` and a
 * traversal of the history (« Back ») fire `popstate`, then `hashchange`. The
 * links follow the first; the second is an echo, and following it again would
 * act on what a link left in the address bar meanwhile: Stats, opened by its
 * tab's link, gives the address back to the Run under it, which the echo would
 * then select again, closing Stats (CORE-396 « a link followed on Stats leaves
 * it »).
 *
 * The echo is the `hashchange` whose `newURL` is the address the last
 * `popstate` reached. These listeners are registered when the module loads,
 * before any link's, so the echo is known before a link sees it.
 */

let poppedTo: string | null = null;
const echoes = new WeakSet<Event>();
/** The address each of the last addresses reached was left for, by the browser's own moves (`hashchange`). */
const arrivals = new Map<string, string>();
const ARRIVALS_KEPT = 20;

function hashOf(url: string): string {
  return new URL(url).hash;
}

if (typeof window !== "undefined") {
  window.addEventListener("popstate", () => {
    poppedTo = window.location.href;
  });
  window.addEventListener("hashchange", (event) => {
    // Dispatched by the app without its URL (a link followed again in place): no move, no echo.
    if (!event.newURL) return;
    if (event.newURL === poppedTo) echoes.add(event);
    poppedTo = null;
    if (event.oldURL) {
      const to = hashOf(event.newURL);
      arrivals.delete(to);
      arrivals.set(to, hashOf(event.oldURL));
      if (arrivals.size > ARRIVALS_KEPT) arrivals.delete(arrivals.keys().next().value as string);
    }
  });
}

/** Call `follow` on each move of the address bar, its echo aside; the returned function stops. */
export function listenToAddress(follow: (event: Event) => void): () => void {
  const onMove = (event: Event) => {
    if (!echoes.has(event)) follow(event);
  };
  window.addEventListener("hashchange", onMove);
  window.addEventListener("popstate", onMove);
  return () => {
    window.removeEventListener("hashchange", onMove);
    window.removeEventListener("popstate", onMove);
  };
}

/**
 * The address the browser last left for `hash` (a link followed by an
 * `<a href>` or `location.hash`, which the app did not follow itself and whose
 * `popstate` does not say where it came from): `null` when no move reached it.
 */
export function arrivedFrom(hash: string): string | null {
  return arrivals.get(hash) ?? null;
}
