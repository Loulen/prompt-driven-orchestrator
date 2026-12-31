import { createLibrary, createParser, defineComponent } from "@openuidev/react-lang";
import { z } from "zod/v4";
import InjectedArchitecture from "./InjectedArchitecture";
import type { FormField } from "../../../model/formReply";
import InjectedForm from "./InjectedForm";
import InjectedTable from "./InjectedTable";
import { CHART_KINDS, isDrawable, MAX_PIE_SLICES, MAX_SERIES, type ChartSpec } from "../../../model/chartData";
import { lazyView } from "../../../../shared/lib/lazyView";

const InjectedChart = lazyView(() => import("./InjectedChart"));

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


const formField = z.object({
  name: z.string().describe("Short key the answer is reported under, e.g. env"),
  label: z.string().describe("What the person reads next to the field"),
  type: z.enum(["text", "choice", "check"]).describe("text: a short free answer; choice: pick from options; check: a yes/no box"),
  options: z.array(z.string()).optional().describe("The choices, for type choice"),
  multiple: z.boolean().optional().describe("Several options can be picked, for type choice"),
  required: z.boolean().optional().describe("Must be filled (a check must be ticked) before sending"),
});

/** The fields as the pure side reads them; a choice without options is not a field. */
export function toFormFields(raw: readonly z.infer<typeof formField>[]): FormField[] {
  const seen = new Set<string>();
  const out: FormField[] = [];
  for (const f of raw) {
    if (seen.has(f.name) || (f.type === "choice" && !(f.options && f.options.length > 0))) continue;
    seen.add(f.name);
    const required = f.required === true;
    if (f.type === "choice") out.push({ kind: "choice", name: f.name, label: f.label, options: f.options ?? [], multiple: f.multiple === true, required });
    else out.push({ kind: f.type, name: f.name, label: f.label, required });
  }
  return out;
}

export const Form = defineComponent({
  name: "Form",
  description:
    "A short form the person fills in and submits; the answer comes back to you as their next message, « Form reply: name: value · … ». Use it to ask a few precise questions (a choice, a yes/no, a short text) instead of a long text question.",
  props: z.object({
    fields: z.array(formField).describe("One object per field, in the order shown"),
    title: z.string().optional().describe("Short caption above the form"),
    submitLabel: z.string().optional().describe("Text of the send button, default Submit"),
  }),
  component: ({ props }) => {
    const fields = toFormFields(props.fields);
    return fields.length > 0 ? <InjectedForm fields={fields} title={props.title} submitLabel={props.submitLabel} /> : null;
  },
});


export const Chart = defineComponent({
  name: "Chart",
  description:
    "A chart: bars, lines, a pie or scatter points. `labels` are the x categories (the slices of a pie, numeric x values of a scatter); each series has one value per label. A pie reads only its first series. Use it to show a trend or a share.",
  props: z.object({
    kind: z.enum(CHART_KINDS).describe("bar, line, pie or scatter"),
    labels: z.array(z.string()).describe(`One label per value, up to ${MAX_PIE_SLICES} for a pie`),
    series: z.array(z.object({ name: z.string(), values: z.array(z.number()) })).describe(`One entry per series, up to ${MAX_SERIES}`),
    title: z.string().optional().describe("Short caption above the chart"),
  }),
  component: ({ props }) => <InjectedChart spec={props as ChartSpec} />,
});

export const injectedLibrary = createLibrary({ components: [Table, Chart, Form, Architecture], root: "Table" });

const parser = createParser(injectedLibrary.toJSONSchema(), injectedLibrary.root);

type Parsed = ReturnType<typeof parser.parse>;

/** The block's parse when PDO renders it, else `null`. */
function renderedRoot(source: string): NonNullable<Parsed["root"]> | null {
  try {
    const r = parser.parse(source);
    if (r.root === null || r.meta.incomplete || r.meta.errors.length > 0 || r.meta.unresolved.length > 0) return null;
    // A chart whose data cannot be drawn (empty, ragged, not finite) stays text.
    if (r.root.typeName === "Chart" && !isDrawable(r.root.props as unknown as ChartSpec)) return null;
    return r.root;
  } catch {
    return null;
  }
}

/**
 * Whether PDO renders the block: it parses to a complete, error-free
 * component of the catalogue. Anything else (invalid, partial, unknown
 * component, no root) degrades to text.
 */
export function isRenderable(source: string): boolean {
  return renderedRoot(source) !== null;
}

/** The kinds of component of the catalogue, as a frame names them. */
export type InjectedKind = "Table" | "Chart" | "Form" | "Architecture";

/** What a frame's header says of a renderable block: its kind and its caption. */
export interface BlockHead {
  kind: InjectedKind;
  title: string | null;
}

const KINDS: readonly InjectedKind[] = ["Table", "Chart", "Form", "Architecture"];

/** The kind and caption of a renderable block, `null` for a block that stays text. */
export function blockHead(source: string): BlockHead | null {
  const root = renderedRoot(source);
  const kind = KINDS.find((k) => k === root?.typeName);
  if (!root || !kind) return null;
  const title = (root.props as { title?: unknown }).title;
  return { kind, title: typeof title === "string" && title.trim() !== "" ? title : null };
}
