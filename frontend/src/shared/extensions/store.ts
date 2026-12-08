/**
 * The extensions of the daemon, loaded once per page: `GET /ext`, then each
 * declared UI bundle, imported at runtime.
 *
 * A bundle built for another major of React than the front's is never imported
 * (`incompatible`): mixing two Reacts breaks hooks in ways a banner explains
 * better than a crash. The same holds for a bundle built against another major
 * of the shared module `@pdo/extension-ui` (amendment #32). A bundle that fails to import is `failed`. Neither
 * affects the rest of the UI. A daemon without extension answers `[]`, and
 * nothing is added anywhere.
 */

import { useEffect } from "react";
import { create } from "zustand";
import type { ExtensionEntry } from "../generated/ExtensionEntry";
import { fetchExtensions } from "./api";
import { hostReactMajor } from "./shared";
import { UI_MODULE_MAJOR } from "./uiModuleVersion";

/** What an ES bundle exports: its components, by name. */
export type BundleModule = Record<string, unknown>;
/** Imports the bundle served at `url`, of the extension at `version`. */
export type BundleLoader = (url: string, version: string) => Promise<BundleModule>;

const importBundle: BundleLoader = (url, version) => import(/* @vite-ignore */ bundleUrlOf(url, version));
let loadBundle: BundleLoader = importBundle;

/** Replace how bundles are imported (tests); none restores the real `import()`. */
export function setBundleLoader(loader?: BundleLoader): void {
  loadBundle = loader ?? importBundle;
}

export type ExtensionStatus = "no-ui" | "loading" | "ready" | "incompatible" | "failed";

/** What an `incompatible` bundle was built against that the front does not run. */
export type Incompatibility = "react" | "ui-module";

export interface LoadedExtension {
  entry: ExtensionEntry;
  status: ExtensionStatus;
  module: BundleModule | null;
  /** Set when `incompatible`. */
  incompatibility?: Incompatibility;
}

interface ExtensionsState {
  extensions: LoadedExtension[];
  started: boolean;
  /** Every declared bundle was tried: each extension's status is final. */
  loaded: boolean;
  load: () => Promise<void>;
  /**
   * Read `GET /ext` again (an extension was installed or removed while the page
   * is open): a new one is loaded, one that left is dropped, the others are
   * left as they are, so nothing flickers.
   */
  reload: () => Promise<void>;
}

/**
 * Bumped by `resetExtensions`: a load started before the reset (a test that did not
 * wait for it) neither imports with the next loader nor writes into the reset store.
 */
let generation = 0;

/**
 * The URL a bundle is imported from: the module cache keys on it, so an
 * extension updated to another version (same path) is imported afresh. Only
 * the real import goes through it; a loader a test plugs in gets the plain URL.
 */
export function bundleUrlOf(url: string, version: string): string {
  return `${url}${url.includes("?") ? "&" : "?"}v=${encodeURIComponent(version)}`;
}

async function loadOne(entry: ExtensionEntry, load: BundleLoader): Promise<LoadedExtension> {
  const url = entry.ui?.bundle_url;
  if (!url) return { entry, status: "no-ui", module: null };
  if (entry.ui?.react_major !== hostReactMajor()) {
    return { entry, status: "incompatible", module: null, incompatibility: "react" };
  }
  const moduleMajor = entry.ui?.ui_module_major;
  if (moduleMajor !== null && moduleMajor !== undefined && moduleMajor !== UI_MODULE_MAJOR) {
    return { entry, status: "incompatible", module: null, incompatibility: "ui-module" };
  }
  try {
    return { entry, status: "ready", module: await load(url, entry.version) };
  } catch (cause) {
    console.warn(`extension ${entry.id}: its UI bundle ${url} did not load`, cause);
    return { entry, status: "failed", module: null };
  }
}

export const useExtensionsStore = create<ExtensionsState>((set, get) => ({
  extensions: [],
  started: false,
  loaded: false,
  load: async () => {
    if (get().started) return;
    set({ started: true });
    const mine = generation;
    const load = loadBundle;
    let entries: ExtensionEntry[];
    try {
      entries = await fetchExtensions();
      if (!Array.isArray(entries)) entries = [];
    } catch {
      // No `/ext` (an older daemon, a test double): no extension.
      entries = [];
    }
    if (mine !== generation) return;
    set({ extensions: entries.map((entry) => ({ entry, status: "loading", module: null })) });
    const loaded = await Promise.all(entries.map((entry) => loadOne(entry, load)));
    if (mine !== generation) return;
    set({ extensions: loaded, loaded: true });
  },
  reload: async () => {
    if (!get().started) return get().load();
    const mine = generation;
    const load = loadBundle;
    let entries: ExtensionEntry[];
    try {
      entries = await fetchExtensions();
      if (!Array.isArray(entries)) return;
    } catch {
      // The daemon did not answer: what is shown stays.
      return;
    }
    const before = new Map(get().extensions.map((item) => [item.entry.id, item]));
    const next = await Promise.all(
      entries.map((entry) => {
        const known = before.get(entry.id);
        if (known && known.status !== "loading" && JSON.stringify(known.entry) === JSON.stringify(entry)) {
          return known;
        }
        return loadOne(entry, load);
      }),
    );
    if (mine !== generation) return;
    set({ extensions: next, loaded: true });
  },
}));

/** Forget what was loaded (tests). */
export function resetExtensions(): void {
  generation += 1;
  useExtensionsStore.setState({ extensions: [], started: false, loaded: false });
  setBundleLoader();
}

/** The extensions, loading them on first use. */
export function useExtensions(): LoadedExtension[] {
  const extensions = useExtensionsStore((s) => s.extensions);
  useEffect(() => {
    void useExtensionsStore.getState().load();
  }, []);
  return extensions;
}

/** Whether every extension's status is final (loading them on first use). */
export function useExtensionsLoaded(): boolean {
  const loaded = useExtensionsStore((s) => s.loaded);
  useEffect(() => {
    void useExtensionsStore.getState().load();
  }, []);
  return loaded;
}
