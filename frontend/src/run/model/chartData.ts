export const CHART_KINDS = ["bar", "line", "pie", "scatter"] as const;
export type ChartKind = (typeof CHART_KINDS)[number];

export interface ChartSeries {
  name: string;
  values: number[];
}

export interface ChartSpec {
  kind: ChartKind;
  labels: string[];
  series: ChartSeries[];
  title?: string;
}

/** Most slices a pie can carry and stay legible on a phone. */
export const MAX_PIE_SLICES = 8;
/** Most series the palette tells apart. */
export const MAX_SERIES = 6;

/**
 * Whether a chart the agent described can be drawn: one value per label in
 * every series, finite numbers, at least one label. A pie reads its first
 * series only, with positive values. A scatter takes numeric labels as the x
 * axis. Anything else is not drawn: the block stays as the agent's text.
 */
export function isDrawable(spec: ChartSpec): boolean {
  const { kind, labels, series } = spec;
  if (labels.length === 0 || series.length === 0 || series.length > MAX_SERIES) return false;
  for (const s of series) {
    if (s.values.length !== labels.length || !s.values.every(Number.isFinite)) return false;
  }
  if (kind === "pie") {
    return labels.length <= MAX_PIE_SLICES && series[0].values.every((v) => v >= 0) && series[0].values.some((v) => v > 0);
  }
  if (kind === "scatter") return labels.every((l) => l.trim() !== "" && Number.isFinite(Number(l)));
  return true;
}

/** Rows for recharts: `{ label, [series name]: value }`, or `{ x, [name]: y }` for a scatter. */
export function toRows(spec: ChartSpec): Record<string, string | number>[] {
  return spec.labels.map((label, i) => {
    const row: Record<string, string | number> = { label };
    spec.series.forEach((s, si) => {
      row[`s${si}`] = s.values[i];
    });
    if (spec.kind === "scatter") row.x = Number(label);
    return row;
  });
}
