/**
 * What New Run says of the agent a Run inherits (CORE-381): the field stays
 * « Inherit » — the Défaut d'un Acteur is shown, never copied into the Run
 * tier, or the Projet's profile would be lost on the next Run.
 */

import { combinationLabel, type InheritedChain } from "../../settings/model/agentProfiles";

export interface InheritedAgentText {
  /** After « Inherit » in the field: `cheap (your default)`; none keeps the combination. */
  summary?: string;
  /** The line under the field; none when the instance applies as before. */
  help?: string;
  /** The line is a warning (the Défaut's profile was deleted). */
  warn: boolean;
  /** The field's tooltip: the whole chain. */
  title: string;
}

/** The chain's « You » line: the Défaut of the Actor, set or not, winning or not. */
function youLine(chain: InheritedChain, what: string): string {
  if (chain.tier === "actor") return what;
  if (chain.actorDeleted) return "deleted profile";
  if (chain.actorProfileName) return `${chain.actorProfileName} (the Project wins)`;
  return "none";
}

export function inheritedAgentText(chain: InheritedChain, projectName: string | null): InheritedAgentText {
  const what = chain.profileName ?? combinationLabel(chain.combination);
  const override = "Choose a profile to override it for this Run only.";
  const project = projectName ? `the Project ${projectName}` : "the Project";
  const sets = projectName ? "the Project sets none" : "the Run is in no Project";
  const title = [
    `Inherits ${what} · ${combinationLabel(chain.combination)}`,
    "Instance < You < Project < Run < Node: the finest tier that names a profile wins.",
    `Project: ${chain.tier === "project" ? what : "none"}`,
    `You: ${youLine(chain, what)}`,
    `Instance: ${chain.tier === "instance" ? what : "—"}`,
  ].join("\n");
  switch (chain.tier) {
    case "actor":
      return {
        summary: `${what} (your default)`,
        help: `Inherits ${what} from your default; ${sets}. ${override}`,
        warn: false,
        title,
      };
    case "project":
      return {
        summary: chain.profileName ? `${what} (project)` : undefined,
        help: `Inherits ${what} from ${project}, before your default. ${override}`,
        warn: false,
        title,
      };
    case "instance":
      return chain.actorDeleted
        ? {
            help: `Your default profile was deleted: the instance applies (${what}). ${override}`,
            warn: true,
            title,
          }
        : { warn: false, title };
  }
}
