import { useCssColor } from "../../../../hooks/useCssColor";

/** The colours recharts takes as props, resolved. */
export interface ChartColors {
  runs: string;
  errors: string;
  fires: string;
  grid: string;
  axis: string;
  cursor: string;
}

/**
 * Chart colours (#759), read again on a switch of Theme, of mode or of status
 * palette (`useCssColor`): recharts bakes them into props, nothing re-themes on
 * its own. The type of the ticks comes from the sheet (`.sx-chart`), never from
 * a prop.
 */
export function useChartColors(): ChartColors {
  const color = useCssColor();
  return {
    runs: color("--color-st-running"),
    errors: color("--color-st-failed"),
    fires: color("--color-st-done"),
    grid: color("--line-soft"),
    axis: color("--line"),
    cursor: color("--hover"),
  };
}

/** What every axis of Stats takes. */
export function axisProps(colors: ChartColors) {
  return { stroke: colors.axis, tickLine: false };
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** A day bucket (`2026-10-01`) as « 1 Oct »; a week or a month bucket as is. */
export function bucketLabel(bucket: string): string {
  const day = /^(\d{4})-(\d{2})-(\d{2})$/.exec(bucket);
  if (!day) return bucket;
  return `${Number(day[3])} ${MONTHS[Number(day[2]) - 1] ?? day[2]}`;
}
