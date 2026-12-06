import { createLibrary, createParser, defineComponent } from "@openuidev/react-lang";
import { z } from "zod/v4";
import InjectedTable from "./InjectedTable";
import InjectedChart from "./InjectedChart";
import { CHART_KINDS, isDrawable, type ChartSpec } from "../../../model/chartData";

/**
 * The closed catalogue of injected components (ADR draft « Les composants
 * injectés sont décrits en OpenUI Lang »). Only components defined here
 * render; nothing the agent writes is ever run (ADR-0028).
 */
export const Table = defineComponent({
  name: "Table",
  description: "A table the reader can sort by clicking a column header. Use it to compare items or list records.",
  props: z.object({
    columns: z.array(z.string()).describe("Column headers"),
    rows: z.array(z.array(z.union([z.string(), z.number()]))).describe("One array of cells per row, in column order"),
    title: z.string().optional().describe("Short caption above the table"),
  }),
  component: ({ props }) => <InjectedTable columns={props.columns} rows={props.rows} title={props.title} />,
});

export const Chart = defineComponent({
  name: "Chart",
  description:
    "A chart: bars, lines, a pie or scatter points. `labels` are the x categories (the slices of a pie, numeric x values of a scatter); each series has one value per label. A pie reads only its first series. Use it to show a trend or a share.",
  props: z.object({
    kind: z.enum(CHART_KINDS).describe("bar, line, pie or scatter"),
    labels: z.array(z.string()).describe("One label per value"),
    series: z.array(z.object({ name: z.string(), values: z.array(z.number()) })).describe("One entry per series, up to 6"),
    title: z.string().optional().describe("Short caption above the chart"),
  }),
  component: ({ props }) => <InjectedChart spec={props as ChartSpec} />,
});

export const injectedLibrary = createLibrary({ components: [Table, Chart], root: "Table" });

const parser = createParser(injectedLibrary.toJSONSchema(), injectedLibrary.root);

/**
 * Whether PDO renders the block: it parses to a complete, error-free
 * component of the catalogue. Anything else (invalid, partial, unknown
 * component, no root) degrades to text.
 */
export function isRenderable(source: string): boolean {
  try {
    const r = parser.parse(source);
    if (r.root === null || r.meta.incomplete || r.meta.errors.length > 0 || r.meta.unresolved.length > 0) return false;
    // A chart whose data cannot be drawn (empty, ragged, not finite) stays text.
    return r.root.typeName !== "Chart" || isDrawable(r.root.props as unknown as ChartSpec);
  } catch {
    return false;
  }
}
