import { useEffect, useMemo, useState } from "react";
import type { AgentProfile } from "../../shared/generated/AgentProfile";
import { inheritedChain, type InheritedChain, type InstanceFloor } from "../../settings/model/agentProfiles";
import { useMyAgentDefault } from "../../settings/store/useMyAgentDefault";
import { fetchProjects } from "../../workspace/api/projects";
import type { Project } from "../../workspace/model/project";
import { inheritedAgentText, type InheritedAgentText } from "../../run/model/inheritedAgent";

/**
 * What an agent Session hébergée inherits when its configuration names no harness,
 * model nor effort (CORE-381): the chain the daemon resolves at its opening and at
 * each relaunch — its Projet, the Défaut of whoever relaunches it (the caller), then
 * the instance.
 */
export function useHostedInherited(
  project: string | null,
  profiles: AgentProfile[],
  floor: InstanceFloor,
): { chain: InheritedChain; text: InheritedAgentText } {
  const { profileId: myDefault } = useMyAgentDefault();
  const [projects, setProjects] = useState<Project[]>([]);
  useEffect(() => {
    if (!project) return;
    let alive = true;
    fetchProjects().then(
      (read) => alive && setProjects(read),
      () => {},
    );
    return () => {
      alive = false;
    };
  }, [project]);
  const tier = project ? projects.find((candidate) => candidate.id === project) ?? null : null;
  return useMemo(() => {
    const chain = inheritedChain(
      profiles,
      floor,
      tier ? { choice: tier.agent_choice, harness: tier.harness } : null,
      myDefault,
    );
    return { chain, text: inheritedAgentText(chain, tier?.name ?? null) };
  }, [profiles, floor, tier, myDefault]);
}
