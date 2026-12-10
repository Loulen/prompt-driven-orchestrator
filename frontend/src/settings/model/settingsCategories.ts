/**
 * The Settings surface's map (#690, CONTEXT.md « Surface Settings »): the **categories**
 * on the rail, each a scrollable page cut into **sections** (the sub-categories the second
 * column lists and scroll-spies). Data, not JSX: the rail, the sub-column, the dirty
 * rollups and the confirm-close copy are all derived from this one list.
 */

export type SettingsCategoryId =
  | "general"
  | "appearance"
  | "notifications"
  | "agents"
  | "sandbox"
  | "projects"
  | "telemetry"
  | "system"
  | "diagnostics";

export type SettingsSectionId =
  | "theme"
  | "appearance"
  | "interface"
  | "waiting-alerts"
  | "public-url"
  | "runtime-limits"
  | "runs"
  | "environment-variables"
  | "version-update"
  | "tutorials"
  | "stats-absorptions"
  | "my-default"
  | "harness-models"
  | "agent-profiles"
  | "pipeline-manager"
  | "skills"
  | "runs-root"
  | "sandbox"
  | "staging-profiles"
  | "worktree-provisioning"
  | "projects"
  | "clones-folder"
  | "otlp-export"
  | "prometheus-metrics"
  | "identity"
  | "what-is-sent"
  | "disk"
  | "bug-report"
  | "price-table"
  | "harness-descriptors";

export interface SettingsSection {
  id: SettingsSectionId;
  label: string;
  /** Diagnostics: observed state, nothing to PUT. */
  readOnly?: boolean;
  /**
   * Inline panel with its own REST resource (#691): every edit is written at once, the
   * form's Save ignores it. Rendered as a `saves as you go` badge next to the title.
   */
  ownPersistence?: boolean;
  /**
   * #823: the section edits nothing on the daemon — its state is this browser's
   * (localStorage), like the theme. Rendered as the `Device-local · saved
   * immediately` badge the Interface controls already wear.
   */
  deviceLocal?: boolean;
  /**
   * The section's choices belong to the Actor's Apparence (CONTEXT.md « Apparence »):
   * kept by the daemon for the Actor, written at once, out of the instance form.
   * Rendered as the `Your account, saved at once` icon next to the title.
   */
  account?: boolean;
  /**
   * CORE-381: the section holds the Actor's own choice (its Défaut d'un Acteur), kept by
   * the daemon for the Actor and written at once, out of the instance form. Rendered as
   * the `Yours` chip next to the title.
   */
  yours?: boolean;
  /**
   * The section saves nothing: its rows are gestures (a button that opens a window), never
   * greyed by the instance form's lock. No badge.
   */
  gesture?: boolean;
}

export interface SettingsCategory {
  id: SettingsCategoryId;
  label: string;
  sections: SettingsSection[];
}

export const SETTINGS_CATEGORIES: SettingsCategory[] = [
  {
    id: "general",
    label: "General",
    sections: [
      {
        id: "public-url",
        label: "Public URL",
      },
      {
        id: "runtime-limits",
        label: "Runtime limits",
      },
      {
        id: "runs",
        label: "Runs",
      },
      {
        // CORE-382: the instance layer of the declared variables. Its own REST
        // resource (`/settings/env`), written at once.
        id: "environment-variables",
        label: "Environment variables",
        ownPersistence: true,
      },
      {
        id: "version-update",
        label: "Version & update",
        // #697: « Check now » acts at once and the check switch is written at the
        // change — the form's Save does not apply here.
        ownPersistence: true,
      },
      {
        id: "tutorials",
        // #823: guided tours. Nothing here belongs to the instance form — the
        // checkmarks live in this browser — so the section contributes no field
        // to the dirty set and wears the device-local badge rather than the
        // "saves as you go" one (which speaks of a REST resource it has none of).
        label: "Tutorials",
        deviceLocal: true,
      },
      {
        id: "stats-absorptions",
        // #891 (ADR-0077): every combined row of Stats, the rename-born ones
        // included. Its own REST resource — each ✕ is written at once.
        label: "Stats absorptions",
        ownPersistence: true,
      },
    ],
  },
  {
    // The Apparence (CONTEXT.md « Apparence »): what changes the whole interface, the
    // blocks of each surface, then this browser's behaviour. Nothing here belongs to the
    // instance form: every choice is written at the change.
    id: "appearance",
    label: "Appearance",
    sections: [
      {
        // Each row wears its own scope: the Theme, the Dark mode, the colour-blind
        // status palette and « Gear status icons » follow the Actor, the UI scale stays with this device.
        id: "theme",
        label: "Theme",
      },
      {
        id: "appearance",
        label: "Appearance",
        account: true,
      },
      {
        id: "interface",
        label: "Interface",
        deviceLocal: true,
      },
    ],
  },
  {
    // The Alerte d'attente (CONTEXT.md): this browser's notification and sound, and
    // its Portée d'alerte. Nothing here belongs to the instance form nor to the
    // Actor: the permission and the sound are the device's.
    id: "notifications",
    label: "Notifications",
    sections: [
      {
        id: "waiting-alerts",
        label: "Waiting alerts",
        deviceLocal: true,
      },
    ],
  },
  {
    id: "agents",
    label: "Agents",
    sections: [
      {
        // CORE-381: the Défaut d'un Acteur, first: the choice that is the caller's own.
        id: "my-default",
        label: "My default",
        yours: true,
      },
      {
        id: "harness-models",
        label: "Harness & models",
      },
      {
        id: "agent-profiles",
        label: "Agent profiles",
        ownPersistence: true,
      },
      {
        id: "pipeline-manager",
        label: "Pipeline Manager",
      },
      {
        id: "skills",
        label: "Skills",
      },
    ],
  },
  {
    id: "sandbox",
    label: "Sandbox & worktrees",
    sections: [
      {
        // CORE-383: where a new Run's folder goes. Saved with the instance form.
        id: "runs-root",
        label: "Runs root",
      },
      {
        id: "sandbox",
        label: "Default sandbox",
      },
      {
        id: "staging-profiles",
        label: "Staging profiles",
        ownPersistence: true,
      },
      {
        id: "worktree-provisioning",
        label: "Worktree provisioning",
        ownPersistence: true,
      },
    ],
  },
  {
    // CORE-96 (ADR-0087): the Projets and their repositories.
    id: "projects",
    label: "Projects",
    sections: [
      {
        id: "projects",
        label: "Projects",
        ownPersistence: true,
      },
      {
        // CORE-97: saved with the instance form, unlike the Projets above it.
        id: "clones-folder",
        label: "Clones folder",
      },
    ],
  },
  {
    // ADR-0090: the instance's metrics and traces, pushed to the organisation's collector.
    id: "telemetry",
    label: "Telemetry",
    sections: [
      {
        id: "otlp-export",
        label: "OTLP export",
      },
      {
        id: "prometheus-metrics",
        label: "Prometheus /metrics",
      },
      {
        id: "identity",
        label: "Identity",
      },
      {
        id: "what-is-sent",
        label: "What is sent",
        readOnly: true,
      },
    ],
  },
  {
    // The machine the daemon runs on, as it observes it: the disk of the Runs at every
    // level, below the warning threshold too, unlike the banner and the status bar.
    id: "system",
    label: "System",
    sections: [
      {
        id: "disk",
        label: "Disk",
        readOnly: true,
      },
    ],
  },
  {
    id: "diagnostics",
    label: "Diagnostics",
    sections: [
      {
        // The Rapport de bug (CONTEXT.md): a button that opens its window, nothing to save.
        id: "bug-report",
        label: "Bug report",
        gesture: true,
      },
      {
        id: "price-table",
        label: "Price table",
        readOnly: true,
      },
      {
        id: "harness-descriptors",
        label: "Harness descriptors",
        readOnly: true,
      },
    ],
  },
];

export function categoryOf(section: SettingsSectionId): SettingsCategory {
  const found = SETTINGS_CATEGORIES.find((category) =>
    category.sections.some((item) => item.id === section),
  );
  if (!found) throw new Error(`unknown settings section ${section}`);
  return found;
}

export function findCategory(id: SettingsCategoryId): SettingsCategory {
  const found = SETTINGS_CATEGORIES.find((category) => category.id === id);
  if (!found) throw new Error(`unknown settings category ${id}`);
  return found;
}
