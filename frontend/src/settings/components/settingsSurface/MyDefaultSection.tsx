/**
 * Settings › Agents › My default (CORE-381, CONTEXT.md « Défaut d'un Acteur »): the named
 * profile the Actor chose for its executions, kept by the daemon for the Actor and written
 * at the change, out of the instance form. A deleted profile reads `deleted` in the
 * selector, its detail on hover, and nothing more.
 */

import { Fragment } from "react";
import type { AgentProfile } from "../../../shared/generated/AgentProfile";
import { Select, type SelectOption } from "../../../shared/ui/kit";
import { cx } from "../../../shared/ui/kit/util";
import { combinationLabel, PRECEDENCE } from "../../model/agentProfiles";
import type { AgentCombination } from "../../model/settings";
import type { SettingsSection } from "../../model/settingsCategories";
import { useMyAgentDefault } from "../../store/useMyAgentDefault";
import { SettingRow } from "./fields";
import Section from "./Section";

/** The value of « None · inherit the instance » in the selector. */
const NONE = "__none__";

export const APPLIES_TO =
  "Your Runs when neither the Run nor its Project names a profile; the Runs of the Triggers you edited last; your hosted sessions. A change applies to nodes started after it.";

export default function MyDefaultSection({
  section,
  profiles,
  inherited: instance,
}: {
  section: SettingsSection;
  profiles: AgentProfile[];
  /** What the instance gives when the Actor chose none. */
  inherited: AgentCombination;
}) {
  const { profileId, loaded, choose } = useMyAgentDefault();
  const chosen = profileId ? profiles.find((profile) => profile.id === profileId) : undefined;
  const deleted = profileId !== null && profiles.length > 0 && !chosen;
  const options: SelectOption[] = [
    { value: NONE, label: "None · inherit the instance", hint: combinationLabel(instance) },
    ...profiles.map((profile) => ({
      value: profile.id,
      label: profile.name,
      hint: combinationLabel({ harness: profile.harness, model: profile.model, effort: profile.effort }),
    })),
    // The stored reference is never rewritten: it stays the value, read `deleted`.
    ...(deleted && profileId ? [{ value: profileId, label: "deleted", disabled: true }] : []),
  ];
  const value = !loaded ? null : (profileId ?? NONE);
  const title = deleted
    ? `The profile you chose was deleted: your Runs resolve at the next tier, the instance (${combinationLabel(instance)}). Choose another one.`
    : chosen
      ? `${chosen.name} · ${combinationLabel({ harness: chosen.harness, model: chosen.model, effort: chosen.effort })}`
      : `None: the instance applies (${combinationLabel(instance)})`;
  return (
    <Section section={section}>
      <SettingRow
        label="Agent profile"
        help="The named profile your executions run on when nothing finer chooses one"
        keywords="my default agent profile harness model effort"
        testId="setting-row-my-default"
      >
        <span className={cx("set-ctl-w set-mydef__pick", deleted && "set-mydef--deleted")} data-testid="my-default">
          <Select
            value={value}
            // A refusal is toasted by the request; the selector keeps the stored value.
            onChange={(next) => void choose(next === NONE ? null : next).catch(() => {})}
            options={options}
            label="My default agent profile"
            placeholder="Loading…"
            meta={chosen ? combinationLabel({ harness: chosen.harness, model: chosen.model, effort: chosen.effort }) : undefined}
            mono={false}
            title={title}
            disabled={!loaded}
          />
        </span>
      </SettingRow>
      <SettingRow label="Applies to" help={APPLIES_TO} kind="wide" testId="setting-row-my-default-applies">
        <span className="set-faint set-mydef__applies">{APPLIES_TO}</span>
      </SettingRow>
      <SettingRow
        label="Precedence"
        help="A finer tier chooses before a coarser one; your default never overrides what a Project, a Run or a node sets"
        testId="setting-row-my-default-precedence"
      >
        <span className="set-mydef__chain" data-testid="my-default-precedence">
          {PRECEDENCE.map((tier, index) => (
            <Fragment key={tier}>
              {index > 0 && <span className="set-faint" aria-hidden>{"<"}</span>}
              <span className={cx("d-chip", tier === "You" && "set-mydef__you")}>
                <span className="d-chip__t">{tier}</span>
              </span>
            </Fragment>
          ))}
        </span>
      </SettingRow>
    </Section>
  );
}

