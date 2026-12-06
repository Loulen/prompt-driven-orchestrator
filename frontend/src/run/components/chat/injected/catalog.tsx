import { createLibrary, createParser, defineComponent } from "@openuidev/react-lang";
import { z } from "zod/v4";
import InjectedTable from "./InjectedTable";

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

export const injectedLibrary = createLibrary({ components: [Table], root: "Table" });

const parser = createParser(injectedLibrary.toJSONSchema(), injectedLibrary.root);

/**
 * Whether PDO renders the block: it parses to a complete, error-free
 * component of the catalogue. Anything else (invalid, partial, unknown
 * component, no root) degrades to text.
 */
export function isRenderable(source: string): boolean {
  try {
    const r = parser.parse(source);
    return r.root !== null && !r.meta.incomplete && r.meta.errors.length === 0 && r.meta.unresolved.length === 0;
  } catch {
    return false;
  }
}
