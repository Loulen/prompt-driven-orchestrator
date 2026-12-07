import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Line,
  LineChart,
  Pie,
  PieChart,
  ResponsiveContainer,
  Scatter,
  ScatterChart,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { useState } from "react";
import { Table2 } from "lucide-react";
import { useTheme } from "../../../../hooks/useTheme";
import { IconButton } from "../../../../shared/ui/kit";
import { useComponentFrame } from "./frame";
import { FrameTools } from "./FrameTools";
import { CHART } from "../../../../stats/components/charts/common/chartTheme";
import { cssColor } from "../../../../lib/cssColor";
import { toRows, type ChartSpec } from "../../../model/chartData";

/** Series colours: the design system's status hues, read live so a theme switch repaints. */
const SERIES_TOKENS = [
  "--color-accent",
  "--color-st-done",
  "--color-st-await",
  "--color-st-failed",
  "--color-st-blocked",
  "--color-st-skipped",
] as const;
const PIE_TOKENS = [...SERIES_TOKENS, "--color-st-running", "--color-ink-2"] as const;

const fmt = (v: unknown): string => (typeof v === "number" ? v.toLocaleString("en-US", { maximumFractionDigits: 2 }) : String(v ?? ""));

interface TipItem {
  name?: string | number;
  value?: unknown;
  color?: string;
  dataKey?: string | number;
}

/** The value read on hover: the label, then one row per series with its swatch. */
function Tip({ active, payload, label }: { active?: boolean; payload?: readonly TipItem[]; label?: string | number }) {
  if (!active || !payload?.length) return null;
  return (
    <div className="inj-chart__tip" data-testid="injected-chart-tip">
      {label != null && label !== "" && <div className="inj-chart__tip-head">{String(label)}</div>}
      {payload.map((p, i) => (
        <div key={i} className="inj-chart__tip-row">
          <span className="inj-chart__swatch" style={{ backgroundColor: p.color }} aria-hidden="true" />
          <span>{String(p.name ?? "")}</span>
          <span className="inj-chart__num">{fmt(p.value)}</span>
        </div>
      ))}
    </div>
  );
}

/**
 * The injected chart: bars, lines, pie or scatter from one description. The
 * legend is HTML under the plot; hover shows a value, « Show the values »
 * (in the frame's header, CORE-482) lays them all out as a table, readable on
 * a phone where there is no hover. The plot is recharts, painted with the live
 * tokens.
 */
export default function InjectedChart({ spec }: { spec: ChartSpec }) {
  useTheme(); // recharts bakes colours into props: re-render on a theme switch
  const framed = useComponentFrame() !== null;
  const [showValues, setShowValues] = useState(false);
  const { kind, labels, series, title } = spec;
  const rows = toRows(spec);
  const colors = SERIES_TOKENS.map((t) => cssColor(t));
  const pieColors = PIE_TOKENS.map((t) => cssColor(t));
  const axis = { stroke: CHART.axis, tickLine: false, tick: { fill: cssColor("--text-2") } } as const;
  const margin = { top: 8, right: 20, bottom: 0, left: -12 };

  let plot: React.ReactElement;
  if (kind === "pie") {
    const data = labels.map((name, i) => ({ name, value: series[0].values[i] }));
    plot = (
      <PieChart>
        <Pie data={data} dataKey="value" nameKey="name" innerRadius="45%" outerRadius="80%" stroke="none" isAnimationActive={false}>
          {data.map((_, i) => (
            <Cell key={i} fill={pieColors[i % pieColors.length]} />
          ))}
        </Pie>
        <Tooltip content={<Tip />} />
      </PieChart>
    );
  } else if (kind === "scatter") {
    plot = (
      <ScatterChart margin={margin}>
        <CartesianGrid stroke={CHART.grid} />
        <XAxis type="number" dataKey="x" name="x" {...axis} />
        <YAxis type="number" dataKey="y" name="y" {...axis} />
        <Tooltip content={<Tip />} cursor={{ strokeDasharray: "3 3", stroke: CHART.axis }} />
        {series.map((s, si) => (
          <Scatter
            key={si}
            name={s.name}
            fill={colors[si]}
            isAnimationActive={false}
            data={labels.map((l, i) => ({ x: Number(l), y: s.values[i] }))}
          />
        ))}
      </ScatterChart>
    );
  } else if (kind === "bar") {
    plot = (
      <BarChart data={rows} margin={margin}>
        <CartesianGrid stroke={CHART.grid} vertical={false} />
        <XAxis dataKey="label" {...axis} />
        <YAxis {...axis} />
        <Tooltip content={<Tip />} cursor={{ fill: CHART.cursor }} />
        {series.map((s, si) => (
          <Bar key={si} dataKey={`s${si}`} name={s.name} fill={colors[si]} radius={[2, 2, 0, 0]} isAnimationActive={false} />
        ))}
      </BarChart>
    );
  } else {
    plot = (
      <LineChart data={rows} margin={margin}>
        <CartesianGrid stroke={CHART.grid} vertical={false} />
        <XAxis dataKey="label" {...axis} />
        <YAxis {...axis} />
        <Tooltip content={<Tip />} cursor={{ stroke: CHART.axis }} />
        {series.map((s, si) => (
          <Line key={si} dataKey={`s${si}`} name={s.name} stroke={colors[si]} strokeWidth={2} dot={{ r: 3 }} isAnimationActive={false} />
        ))}
      </LineChart>
    );
  }

  const legend =
    kind === "pie"
      ? labels.map((l, i) => ({ name: l, color: pieColors[i % pieColors.length] }))
      : series.map((s, i) => ({ name: s.name, color: colors[i] }));

  return (
    <figure className="inj-chart" data-framed={framed ? "" : undefined} data-testid="injected-chart" data-kind={kind}>
      {/* Framed, the bar is empty: its title is the frame's, its tool sits in the frame's header. */}
      <div className="inj-chart__bar" hidden={framed}>
        {title && !framed && <figcaption className="inj-chart__title">{title}</figcaption>}
        <FrameTools>
          <IconButton
            icon={Table2}
            label={showValues ? "Hide the values" : "Show the values"}
            size="sm"
            pressed={showValues}
            onClick={() => setShowValues((v) => !v)}
            data-testid="injected-chart-values-toggle"
          />
        </FrameTools>
      </div>
      <div className="inj-chart__plot">
        <ResponsiveContainer width="100%" height="100%">
          {plot}
        </ResponsiveContainer>
      </div>
      <ul className="inj-chart__legend" data-testid="injected-chart-legend">
        {legend.map((l, i) => (
          <li key={i}>
            <span className="inj-chart__swatch" style={{ backgroundColor: l.color }} aria-hidden="true" />
            {l.name}
          </li>
        ))}
      </ul>
      {showValues && (
        <div className="inj-chart__values">
          <table data-testid="injected-chart-values">
            <thead>
              <tr>
                <th>{kind === "scatter" ? "x" : ""}</th>
                {(kind === "pie" ? [series[0]] : series).map((s, i) => (
                  <th key={i}>{kind === "pie" ? "Value" : s.name}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {labels.map((l, ri) => (
                <tr key={ri}>
                  <th scope="row">{l}</th>
                  {(kind === "pie" ? [series[0]] : series).map((s, si) => (
                    <td key={si}>{fmt(s.values[ri])}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </figure>
  );
}
