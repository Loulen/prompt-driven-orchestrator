// The Fichiers de textes, imported statically: the interface never waits for its
// texts. One JSON per module of the front (the first-level folder of `src/`)
// and per language, plus `common` for the shared words. Each file is one
// i18next namespace. See docs/reference/i18n.md.
import app from "./locales/en/app.json";
import common from "./locales/en/common.json";
import pipeline from "./locales/en/pipeline.json";
import platform from "./locales/en/platform.json";
import session from "./locales/en/session.json";
import settings from "./locales/en/settings.json";
import trigger from "./locales/en/trigger.json";

/** The Langue d'interface by default, and the fallback. The only one shipped. */
export const DEFAULT_LANGUAGE = "en";

/** The namespace `t()` reads when none is named. */
export const DEFAULT_NAMESPACE = "common";

/** Every Fichier de textes, by language then namespace. */
export const resources = {
  en: { app, common, pipeline, platform, session, settings, trigger },
} as const;
