// The translation seam (ADR « Les Textes d'interface passent par
// react-i18next »): every key the migrated code uses exists in English, every
// Fichier de textes is loaded, a missing key renders raw.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { createI18n, i18n } from ".";
import { DEFAULT_LANGUAGE, resources } from "./resources";

const SRC = join(import.meta.dirname, "..");
const LOCALES = join(import.meta.dirname, "locales");

/** Every source file of the front, tests aside. */
function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return e.name === "node_modules" ? [] : sources(path);
    return /\.tsx?$/.test(e.name) && !/\.test\.tsx?$/.test(e.name) && !e.name.endsWith(".d.ts") ? [path] : [];
  });
}

/** The `t("…")` calls of a file, under the namespace its `useTranslation("…")` names. */
function usedKeys(file: string): { ns: string; key: string }[] {
  const text = readFileSync(file, "utf8");
  const namespaces = [...text.matchAll(/useTranslation\(\s*"([\w-]+)"\s*\)/g)].map((m) => m[1]);
  if (namespaces.length === 0) return [];
  // One namespace per file in the migrated code; a file naming several would need its keys qualified.
  expect(new Set(namespaces).size, `${relative(SRC, file)} reads one namespace`).toBe(1);
  return [...text.matchAll(/\bt\(\s*"([^"]+)"/g)].map((m) => ({ ns: namespaces[0], key: m[1] }));
}

/** A key exists as such, or as the base of plural forms (`_one` / `_other`). */
function exists(name: string, key: string): boolean {
  if (!(name in resources.en)) return false;
  const ns = name as keyof (typeof resources)["en"];
  return i18n.exists(key, { ns }) || i18n.exists(key, { ns, count: 2 });
}

/** Whether the keys of a Fichier de textes are sorted, at every level. */
function sorted(value: unknown): boolean {
  if (typeof value !== "object" || value === null) return true;
  const keys = Object.keys(value);
  return keys.every((k, i) => i === 0 || keys[i - 1] < k) && Object.values(value).every(sorted);
}

describe("the Fichiers de textes", () => {
  it("every key the code uses exists in English", () => {
    const used = sources(SRC).flatMap(usedKeys);
    expect(used.length).toBeGreaterThan(0);
    const missing = used.filter(({ ns, key }) => !exists(ns, key)).map(({ ns, key }) => `${ns}:${key}`);
    expect(missing).toEqual([]);
  });

  it("every Fichier de textes on disk is loaded, one namespace each", () => {
    for (const lng of readdirSync(LOCALES)) {
      const files = readdirSync(join(LOCALES, lng)).filter((f) => f.endsWith(".json"));
      expect(files.length).toBeGreaterThan(0);
      for (const file of files) {
        const ns = file.replace(/\.json$/, "");
        expect(i18n.hasResourceBundle(lng, ns), `${lng}/${file} is loaded`).toBe(true);
        expect(i18n.getResourceBundle(lng, ns)).toEqual(JSON.parse(readFileSync(join(LOCALES, lng, file), "utf8")));
      }
    }
    expect(Object.keys(resources)).toEqual([DEFAULT_LANGUAGE]);
  });

  it("keeps its keys sorted, at every level", () => {
    for (const lng of readdirSync(LOCALES)) {
      for (const file of readdirSync(join(LOCALES, lng))) {
        expect(sorted(JSON.parse(readFileSync(join(LOCALES, lng, file), "utf8"))), `${lng}/${file}`).toBe(true);
      }
    }
  });
});

describe("the i18n module", () => {
  it("is ready at once, in English", () => {
    const fresh = createI18n();
    expect(fresh.isInitialized).toBe(true);
    expect(fresh.language).toBe("en");
    expect(fresh.t("daemon.status.disconnected", { ns: "app" })).toBe("Daemon: disconnected");
  });

  it("chooses the plural form from the count", () => {
    const t = i18n.getFixedT("en", "app");
    expect(t("daemon.operations.countInProgress", { count: 1 })).toBe("1 operation in progress");
    expect(t("daemon.operations.countInProgress", { count: 3 })).toBe("3 operations in progress");
  });

  it("does not escape what it interpolates: React does", () => {
    const fresh = createI18n();
    fresh.addResource("en", "app", "probe", "a {{value}}");
    expect(fresh.t("probe" as never, { ns: "app", value: "<b> & ' \"" })).toBe("a <b> & ' \"");
  });

  it("renders a missing key raw, and warns in development", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const t = i18n.getFixedT("en", "app");
    // @ts-expect-error an unknown key does not compile
    expect(t("daemon.status.notAKey")).toBe("daemon.status.notAKey");
    expect(warn).toHaveBeenCalledWith(expect.stringContaining("app:daemon.status.notAKey"));
    warn.mockRestore();
  });

  it("warns once per missing key, not on every render", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const t = createI18n().getFixedT("en", "app");
    for (let i = 0; i < 3; i++) {
      // @ts-expect-error an unknown key does not compile
      t("daemon.status.onceAKey");
      // @ts-expect-error an unknown key does not compile
      t("daemon.status.otherKey");
    }
    expect(warn).toHaveBeenCalledTimes(2);
    warn.mockRestore();
  });
});
