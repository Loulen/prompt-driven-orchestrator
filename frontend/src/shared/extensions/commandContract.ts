/**
 * The Commandes d'extension (ADR-0081, amendment #29): what a command is
 * called with and what it may do back, part of the contract of `contract.ts`,
 * which re-exports it. The seam itself is `commands.ts`.
 */

import type { ExtensionRef, LocationContext } from "./contract";
import type { NewRunPrefill } from "./newRunContract";

/** What a command is called with: its action's location context. */
export interface CommandContext extends LocationContext {
  extension: ExtensionRef;
  /** The id of the action that called it. */
  contribution: string;
}

/** What a command may do back. */
export interface CommandHost {
  /** Tell the operator, in a toast. */
  notify(message: string, kind?: "info" | "error"): void;
  /**
   * Follow a deep link: an extension's page (`#/ext/…/<location>/<path>`), a Run
   * (`#/runs/<run_id>`, selected) or a Pipeline (`#/pipelines/<name>`, its template).
   */
  open(link: string): void;
  /**
   * Open New Run, prefilled with `prefill` (API 0.22, `NewRunPrefill`): its
   * `data` goes to this command's extension's `run/new` sections. Without a
   * prefill, the form opens as the core's New Run button opens it. `false`
   * where no New Run can open (the Review page), and while one is open.
   */
  openNewRun(prefill?: Omit<NewRunPrefill, "extension">): boolean;
  /**
   * Open the core's Settings on `target` (API 0.61, `openSettings` of
   * `@pdo/extension-ui`). `false` on an unknown category, and where no
   * Settings can open (the Review page).
   */
  openSettings(target: OpenSettingsTarget): boolean;
  /**
   * Open the `topbar/end` contribution `id` of this command's own extension
   * (API 0.61): a panel under its icon, a page full-window; already open, it
   * stays. `false` when the extension has no such panel or page.
   */
  openPanel(id: string): boolean;
}

export type CommandFunction = (context: CommandContext, host: CommandHost) => unknown;

/**
 * The categories of the core's Settings an extension may open (API 0.61): the
 * core's own, and `extensions`, where the extensions' `settings` sections
 * live. A public contract: renaming one is a breaking change of the module.
 */
export type ExtensionSettingsCategory =
  | "general"
  | "appearance"
  | "notifications"
  | "agents"
  | "sandbox"
  | "projects"
  | "telemetry"
  | "system"
  | "diagnostics"
  | "extensions";

/** Where `openSettings` lands (API 0.61). */
export interface OpenSettingsTarget {
  category: ExtensionSettingsCategory;
  /**
   * A section of that category: a core section's id, or, under `extensions`,
   * `installed`, `sources`, or the key `<extension>:<id>` of a `settings`
   * contribution. Without one, the category's top; an unknown one is no error.
   */
  section?: string;
}
