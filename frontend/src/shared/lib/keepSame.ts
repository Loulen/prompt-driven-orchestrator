/**
 * `next`, with every part equal to `prev` replaced by the very object of
 * `prev`, and `prev` itself when nothing changed. The shell reads its lists
 * again at each burst of events, and most answers say the same: a state set to
 * the object it holds draws nothing, and a list where one Run changed draws
 * that row alone.
 *
 * For what `JSON.parse` gives. `keyOf` pairs the items of the top list by
 * identity rather than by position: a Run that moves up keeps its object.
 */
export function keepSame<T>(prev: T, next: T): T;
export function keepSame<T>(prev: readonly T[], next: T[], keyOf: (item: T) => string): T[];
export function keepSame(prev: unknown, next: unknown, keyOf?: (item: never) => string): unknown {
  if (Object.is(prev, next)) return prev;
  if (Array.isArray(prev) && Array.isArray(next)) {
    const byKey = keyOf && new Map(prev.map((item) => [keyOf(item as never), item as unknown]));
    let same = prev.length === next.length;
    const kept = next.map((item: unknown, i) => {
      const value = keepSame(byKey ? byKey.get(keyOf!(item as never)) : prev[i], item);
      if (value !== prev[i]) same = false;
      return value;
    });
    return same ? prev : kept;
  }
  if (isPlain(prev) && isPlain(next)) {
    const keys = Object.keys(next);
    let same = keys.length === Object.keys(prev).length;
    const kept: Record<string, unknown> = {};
    for (const key of keys) {
      kept[key] = keepSame(prev[key], next[key]);
      if (!(key in prev) || kept[key] !== prev[key]) same = false;
    }
    return same ? prev : kept;
  }
  return next;
}

function isPlain(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && Object.getPrototypeOf(value) === Object.prototype;
}
