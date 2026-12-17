/**
 * Which panel of the `topbar/end` location is open (API 0.20), and the seam
 * « open a panel » (API 0.61): an extension's UI opens one of its `topbar/end`
 * contributions by code, through `openPanel` of `@pdo/extension-ui` or
 * `CommandHost.openPanel`, as its icon does, without touching the core's DOM.
 */

import { create } from "zustand";
import { requestLeave } from "./closeGuard";
import { elementsAt } from "./catalogue";
import { isPageOpen, openPage, usePages } from "./deepLink";
import { useExtensionsStore } from "./store";

interface TopbarPanelsState {
  /** The key (`<extension>:<id>`) of the open panel, `null` when none is. */
  open: string | null;
  /** Bumped on every programmatic open: an open panel takes the focus again. */
  request: number;
  /** The keys of the panels and pages whose icon is on screen (their `when` holds). */
  shown: readonly string[];
}

export const useTopbarPanels = create<TopbarPanelsState>(() => ({ open: null, request: 0, shown: [] }));

/** The location publishes the panels and pages it shows (`ExtensionTopbarEnd`). */
export function setShownTopbarElements(shown: readonly string[]): void {
  useTopbarPanels.setState({ shown });
}

/** Its icon: open `key`, or close it. */
export function toggleTopbarPanel(key: string): void {
  useTopbarPanels.setState((state) => ({ open: state.open === key ? null : key }));
}

/** Close `key`, if it is the open panel. */
export function closeTopbarPanel(key: string): void {
  useTopbarPanels.setState((state) => (state.open === key ? { open: null } : state));
}

/** Close whichever panel is open. */
export function closeTopbarPanels(): void {
  if (useTopbarPanels.getState().open !== null) useTopbarPanels.setState({ open: null });
}

/**
 * Open the `topbar/end` contribution `key` (`<extension>:<id>`): a panel under
 * its icon, focus inside, or a page full-window. Already open, it stays open
 * (never toggled shut). The panel opens on the next frame, once the surface
 * that called it (the command palette, a menu) has closed and given the focus
 * back. `false` when no ready extension has such a panel or page, or when its
 * icon is not on screen (its `when` does not hold, the Review page).
 */
export function openPanel(key: string): boolean {
  if (typeof key !== "string" || !useTopbarPanels.getState().shown.includes(key)) return false;
  const element = elementsAt(useExtensionsStore.getState().extensions, "topbar/end").find(
    (item) => item.key === key,
  );
  const type = element?.contribution.type;
  if (!element || (type !== "panel" && type !== "page")) return false;
  if (type === "page") {
    const page = { key, extension: element.extension.id, location: "topbar/end" as const, path: "" };
    if (!isPageOpen(usePages.getState().open, page.location, key)) {
      requestLeave("topbar", () => openPage(page));
    }
    return true;
  }
  requestAnimationFrame(() =>
    useTopbarPanels.setState((state) => ({ open: key, request: state.request + 1 })),
  );
  return true;
}

/** Forget the open panel (tests). */
export function resetTopbarPanels(): void {
  useTopbarPanels.setState({ open: null, request: 0, shown: [] });
}
