import type { ActiveSkill } from "../../shared/generated/ActiveSkill";
import type { SkillRef } from "../../shared/generated/SkillRef";

/**
 * The skills of a node's **Node tier** (ADR-0062), as the `node/config`
 * sections receive them: the ones frozen at spawn when its NodeRun spawned
 * (only those the Node tier selected, under their name at spawn), otherwise
 * the node's own selection. Never the instance, Projet or Run tiers.
 */
export function nodeTierSkills(
  own: SkillRef[] | undefined,
  frozen: ActiveSkill[] | null | undefined,
): SkillRef[] {
  if (frozen != null) {
    return frozen.filter((skill) => skill.tiers.includes("node")).map(({ id, name }) => ({ id, name }));
  }
  return (own ?? []).map(({ id, name }) => ({ id, name }));
}
