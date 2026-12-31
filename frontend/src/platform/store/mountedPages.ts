/**
 * The mounted pages open in the center panel: one tab per page, beside the Run and
 * pipeline tabs of the tab bar, at most one of them shown at a time. A page tab shown
 * hides the canvas (kept mounted underneath) and hands the right pane to its reading
 * guide; selecting a Run or a pipeline tab gives the center back to the canvas.
 *
 * A tab stays open while its page is mounted, and after (CORE-595): a page unmounted while
 * it is read says so in its tab, which the reader closes. The frame of each open tab stays
 * loaded underneath while another tab shows. The app of a mount de port is probed: whether
 * it answers shows on its tab.
 *
 * The guide's folded state is remembered on this browser.
 */

import { create } from "zustand";
import { moveItem } from "../../lib/moveItem";
import type { ListedPageMount, PortAnswers } from "../api/pages";

export const GUIDE_OPEN_KEY = "pdo.pages.guide";

function readGuideOpen(): boolean {
  try {
    return localStorage.getItem(GUIDE_OPEN_KEY) !== "closed";
  } catch {
    return true;
  }
}

function writeGuideOpen(open: boolean): void {
  try {
    localStorage.setItem(GUIDE_OPEN_KEY, open ? "open" : "closed");
  } catch {
    // Private mode / quota: the fold still works for the session.
  }
}

interface MountedPagesState {
  /** The open page tabs, in the order they opened, by mount name. */
  tabs: ListedPageMount[];
  /** The open tabs whose page is no longer mounted. */
  gone: string[];
  /** Whether the app of each open mount de port answered its last probe. */
  answers: Record<string, PortAnswers>;
  /** The page tab shown in the center, or `null` for the canvas. */
  active: string | null;
  /** How many times a page was asked for: a Run or a pipeline still opening then gives way (CORE-706). */
  asked: number;
  /** Whether the guide shows in the right pane, or folds into its rail. */
  guideOpen: boolean;
  /** The last place in a page a guide entry asked its frame to show, `link: null` for a
   *  reload (`seq` tells two clicks on the same entry apart). */
  frameRequest: { name: string; link: string | null; seq: number } | null;
  /** Ask the frame of the page `name` to show `link` (an anchor, a relative path). */
  goInPage: (name: string, link: string) => void;
  /** Ask the frame of the page `name` to load again. */
  reloadPage: (name: string) => void;
  /** Open the tab of `mount` (or refresh it) and show it. */
  openPage: (mount: ListedPageMount) => void;
  /** Give the open tab of `mount` what its page now is; it was not asked for again. */
  refreshPage: (mount: ListedPageMount) => void;
  /** Say the page `name` is no longer mounted; `true` the first time, so it is told once. */
  markGone: (name: string) => boolean;
  /** Keep what the last probe of the app of `name` said. */
  setAnswers: (name: string, answers: PortAnswers) => void;
  /** Show the tab named `name`, or the canvas for `null`. */
  showPage: (name: string | null) => void;
  /** Close the tab named `name`; the canvas comes back when it was shown. */
  closePage: (name: string) => void;
  /** Move the tab named `name` to `index` among the page tabs (a drag of the tab). */
  movePage: (name: string, index: number) => void;
  setGuideOpen: (open: boolean) => void;
  /** Forget every tab (tests). */
  reset: () => void;
}

function without<T>(record: Record<string, T>, name: string): Record<string, T> {
  return Object.fromEntries(Object.entries(record).filter(([key]) => key !== name));
}

export const useMountedPages = create<MountedPagesState>((set, get) => ({
  tabs: [],
  gone: [],
  answers: {},
  active: null,
  asked: 0,
  guideOpen: readGuideOpen(),
  frameRequest: null,
  goInPage: (name, link) =>
    set((state) => ({ frameRequest: { name, link, seq: (state.frameRequest?.seq ?? 0) + 1 } })),
  reloadPage: (name) =>
    set((state) => ({ frameRequest: { name, link: null, seq: (state.frameRequest?.seq ?? 0) + 1 } })),
  openPage: (mount) =>
    set((state) => {
      const at = state.tabs.findIndex((tab) => tab.name === mount.name);
      const tabs = at < 0 ? [...state.tabs, mount] : state.tabs.map((tab, i) => (i === at ? mount : tab));
      return { tabs, active: mount.name, asked: state.asked + 1, gone: state.gone.filter((name) => name !== mount.name) };
    }),
  refreshPage: (mount) =>
    set((state) => ({
      tabs: state.tabs.map((tab) => (tab.name === mount.name ? mount : tab)),
      gone: state.gone.filter((name) => name !== mount.name),
    })),
  markGone: (name) => {
    const state = get();
    if (state.gone.includes(name) || !state.tabs.some((tab) => tab.name === name)) return false;
    set({ gone: [...state.gone, name], answers: without(state.answers, name) });
    return true;
  },
  setAnswers: (name, answers) => set((state) => ({ answers: { ...state.answers, [name]: answers } })),
  showPage: (name) => set((state) => ({ active: name, asked: state.asked + (name === null ? 0 : 1) })),
  closePage: (name) =>
    set((state) => ({
      tabs: state.tabs.filter((tab) => tab.name !== name),
      gone: state.gone.filter((gone) => gone !== name),
      answers: without(state.answers, name),
      active: state.active === name ? null : state.active,
    })),
  movePage: (name, index) =>
    set((state) => ({ tabs: moveItem(state.tabs, state.tabs.findIndex((tab) => tab.name === name), index) })),
  setGuideOpen: (open) => {
    writeGuideOpen(open);
    set({ guideOpen: open });
  },
  reset: () => set({ tabs: [], gone: [], answers: {}, active: null, guideOpen: readGuideOpen(), frameRequest: null }),
}));

/** The page tab shown in the center, if any. */
export function useActivePage(): ListedPageMount | null {
  return useMountedPages((state) => state.tabs.find((tab) => tab.name === state.active) ?? null);
}
