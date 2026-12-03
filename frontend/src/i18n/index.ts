// The one place i18next is initialised (ADR « Les Textes d'interface passent
// par react-i18next »). Synchronous, resources embedded, no language detector
// nor HTTP backend: the first render already has its texts.
import i18next, { type i18n as I18n } from "i18next";
import { initReactI18next } from "react-i18next";
import { DEFAULT_LANGUAGE, DEFAULT_NAMESPACE, resources } from "./resources";

/** A missing key renders raw; in development it also warns, so it shows in review. */
function warnMissingKey(_lngs: readonly string[], ns: string, key: string) {
  console.warn(`[i18n] missing key "${ns}:${key}"`);
}

/**
 * A fresh, initialised instance. The app's is `i18n`, bound to react-i18next
 * (`react`); a test builds its own unbound, so it never replaces the instance
 * the components read.
 */
export function createI18n({ react = false }: { react?: boolean } = {}): I18n {
  const instance = i18next.createInstance();
  if (react) instance.use(initReactI18next);
  void instance.init({
    resources,
    lng: DEFAULT_LANGUAGE,
    fallbackLng: DEFAULT_LANGUAGE,
    ns: Object.keys(resources[DEFAULT_LANGUAGE]),
    defaultNS: DEFAULT_NAMESPACE,
    initAsync: false,
    // React already escapes what it renders.
    interpolation: { escapeValue: false },
    saveMissing: import.meta.env.DEV,
    missingKeyHandler: import.meta.env.DEV ? warnMissingKey : false,
  });
  return instance;
}

/** The app's instance, provided by `AppProviders` and used by the test setup. */
export const i18n = createI18n({ react: true });
