/**
 * The Date relative (CONTEXT.md) of the shared design system: a date said
 * « since », the exact instant on hover. One ladder for the whole interface:
 * short in a row (`now`, `12m`, `3h`, `yesterday`, `Mon`, `28 Nov`), long in a
 * detail (`just now`, `41 min ago`, `3 h ago`, `3 d ago`, `28 Oct`). Every
 * relative date of the interface goes through it, never a helper of its own.
 * The component that draws one is `RelativeDate.tsx`.
 */

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** An instant: RFC 3339 text, or ms since the epoch. */
export type Instant = string | number;

/** `at` in ms since the epoch; `null` when missing or unreadable. */
function epoch(at: Instant | null | undefined): number | null {
  if (at === null || at === undefined || at === "") return null;
  const t = typeof at === "number" ? at : Date.parse(at);
  return Number.isNaN(t) ? null : t;
}

function startOfDay(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** `2 Nov`, `2 Nov 2025` when the year is not `now`'s. */
function dayMonth(t: number, now: Date): string {
  const when = new Date(t);
  return when.toLocaleDateString("en-GB", {
    day: "numeric",
    month: "short",
    ...(when.getFullYear() !== now.getFullYear() ? { year: "numeric" } : {}),
  });
}

const asDate = (now: Date | number) => (typeof now === "number" ? new Date(now) : now);

/**
 * The short form, for a row: `now`, `12m`, `3h` (today, or within 12 h),
 * `yesterday`, a weekday within the week, then `28 Nov` (`2 Nov 2025` another
 * year). `null` when `at` does not read.
 */
export function relativeShort(at: Instant | null | undefined, now: Date | number = Date.now()): string | null {
  const t = epoch(at);
  if (t === null) return null;
  const today = asDate(now);
  const ago = today.getTime() - t;
  if (ago < MINUTE) return "now";
  if (ago < HOUR) return `${Math.floor(ago / MINUTE)}m`;
  const midnight = startOfDay(today);
  if (t >= midnight || ago < 12 * HOUR) return `${Math.floor(ago / HOUR)}h`;
  if (t >= midnight - DAY) return "yesterday";
  if (t >= midnight - 6 * DAY) return new Date(t).toLocaleDateString("en-US", { weekday: "short" });
  return dayMonth(t, today);
}

/**
 * The long form, for a detail: `just now`, `41 min ago`, `3 h ago`, `3 d ago`
 * (within 30 days), then the date (`2 Oct`, `2 Oct 2025`). `null` when `at`
 * does not read.
 */
export function relativeLong(at: Instant | null | undefined, now: Date | number = Date.now()): string | null {
  const t = epoch(at);
  if (t === null) return null;
  const today = asDate(now);
  const ago = today.getTime() - t;
  if (ago < MINUTE) return "just now";
  if (ago < HOUR) return `${Math.floor(ago / MINUTE)} min ago`;
  if (ago < DAY) return `${Math.floor(ago / HOUR)} h ago`;
  if (ago < 30 * DAY) return `${Math.floor(ago / DAY)} d ago`;
  return dayMonth(t, today);
}

/** The instant in full, local time: `Mon 30 Nov 2026, 14:05:09`. `null` when it does not read. */
export function exactDate(at: Instant | null | undefined): string | null {
  const t = epoch(at);
  if (t === null) return null;
  const d = new Date(t);
  const weekday = d.toLocaleDateString("en-US", { weekday: "short" });
  const date = d.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
  const time = d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false });
  return `${weekday} ${date}, ${time}`;
}
