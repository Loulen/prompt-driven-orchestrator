/**
 * The extension sections of the canvas inspectors (ADR-0081, #31): `node/config`
 * after a node's Outputs, `pipeline/config` after a template's Stats in the Info
 * tab of Pipeline info (#948). Each is headed like the host's own sections;
 * nothing without a contribution.
 * The inspectors save as they edit: these sections save the way their
 * extension decides.
 */

import { useMemo } from "react";
import ExtensionSections from "../../shared/extensions/ExtensionSections";
import type { NodeConfigContext, PipelineConfigContext } from "../../shared/extensions/contract";
import type { Attributes } from "../../shared/extensions/attributes";
import type { ActiveSkill } from "../../shared/generated/ActiveSkill";
import type { SkillRef } from "../../shared/generated/SkillRef";
import { nodeTierSkills } from "../model/nodeTierSkills";
import { inspectorSection } from "./inspectorSection";

export function NodeConfigSections({
  nodeId,
  nodeName,
  pipelineId,
  pipelineName,
  readOnly,
  ownSkills,
  frozenSkills,
}: {
  nodeId: string;
  nodeName: string | null;
  pipelineId: string;
  pipelineName: string;
  readOnly: boolean;
  /** The node's Node-tier selection, as edited. */
  ownSkills: SkillRef[] | undefined;
  /** On a node of a Run: the skills its NodeRun was frozen with at spawn, if it spawned. */
  frozenSkills?: ActiveSkill[] | null;
}) {
  // Keyed on the content: a Run's refresh hands a new NodeState at each tick,
  // the sections re-render only when the skills change.
  const derived = nodeTierSkills(ownSkills, frozenSkills);
  const skillsKey = JSON.stringify(derived);
  // eslint-disable-next-line react-hooks/exhaustive-deps -- `skillsKey` is `derived`'s content.
  const skills = useMemo(() => derived, [skillsKey]);
  const extra = useMemo(
    () => ({
      entity: { kind: "node", id: nodeId, attributes: {}, ...(nodeName ? { name: nodeName } : {}) },
      pipeline: { id: pipelineId, name: pipelineName },
      readOnly,
      skills,
    }),
    [nodeId, nodeName, pipelineId, pipelineName, readOnly, skills],
  );
  return (
    <ExtensionSections<NodeConfigContext> location="node/config" extra={extra} wrap={inspectorSection} />
  );
}

export function PipelineConfigSections({
  pipelineId,
  pipelineName,
  attributes,
}: {
  pipelineId: string;
  pipelineName: string;
  attributes: Attributes | undefined;
}) {
  const extra = useMemo(
    () => ({
      entity: { kind: "pipeline", id: pipelineId, name: pipelineName, attributes: attributes ?? {} },
    }),
    [pipelineId, pipelineName, attributes],
  );
  return (
    <ExtensionSections<PipelineConfigContext>
      location="pipeline/config"
      extra={extra}
      wrap={inspectorSection}
    />
  );
}
