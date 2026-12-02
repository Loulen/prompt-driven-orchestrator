import type { AgentProfile } from "../../shared/generated/AgentProfile";
import type { AgentTier } from "../../shared/generated/AgentTier";
import type { NodeState } from "../../shared/generated/NodeState";
import { Chip, Section } from "../../shared/ui/kit";
import { combinationLabel } from "../../settings/model/agentProfiles";
import { FormRow } from "./InspectorPrimitives";

const TIER_LABEL: Record<AgentTier, string> = {
  node: "Node",
  run: "Run",
  project: "Project",
  actor: "Actor",
  instance: "Instance",
  default: "Default",
};

/** The chain, finest first, the frozen tier marked. */
function tierChain(tier: AgentTier): string {
  const order: AgentTier[] = ["node", "run", "project", "actor", "instance", "default"];
  return `${order.map((t) => (t === tier ? `[${TIER_LABEL[t]}]` : TIER_LABEL[t])).join(" > ")}\nThe first tier that names a profile supplies harness, model and effort.`;
}

/**
 * The Config tab's « Agent » (CORE-381): the combination the node's session was frozen on
 * at spawn, the profile it came from and the tier of the chain that supplied it (`Actor`
 * for the Défaut d'un Acteur). A NodeRun started before the tier was frozen reads its
 * harness alone.
 */
export default function NodeAgentSection({ node, profiles }: { node: NodeState; profiles: AgentProfile[] }) {
  const agent = node.agent;
  if (!agent && !node.harness) return null;
  const profile = agent?.profile_id ? profiles.find((candidate) => candidate.id === agent.profile_id) : undefined;
  // A profile by its name (its id when deleted since), a Custom combination, else a
  // legacy harness-only tier or a NodeRun started before the tier was frozen: none.
  const profileName = agent?.profile_id ? (profile?.name ?? agent.profile_id) : agent?.custom ? "Custom" : "—";
  const resolved = combinationLabel({
    harness: node.harness ?? "claude",
    model: agent?.model ?? null,
    effort: agent?.effort ?? null,
  }).replace(/ · —/g, "");
  return (
    <Section title="Agent">
      <FormRow label="Profile" help="The profile the session was launched on, and the tier that supplied it">
        <span className="ei-line" data-testid="node-config-agent-profile">
          <span className="d-mono ei-trunc" title={profile ? undefined : agent?.profile_id ? "deleted since" : undefined}>
            {profileName}
          </span>
          {agent && (
            <span title={tierChain(agent.tier)} data-testid="node-config-agent-tier" data-tier={agent.tier}>
              <Chip>{TIER_LABEL[agent.tier]}</Chip>
            </span>
          )}
        </span>
      </FormRow>
      <FormRow label="Resolved" help="Harness · model · effort, frozen at spawn">
        <span className="d-mono ei-trunc" data-testid="node-config-agent-resolved">
          {resolved}
        </span>
      </FormRow>
    </Section>
  );
}
