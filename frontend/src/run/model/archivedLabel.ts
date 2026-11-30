/**
 * CORE-377 — the date at the right of an archived Run's row: when it was
 * archived, short (`now`, `12m`, `3h`, `yesterday`, `Mon`, `28 Nov`), the
 * section's order. The instant in full goes in its tooltip.
 */

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

function startOfDay(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** `at` (an RFC 3339 instant) as the row shows it at `now`; `null` when it does not read. */
export function archivedLabel(at: string | null | undefined, now: Date): string | null {
  if (!at) return null;
  const t = Date.parse(at);
  if (Number.isNaN(t)) return null;
  const ago = now.getTime() - t;
  if (ago < MINUTE) return "now";
  if (ago < HOUR) return `${Math.floor(ago / MINUTE)}m`;
  const today = startOfDay(now);
  if (t >= today || ago < 12 * HOUR) return `${Math.floor(ago / HOUR)}h`;
  const when = new Date(t);
  if (t >= today - DAY) return "yesterday";
  if (t >= today - 6 * DAY) return when.toLocaleDateString("en-US", { weekday: "short" });
  return when.toLocaleDateString("en-GB", {
    day: "numeric",
    month: "short",
    ...(when.getFullYear() !== now.getFullYear() ? { year: "numeric" } : {}),
  });
}
