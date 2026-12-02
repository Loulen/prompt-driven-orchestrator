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

if (typeof window !== "undefined") {
  window.addEventListener("popstate", () => {
    poppedTo = window.location.href;
  });
  window.addEventListener("hashchange", (event) => {
    // Dispatched by the app without its URL (a link followed again in place): no move, no echo.
    if (!event.newURL) return;
    if (event.newURL === poppedTo) echoes.add(event);
    poppedTo = null;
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
