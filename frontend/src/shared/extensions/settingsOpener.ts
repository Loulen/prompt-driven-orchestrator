/**
 * The seam « open Settings » (API 0.61): an extension's UI opens the core's
 * Settings on a category and a section, through `openSettings` of
 * `@pdo/extension-ui` or `CommandHost.openSettings`. The app shell registers
 * what opens its Settings (`registerSettingsOpener`); without one (the Review
 * page), nothing opens.
 */

import type { ExtensionSettingsCategory, OpenSettingsTarget } from "./contract";
import { closeTopbarPanels } from "./topbarPanels";

/** The categories `openSettings` accepts: a public contract of the module. */
export const EXTENSION_SETTINGS_CATEGORIES: readonly ExtensionSettingsCategory[] = [
  "general",
  "appearance",
  "notifications",
  "agents",
  "sandbox",
  "projects",
  "telemetry",
  "system",
  "diagnostics",
  "extensions",
];

type Opener = (target: OpenSettingsTarget) => void;

let opener: Opener | null = null;

/** The app shell's Settings, while it is mounted. Returns its unregistration. */
export function registerSettingsOpener(open: Opener): () => void {
  opener = open;
  return () => {
    if (opener === open) opener = null;
  };
}

/**
 * Open Settings on `target`. Already open, Settings stays and moves there, its
 * unsaved draft kept. The `topbar/end` panel that called it closes. `false` on
 * an unknown category, and where no Settings can open.
 */
export function openSettings(target: OpenSettingsTarget): boolean {
  if (!opener || target === null || typeof target !== "object") return false;
  const { category, section } = target;
  if (!EXTENSION_SETTINGS_CATEGORIES.includes(category)) return false;
  closeTopbarPanels();
  opener({ category, ...(typeof section === "string" && section !== "" ? { section } : {}) });
  return true;
}
