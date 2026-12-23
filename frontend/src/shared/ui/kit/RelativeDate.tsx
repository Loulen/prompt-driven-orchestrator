/**
 * The Date relative of the shared design system, drawn: the short or the long
 * form (`./relativeDateFormat`), the exact instants on hover.
 */
import * as React from "react";
import { useListClock } from "../leftList/clock";
import { TooltipLayer } from "./tip";
import { cx } from "./util";
import { exactDate, relativeLong, relativeShort, type Instant } from "./relativeDateFormat";

/** One instant of the tooltip: its name and when; `null` for one still to come (« — »). */
export interface RelativeDateLine {
  label: string;
  at: Instant | null | undefined;
}

export interface RelativeDateProps {
  /** The instant said. */
  at: Instant | null | undefined;
  /** `short` in a row (default), `long` in a detail. */
  form?: "short" | "long";
  /**
   * The instants the tooltip names, each exact (Last activity, Started,
   * Ended). Default: `at` alone, exact.
   */
  dates?: RelativeDateLine[];
  /** What shows when `at` does not read. Default: nothing. */
  fallback?: React.ReactNode;
  className?: string;
  /**
   * A tab stop of its own, its tooltip opening on keyboard focus: in a
   * detail. Off by default: in a row or a button it would nest a focus stop.
   */
  focusable?: boolean;
  "data-testid"?: string;
  /** Other `data-*` attributes of its root (a preview's marks). */
  [data: `data-${string}`]: string | true | undefined;
}

/** What the tooltip says; a component, so that its dates are written once it opens. */
function ExactDates({ lines }: { lines: RelativeDateLine[] }) {
  return (
    <span className="d-reldate__tip" data-testid="relative-date-tip">
      {lines.map((l) => (
        <React.Fragment key={l.label}>
          {l.label && <span className="d-reldate__k">{l.label}</span>}
          <span className="d-reldate__v">{exactDate(l.at) ?? "—"}</span>
        </React.Fragment>
      ))}
    </span>
  );
}

/**
 * A Date relative: the short or the long form in a `<time>`, moving on with
 * the list's clock, and on hover or keyboard focus a tooltip with the exact
 * instants.
 */
export function RelativeDate({
  at,
  form = "short",
  dates,
  fallback = null,
  className,
  focusable = false,
  "data-testid": testId,
  ...data
}: RelativeDateProps) {
  // The list's clock is read again only while someone listens: before this
  // row subscribes it may still hold an old instant. Never earlier than the mount.
  const [mountedAt] = React.useState(Date.now);
  const now = Math.max(useListClock(), mountedAt);
  const text = form === "long" ? relativeLong(at, now) : relativeShort(at, now);
  if (text === null) {
    return fallback === null ? null : (
      <span className={className} data-testid={testId} {...data}>
        {fallback}
      </span>
    );
  }
  const lines = dates ?? [{ label: "", at }];
  const iso = typeof at === "number" ? new Date(at).toISOString() : (at as string);
  return (
    <TooltipLayer content={<ExactDates lines={lines} />}>
      <time className={cx("d-reldate", className)} dateTime={iso} tabIndex={focusable ? 0 : undefined} data-testid={testId} {...data}>
        {text}
      </time>
    </TooltipLayer>
  );
}
