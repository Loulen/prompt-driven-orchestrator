import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { EditorNodeDef, EditorPipelineDef } from "../pipeline/model/pipeline";

/**
 * Pipelines in few words, for the scenarios: `flow([agent("a"), end()], ["a.out>end.result"])`,
 * and back: `docLines` writes one line per element with every key it carries, `changes` only the
 * lines that came (`+`) and went (`-`). What a gesture should not have touched shows too.
 */
export const node = (id: string, over: Partial<EditorNodeDef> = {}): EditorNodeDef => ({
  id,
  name: id.toUpperCase(),
  type: "agent",
  inputs: [],
  outputs: [{ name: "out" }],
  interactive: false,
  view: { x: 0, y: 0 },
  ...over,
});
export const outputs = (...names: string[]) => names.map((name) => ({ name }));
export const start = (over: Partial<EditorNodeDef> = {}) => node("start", { name: "Start", type: "start", outputs: outputs("prompt"), ...over });
export const end = (over: Partial<EditorNodeDef> = {}) => node("end", { name: "End", type: "end", inputs: outputs("result"), outputs: [], ...over });

/** `a.out>b.in`, or `a.out+notes>b.in` for an edge that carries two outputs. */
export function wire(text: string, over: Partial<EdgeDef> = {}): EdgeDef {
  const [from, to] = text.split(">").map((side) => side.split("."));
  const ports = from[1].split("+");
  const source = ports.length > 1 ? { node: from[0], ports } : { node: from[0], port: ports[0] };
  return { source, target: { node: to[0], port: to[1] }, ...over } as EdgeDef;
}
export const flow = (nodes: EditorNodeDef[] = [], edges: (string | EdgeDef)[] = [], over: Partial<EditorPipelineDef> = {}): EditorPipelineDef => ({
  name: "flow",
  version: "1.0",
  variables: {},
  nodes,
  edges: edges.map((e) => (typeof e === "string" ? wire(e) : e)),
  ...over,
});

const sorted = (value: unknown): unknown => {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return Array.isArray(value) ? value.map(sorted) : value;
  return Object.fromEntries(Object.entries(value).sort(([a], [b]) => (a < b ? -1 : 1)).map(([k, v]) => [k, sorted(v)]));
};
/** What an element says besides, in the order of the alphabet; a `null` is a key it does not have, `{}` the settings of no harness. */
const rest = (value: object) => {
  const kept = Object.fromEntries(Object.entries(value).filter(([k, v]) => v != null && !(k === "harnesses" && Object.keys(v as object).length === 0)));
  return Object.keys(kept).length ? ` ${JSON.stringify(sorted(kept))}` : "";
};
const spot = (view?: { x: number; y: number } | null) => (view ? ` @${view.x},${view.y}` : "");
const ports = (list: { name: string }[]) => list.map(({ name, ...more }) => name + rest(more)).join("+");

export function docLines(p: EditorPipelineDef): string[] {
  const { nodes, edges, loops, notes, ...meta } = p;
  return [
    ...Object.entries(meta).filter(([, v]) => v != null).map(([k, v]) => `${k}: ${JSON.stringify(sorted(v))}`),
    ...nodes.map(({ id, name, type, inputs, outputs: outs, interactive, view, ...more }) =>
      `${id} ${type} ${name}${spot(view)}${inputs.length ? ` in ${ports(inputs)}` : ""}${outs.length ? ` out ${ports(outs)}` : ""}${interactive ? " interactive" : ""}${rest(more)}`),
    ...edges.map(({ source, target, ...more }) => {
      const { node: from, port, ports: several, ...odd } = source as { node: string; port?: string; ports?: string[] };
      return `${from}.${several ? several.join("+") : port}>${target.node}.${target.port}${rest(odd)}${rest(more)}`;
    }),
    ...(loops ?? []).map(({ id, kind, members, ...more }) => `loop ${id} ${kind} ${members.join(",")}${rest(more)}`),
    ...(notes ?? []).map(({ id, content, view, ...more }) => `note ${id}${spot(view)} ${JSON.stringify(content)}${rest(more)}`),
  ];
}

/** The lines `after` lacks (`-`), then the lines it brings (`+`), and its order when only that moved. */
export function changes(before: EditorPipelineDef, after: EditorPipelineDef): string[] {
  const [was, now] = [docLines(before), docLines(after)];
  const found = [...was.filter((l) => !now.includes(l)).map((l) => `- ${l}`), ...now.filter((l) => !was.includes(l)).map((l) => `+ ${l}`)];
  return found.length === 0 && was.join() !== now.join() ? ["order", ...now] : found;
}
