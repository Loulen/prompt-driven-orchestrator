/**
 * What the sections of the canvas inspectors hand over (ADR-0081):
 * `node/config` (the node the inspector shows, with its Node-tier skills since
 * API 0.41) and `pipeline/config` (the template of Pipeline info).
 * Re-exported by `contract.ts`.
 */

import type { EntityContext, LocationContext } from "./contract";

/** `node/config`: the node of a pipeline the inspector shows. */
export interface NodeConfigContext extends LocationContext {
  entity: EntityContext;
  pipeline: { id: string; name: string };
  /** The inspector shows a node of a Run: nothing may change. */
  readOnly: boolean;
  /**
   * Since 0.41: the skills of the node's **Node tier** (id, name), in its
   * selection's order; `[]` when it selects none. Never the instance, Projet
   * or Run tiers. On a node of a Run, the ones frozen at spawn once its
   * NodeRun spawned, the node's own before. Follows the edits of the
   * inspector's Skills.
   */
  skills: NodeConfigSkill[];
}

/** A skill of the Node tier of `node/config` (as the node stores it). */
export interface NodeConfigSkill {
  id: string;
  name: string;
}

/** `pipeline/config`: the template the Info tab of Pipeline info shows. */
export interface PipelineConfigContext extends LocationContext {
  entity: EntityContext;
}
