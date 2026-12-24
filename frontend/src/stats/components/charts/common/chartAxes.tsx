import { CartesianGrid, XAxis, YAxis } from "recharts";
import { axisProps, bucketLabel, type ChartColors } from "./chartTheme";

/** The bars' common grid and axes: hairlines, mono ticks, dates as « 1 Oct ». */
export function chartAxes(colors: ChartColors, allowDecimals: boolean) {
  const axis = axisProps(colors);
  return [
    <CartesianGrid key="grid" stroke={colors.grid} strokeDasharray="2 3" vertical={false} />,
    <XAxis key="x" dataKey="bucket" {...axis} tickFormatter={bucketLabel} minTickGap={16} />,
    <YAxis key="y" allowDecimals={allowDecimals} {...axis} width={44} />,
  ];
}

