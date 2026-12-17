import type { Project } from "../../../workspace/model/project";
import type { ProjectsEntry } from "../../../workspace/model/projectsSettings";
import type { SettingsCategoryId, SettingsSectionId } from "../../model/settingsCategories";
import type { ProjectsSource } from "./ProjectsSections";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { TriggerListEntry } from "../../../shared/generated/TriggerListEntry";

/** What the previews of Settings › Appearance render: the entities the user sees. */
export interface AppearanceEntities {
  runs: RunListEntry[];
  triggers: TriggerListEntry[];
  /** The Projets a Pipeline's validation names. */
  projects?: Project[];
}

/** Where the Settings surface opens, and what it asks of its host. */
export interface SettingsPosition {
  /** A category of the core, or the Extensions entry (`extensions`). */
  category: SettingsCategoryId | "extensions";
  /** A section of that category; under `extensions`, `installed`, `sources` or a `settings` contribution's key. */
  section?: SettingsSectionId | "installed" | "sources" | `${string}:${string}`;
  /** Settings › Projects (CORE-96): the Projet to show, or a new one to name. */
  project?: ProjectsEntry;
}

/**
 * How Stats opens when an entry asks for a place: Cost with its pricing
 * drawer (Settings › Diagnostics), or an extension's tab (its rail key,
 * `<extension>:<id>`) with the path of the deep link that named it.
 */
export type StatsOpenIntent =
  | { tab: "cost"; pricingOpen: boolean }
  | { tab: "extension"; key: string; path: string };

export interface SettingsSurfaceProps {
  open: boolean;
  onClose: () => void;
  /** Bumped when Settings is asked to close from outside (its top-bar icon clicked again,
   *  CORE-183): the surface closes through the same dirty-draft guard as its ✕. */
  closeRequest?: number;
  /** The user answered « Keep editing » to a close: what waited for it is undone. */
  onCloseCancelled?: () => void;
  /**
   * Live NodeRun-session count, so the cap field can preview how the pending cap
   * relates to the sessions running right now (reuses `SessionCounter`).
   */
  liveSessions?: number;
  /**
   * Called after a successful save so the caller can refresh derived UI — e.g.
   * `refreshSessions()` to update the status-bar cap live.
   */
  onSaved?: () => void;
  /**
   * Programmatic entry (#690, story 18): where to land. Read once at mount — the host
   * bumps the component `key` when it wants a new position applied. Without it the
   * surface lands on the last visited category › section of this page session, else
   * General, on its first section.
   */
  initialPosition?: SettingsPosition;
  /**
   * A position asked while the surface is open (API 0.61): applied in place on each new
   * `nonce`, the draft kept, through the guard of an extension's page on screen.
   */
  navigateRequest?: { nonce: number; position: SettingsPosition } | null;
  /** Diagnostics › Price table links to Stats › Cost › Pricing details (one surface at a time). */
  onOpenStats?: (intent: StatsOpenIntent) => void;
  /** Settings › Extensions › Installed › « Open in the Marketplace »: the Source and id to land on. */
  onOpenMarketplace?: (selection: { source: string; id: string }) => void;
  /** #698: Version & update › « What's new » opens the changelog modal over the surface. */
  onOpenChangelog?: () => void;
  /** #699: Version & update › « Update » — the host owns the confirm and the waiting flow. */
  onRequestUpdate?: () => void;
  /** #823: Tutorials › Start / Replay. Fired AFTER this surface has closed. */
  onStartTour?: (tourId: string) => void;
  /** #823: Tutorials › Full tour. Fired AFTER this surface has closed. */
  onStartFullTour?: () => void;
  /** CORE-96: the live Projets and the Runs Settings › Projects counts. */
  projects?: ProjectsSource;
  /** The live Runs and Triggers the previews of Settings › Appearance show. */
  entities?: AppearanceEntities;
}
