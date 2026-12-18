/**
 * The instance form's dirty set (#690): every editable field keyed to the section it lives
 * in, and the rollups to section and category the rail, the sub-column and the footer read.
 */

import { categoryOf, type SettingsCategoryId, type SettingsSectionId } from "./settingsCategories";

/**
 * Every editable field of the instance form, keyed to the section it lives in. The
 * dirty set is a `Set<SettingsFieldId>`; rollups to section and category derive from
 * this map, so a field can never be dirty "nowhere".
 */
export type SettingsFieldId =
  | "session-cap"
  | "reaper-ttl"
  | "guard-timeout"
  | "support-idle-timeout"
  | "max-attachments-mb"
  | "autocomplete-turn-end"
  | "default-auto-name"
  | "review-agent-can-resolve"
  | "agent-choice"
  | "skills"
  | "default-model"
  | "default-harness"
  | "harness-models"
  | "default-sandbox"
  | "update-check"
  | "manager-enabled"
  | "manager-profile"
  | "telemetry-otlp"
  | "telemetry-endpoint"
  | "telemetry-headers"
  | "telemetry-prometheus"
  | "telemetry-include-actor"
  | "public-url"
  | "pages-domain"
  | "clones-folder"
  | "runs-root";

export const FIELD_SECTION: Record<SettingsFieldId, SettingsSectionId> = {
  "session-cap": "runtime-limits",
  "reaper-ttl": "runtime-limits",
  "guard-timeout": "runtime-limits",
  "support-idle-timeout": "runtime-limits",
  "max-attachments-mb": "runtime-limits",
  "autocomplete-turn-end": "runs",
  "default-auto-name": "runs",
  "review-agent-can-resolve": "runs",
  "agent-choice": "harness-models",
  skills: "skills",
  "default-model": "harness-models",
  "default-harness": "harness-models",
  "harness-models": "harness-models",
  "default-sandbox": "sandbox",
  "update-check": "version-update",
  "manager-enabled": "pipeline-manager",
  "manager-profile": "pipeline-manager",
  "telemetry-otlp": "otlp-export",
  "telemetry-endpoint": "otlp-export",
  "telemetry-headers": "otlp-export",
  "telemetry-prometheus": "prometheus-metrics",
  "telemetry-include-actor": "identity",
  "public-url": "public-url",
  "pages-domain": "public-url",
  "clones-folder": "clones-folder",
  "runs-root": "runs-root",
};

export interface DirtyRollup {
  fields: Set<SettingsFieldId>;
  sections: Set<SettingsSectionId>;
  categories: Set<SettingsCategoryId>;
  /** Per category, how many fields are dirty (footer copy). */
  perCategory: Map<SettingsCategoryId, number>;
}

export function rollupDirty(fields: Set<SettingsFieldId>): DirtyRollup {
  const sections = new Set<SettingsSectionId>();
  const categories = new Set<SettingsCategoryId>();
  const perCategory = new Map<SettingsCategoryId, number>();
  for (const field of fields) {
    const section = FIELD_SECTION[field];
    sections.add(section);
    const category = categoryOf(section).id;
    categories.add(category);
    perCategory.set(category, (perCategory.get(category) ?? 0) + 1);
  }
  return { fields, sections, categories, perCategory };
}
