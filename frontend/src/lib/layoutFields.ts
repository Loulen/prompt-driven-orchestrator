import type { PortDef } from "../shared/generated/PortDef";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { NoteDef } from "../shared/generated/NoteDef";
import type { EditorNodeDef, EditorPipelineDef } from "../pipeline/model/pipeline";

/**
 * Single owner (#355) of the emit-surface taxonomy: for every scope
 * `pipelineToYamlObject` emits, which keys are SEMANTIC (part of the pipeline's
 * meaning — compared behind the library synced/diverged star) vs LAYOUT (canvas
 * presentation — persisted in the file so a shared workflow keeps its positions,
 * pinned routes, arrow sides and notes, but excluded from the semantic diff).
 *
 * The invariant, enforced by `layoutFields.test.ts`, is per scope:
 *
 *     Object.keys(emitted[scope])  ==  SEMANTIC_FIELDS[scope] ∪ LAYOUT_FIELDS[scope]
 *
 * Add a field to the serializer (`lib/serializePipeline.ts` pipelineToYamlObject)
 * → classify it here, or the exhaustiveness guard in `layoutFields.test.ts`
 * fails (vitest, run by the CI's frontend job and by `make test`).
 *
 * `LAYOUT_FIELDS` has a runtime consumer (`stripLayout`, used by
 * `comparablePipelineObject`). `SEMANTIC_FIELDS` has NO runtime consumer — the
 * emitter already includes every field; this half exists only to make the
 * guard's set-equality exact. Do NOT build a "keep only semantic" path from it.
 *
 * Each array is written `satisfies (keyof X)[]` so renaming or removing a listed
 * type field fails `tsc` (a compile-time tripwire that backs the runtime guard).
 */
export type SerializerScope =
  | "pipeline"
  | "node"
  | "inputPort"
  | "outputPort"
  | "edge"
  | "loopRegion"
  | "note";

export const SEMANTIC_FIELDS: Record<SerializerScope, readonly string[]> = {
  // ADR-0086: `wait_for_started_nodes` is SEMANTIC — it changes when a Run ends.
  pipeline: ["name", "version", "prompt_required", "wait_for_started_nodes", "variables", "nodes", "edges", "loops"] satisfies (keyof EditorPipelineDef)[],
  // #550/ADR-0046: the harness axis replaces the flat `model`/`effort` (#296/#424)
  // the serializer used to emit. `pin_harness` and the per-harness `harnesses` map
  // are SEMANTIC — they change what runs the node and how — so they belong in the
  // pipeline diff and the library content hash. What is load-bearing is their
  // ABSENCE from LAYOUT_FIELDS.node: that is what keeps `stripLayout` from dropping
  // them.
  // #653/ADR-0060: `isolated_worktree` is SEMANTIC — moving a node between the
  // Run worktree and one of its own changes what the pipeline does, so the
  // library star and the pipeline diff must both see it.
  // #669/ADR-0062: `skills` is SEMANTIC — the skills a node carries change what
  // its NodeRun works with, so a selection edit versions the pipeline.
  // #723/ADR-0064: `orchestrator` is SEMANTIC for the same reason the backend's
  // NodeProjection already says — it changes the node's completion contract,
  // its prompt at spawn and its skills.
  // #915: `auto_fail` (the node's override of the Run's auto-fail) and a port's
  // `required` are SEMANTIC: they change how the node completes or fails. The
  // generated types revealed the serializer used to drop both.
  // ADR-0086: `on_demand` is SEMANTIC — it decides whether the runtime
  // launches the node at all.
  // ADR-0089: `live_artifacts` and `free_live_artifacts` are SEMANTIC — they
  // change what the node is told to publish.
  // CORE-382: `env` is SEMANTIC — the node layer of the declared variables
  // changes what its sessions receive.
  // The Modèle d'interface (`interface_template`) is SEMANTIC: it changes the
  // page the node's agent starts from and the prompt it receives.
  node: ["id", "name", "type", "interactive", "agent_choice", "skills", "pin_harness", "harnesses", "provisioning", "env", "max_iter", "isolated_worktree", "orchestrator", "on_demand", "free_live_artifacts", "live_artifacts", "interface_template", "auto_fail", "inputs", "outputs"] satisfies (keyof EditorNodeDef)[],
  // A port has no side (where a wire leaves and lands is the edge's layout:
  // `source_anchor`, `target_anchor`, `target_side`) nor accumulation flag
  // (`repeated` belongs to the edge).
  inputPort: ["name", "required", "port_type", "frontmatter"] satisfies (keyof PortDef)[],
  outputPort: ["name", "required", "port_type", "frontmatter", "when", "instructions"] satisfies (keyof PortDef)[],
  // `repeated` (#149): the accumulation across iterations, which only the edge
  // carries.
  edge: ["source", "target", "reason", "when", "else", "limit", "repeated"] satisfies (keyof EdgeDef)[],
  loopRegion: ["id", "kind", "members", "max_iter", "max_cost_usd", "over"] satisfies (keyof LoopRegion)[],
  note: [], // the whole `notes` block is layout — no semantic note field
};

export const LAYOUT_FIELDS: Record<SerializerScope, readonly string[]> = {
  // #877 / ADR-0076: the wiring-grid size is canvas presentation — two pipelines
  // that differ only in it compare equal behind the library star.
  pipeline: ["notes", "grid_size"] satisfies (keyof EditorPipelineDef)[],
  node: ["view"] satisfies (keyof EditorNodeDef)[],
  inputPort: [],
  outputPort: [],
  // #844: `source_anchor`/`target_anchor` say WHERE on a card's border a wire
  // leaves and lands — presentation, exactly like `target_side` beside them.
  // #845: the two label positions, the output-label toggle and the draw order
  // are canvas presentation like the routing above them — two pipelines that
  // differ only in these compare equal behind the library star.
  edge: [
    "mode",
    "waypoints",
    "target_side",
    "source_anchor",
    "target_anchor",
    "show_output_labels",
    "output_label_pos",
    "condition_label_pos",
    "below_nodes",
  ] satisfies (keyof EdgeDef)[],
  loopRegion: [],
  // GUARD-ONLY: the strip drops the whole `notes` block via LAYOUT_FIELDS.pipeline
  // and never descends into a note (ADR-0018 R1 — notes are whole-block layout).
  // These are listed only so the exhaustiveness guard covers the note scope too.
  note: ["id", "content", "view"] satisfies (keyof NoteDef)[],
};

/**
 * Reduce a serialized pipeline to its semantic core by removing every LAYOUT
 * field. MUTATES and returns `obj`.
 *
 * Intended to be fed the fresh, throwaway output of `pipelineToYamlObject` (a new
 * object graph per call — `nodes`/`edges`/`notes` are all new `.map(...)` arrays),
 * so in-place deletion is safe and avoids a deep clone on the star-divergence
 * path. Do NOT pass a shared/persisted object. Only top-level KEYS are removed —
 * `delete node.view` unlinks the copied reference; it never mutates the shared
 * `view` object.
 *
 * Consumes LAYOUT_FIELDS at the scopes that actually appear in the compared
 * structure (pipeline/node/edge). Ports and loop regions have no layout fields;
 * notes are removed wholesale at pipeline scope (`notes`), so the strip never
 * descends into node/loop/note internals.
 */
export function stripLayout(obj: Record<string, unknown>): Record<string, unknown> {
  for (const k of LAYOUT_FIELDS.pipeline) delete obj[k]; // notes (whole block), grid_size

  const nodes = obj.nodes;
  if (Array.isArray(nodes)) {
    for (const node of nodes as Record<string, unknown>[]) {
      for (const k of LAYOUT_FIELDS.node) delete node[k]; // view
    }
  }
  const edges = obj.edges;
  if (Array.isArray(edges)) {
    for (const edge of edges as Record<string, unknown>[]) {
      // mode, waypoints, target_side, source_anchor, target_anchor, and the
      // #845 label/draw-order fields
      for (const k of LAYOUT_FIELDS.edge) delete edge[k];
    }
  }
  return obj;
}
