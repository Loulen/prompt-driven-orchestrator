import { createLibrary, createParser, defineComponent } from "@openuidev/react-lang";
import { z } from "zod/v4";
import InjectedArchitecture from "./InjectedArchitecture";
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

const text = (what: string) => z.string().describe(what);

export const Architecture = defineComponent({
  name: "Architecture",
  description:
    "An interactive architecture or flow diagram: nested groups, nodes and typed edges. Give structure only, never coordinates: the layout is automatic. Clicking a part shows its detail and lets the reader ask about it. Use it to explain how parts of a system relate.",
  props: z.object({
    nodes: z
      .array(
        z.object({
          id: text("Unique id, referenced by edges"),
          title: text("Short name"),
          description: text("One sentence").optional(),
          bullets: z.array(z.string()).optional().describe("Short facts or figures"),
          badges: z.array(z.string()).optional().describe("Small tags such as an owner"),
          status: z.enum(["exists", "new", "adapt", "event", "external"]).optional().describe("Whether it exists, is to build, to adapt, is an event or is external"),
          group: text("Id of the group holding it").optional(),
        }),
      )
      .describe("The boxes of the diagram"),
    edges: z
      .array(
        z.object({
          from: text("Id of a node or group"),
          to: text("Id of a node or group"),
          label: text("Short label on the arrow").optional(),
          kind: z.enum(["call", "event", "return", "optional"]).optional().describe("Defaults to call"),
        }),
      )
      .optional()
      .describe("Arrows between nodes or groups"),
    groups: z
      .array(
        z.object({
          id: text("Unique id"),
          title: text("Name of the group"),
          parent: text("Id of the group holding it, for nesting").optional(),
          count: z.number().optional().describe("A count shown next to the title"),
        }),
      )
      .optional()
      .describe("Boxes that hold nodes or other groups"),
    title: text("Short caption above the diagram").optional(),
  }),
  component: ({ props }) => <InjectedArchitecture nodes={props.nodes} edges={props.edges} groups={props.groups} title={props.title} />,
});

export const injectedLibrary = createLibrary({ components: [Table, Architecture], root: "Table" });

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
