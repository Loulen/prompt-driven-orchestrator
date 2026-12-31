/**
 * What a node does when one of its inputs never comes: start without it, or be
 * skipped (`required: true` on the input, ADR-0011). Here is which inputs that
 * choice changes something for, and how it is written.
 */
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { PortDef } from "../../shared/generated/PortDef";
import { carries, carriedPorts, emergentInputs } from "../../lib/edgePorts";
import { isLoopReentry, loopEntry } from "../../lib/loopRegions";
import type { EditorPipelineDef } from "./pipeline";

type Graph = Pick<EditorPipelineDef, "nodes" | "edges" | "loops">;

const hasClause = (e: EdgeDef) => e.when != null && Object.keys(e.when).length > 0;

/**
 * Does `edge` come from a node that only runs after its target? It brings nothing
 * before the target's second run, so it neither holds nor skips it. Mirrors the
 * daemon's `feeds_back` (`scheduler/required_input.rs`).
 */
function feedsBack({ edges, loops = [] }: Graph, edge: EdgeDef): boolean {
  const [source, target] = [edge.source.node, edge.target.node];
  if (source === target || isLoopReentry(edges, loops, edge)) return true;
  const shared = loops.find((r) => r.kind === "bounded" && r.members.includes(source) && r.members.includes(target));
  const entry = shared && loopEntry(edges, shared);
  const seen = new Set([source]);
  for (const id of seen) {
    const feeders = edges.filter((e) => e.target.node === id).map((e) => e.source.node);
    if (id === entry || (!shared && feeders.length === 0)) return false;
    for (const from of feeders) if (from !== target && (!shared || shared.members.includes(from))) seen.add(from);
  }
  return true;
}

/**
 * The inputs of `nodeId` that may never come while another one starts the node:
 * those behind a condition, or from a node that may itself be skipped. For any other
 * input the choice changes nothing.
 */
export function inputsThatMayMiss(pipeline: Graph, nodeId: string): Set<string> {
  const { nodes, edges, loops = [] } = pipeline;
  const nodeOf = (id: string) => nodes.find((n) => n.id === id);
  // A node on demand is not waited for, and neither starts nor skips anything (ADR-0086).
  const feeding = (id: string) =>
    edges.filter((e) => e.target.node === id && !nodeOf(e.source.node)?.on_demand && !feedsBack(pipeline, e));
  // The exits of a collection fire together, whatever their condition says.
  const leavesCollection = (e: EdgeDef) =>
    loops.some((r) => r.kind === "collection" && r.members.includes(e.source.node) && !r.members.includes(e.target.node));

  const skippable = new Map<string, boolean>();
  function mayBeSkipped(id: string): boolean {
    const known = skippable.get(id);
    if (known !== undefined) return known;
    skippable.set(id, false); // A cycle no loop covers: what leads back to a node does not skip it.
    const incoming = feeding(id);
    const required = nodeOf(id)?.inputs.filter((p) => p.required) ?? [];
    const answer = mayAllMiss(incoming) || required.some((p) => mayAllMiss(bringing(incoming, p.name)));
    skippable.set(id, answer);
    return answer;
  }
  /** May none of `incoming` be taken? One edge that is always taken is enough. */
  function mayAllMiss(incoming: EdgeDef[]): boolean {
    const isSure = (e: EdgeDef) => {
      if (mayBeSkipped(e.source.node)) return false;
      if (leavesCollection(e)) return true;
      if (e.limit || hasClause(e)) return false;
      if (!e.else) return true;
      // An `else` is the way left when its sisters are not taken: with all of them here, one comes.
      const isSister = (s: EdgeDef) =>
        s.source.node === e.source.node && hasClause(s) && carriedPorts(e.source).some((p) => carries(s.source, p));
      return edges.filter(isSister).every((s) => incoming.includes(s));
    };
    return incoming.length > 0 && !incoming.some(isSure);
  }

  const incoming = feeding(nodeId);
  const names = new Set(incoming.flatMap((e) => emergentInputs(e).map((i) => i.input)));
  if (names.size < 2 || nodeOf(nodeId)?.on_demand) return new Set();
  return new Set([...names].filter((name) => mayAllMiss(bringing(incoming, name))));
}

const bringing = (incoming: EdgeDef[], input: string) =>
  incoming.filter((e) => emergentInputs(e).some((i) => i.input === input));

/** Does the pipeline say to skip the node when `input` never comes? */
export function isRequired(inputs: readonly PortDef[], input: string): boolean {
  return inputs.some((p) => p.name === input && p.required === true);
}

/**
 * `inputs` with that choice made for `input`. The default is the absence of the
 * field: a declaration that said nothing else goes with it. One written again is the
 * one the daemon serves, defaults spelled out, in the `order` of the node's inputs:
 * the shared draft compares the two as they are, so the saved choice is no change.
 */
export function withRequired(inputs: PortDef[], input: string, required: boolean, order: string[] = []): PortDef[] {
  if (isRequired(inputs, input) === required) return inputs;
  if (required) {
    if (inputs.some((p) => p.name === input)) return inputs.map((p) => (p.name === input ? { ...p, required: true } : p));
    const following = order.slice(order.indexOf(input) + 1);
    const next = inputs.findIndex((p) => following.includes(p.name));
    const at = next < 0 ? inputs.length : next;
    return inputs.toSpliced(at, 0, { name: input, port_type: "markdown", frontmatter: null, required: true });
  }
  return inputs.flatMap((port) => {
    if (port.name !== input) return [port];
    const rest = { ...port };
    delete rest.required;
    // The daemon spells the default type out.
    const says = ([key, value]: [string, unknown]) => value != null && key !== "name" && value !== "markdown";
    return Object.entries(rest).some(says) ? [rest] : [];
  });
}
