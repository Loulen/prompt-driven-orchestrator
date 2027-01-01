/**
 * The tabs of the editor: loading the list, opening, closing and switching pipelines, the selection.
 */

import { renamesAnswered } from "./pipelineRows";
import type { StoreApi } from "zustand";
import type { PipelineScope } from "../model/pipeline";
import { fetchRunPipeline } from "../../run/api/runPipeline";
import { fetchPipeline, fetchPipelines } from "../api/pipelines";
import { fetchPipelineVersion } from "../api/versions";
import { loadTabsDisabled, saveTabsDisabled } from "../../lib/uiPrefs";
import { refusalSentence } from "../../shared/authorization/refusal";
import type { EditState } from "./editState";
import { hasUnsavedWork, versionTabId } from "./editState";
import type { OpenPipeline, Selection } from "./editState";
import { afterClose, droppedHistory, leftTabs, replaceWithTab, placeOpenedTab, placeTabBehind, switchedTab } from "./tabHistory";
import { moveItem } from "../../lib/moveItem";
import { askCenter } from "./centerAsk";

type Set = StoreApi<EditState>["setState"];
type Get = StoreApi<EditState>["getState"];

export function tabsSlice(set: Set, get: Get): Partial<EditState> {
  /** Bring the open tab `id` to the front, or say it was asked for again there. */
  const bringForward = (id: string) =>
    set((s) => ({ ...switchedTab(s, id), frontAsked: s.frontAsked + (s.activeTabId === id ? 1 : 0) }));
  return {
  pipelines: [],
  pipelinesRefused: null,
  openTabs: [],
  activeTabId: null,
  frontAsked: 0,
  selection: { kind: "none", id: null },
  tabSelections: {},
  scrollToPort: null,
  lastSavedAt: {},
  history: {},
  lastRekey: null,
  singleTabMode: loadTabsDisabled(),
  pendingSingleTab: null,

  loadPipelines: async () => {
    try {
      const pipelines = await fetchPipelines();
      await renamesAnswered();
      set({ pipelines, pipelinesRefused: null });
    } catch (error) {
      // A refused read empties the list and says why (CORE-248); anything else keeps it.
      const refused = refusalSentence(error);
      if (refused !== null) set({ pipelines: [], pipelinesRefused: refused });
    }
  },

  showListedDraft: (id, draft) => {
    set((s) => ({ pipelines: s.pipelines.map((p) => (p.id === id ? { ...p, draft } : p)) }));
  },

  openPipeline: async (id: string, scope?: PipelineScope, stillAsked?: () => boolean) => {
    const wanted = !stillAsked || stillAsked() ? askCenter(id) : () => false;
    const existing = get().openTabs.find((t) => t.id === id);
    if (existing) {
      if (wanted()) bringForward(id);
      return;
    }
    try {
      // Pass the list entry's scope so a `library` (or `user`) pipeline opens
      // from its own store rather than a same-named repo file (#216).
      const detail = await fetchPipeline(id, scope);
      const inFront = wanted();
      if (!inFront && !stillAsked) return;
      const tab: OpenPipeline = {
        id,
        scope: detail.scope,
        pipeline: detail.pipeline,
        prompts: detail.prompts,
        diagnostics: detail.diagnostics ?? [],
        dirty: false,
        externalDirty: false,
        libraryId: null,
        libraryScope: null,
      };
      // Single-tab mode replaces the current tab (or parks for confirmation);
      // multi-tab appends (#342).
      set((s) => (inFront ? placeOpenedTab(s, tab) : placeTabBehind(s, tab)));
    } catch {
      // ignore
    }
  },

  openRunPipeline: async (runId: string, ready?: Promise<void>) => {
    const tabId = `__run__${runId}`;
    const wanted = askCenter(tabId);
    const existing = get().openTabs.find((t) => t.id === tabId);
    if (existing) {
      bringForward(tabId);
      return;
    }
    try {
      const detail = await fetchRunPipeline(runId);
      await ready;
      if (!wanted()) return;
      const tab: OpenPipeline = {
        id: tabId,
        scope: "run",
        pipeline: detail.pipeline,
        prompts: detail.prompts,
        diagnostics: detail.diagnostics ?? [],
        dirty: false,
        externalDirty: false,
        runId,
        libraryId: null,
        libraryScope: null,
      };
      // Single-tab mode replaces the current tab (or parks for confirmation);
      // multi-tab appends (#342).
      set((s) => placeOpenedTab(s, tab));
    } catch {
      // ignore
    }
  },

  openPipelineVersion: async (pipelineId: string, number: number) => {
    const tabId = versionTabId(pipelineId, number);
    const wanted = askCenter(tabId);
    if (get().openTabs.some((t) => t.id === tabId)) {
      bringForward(tabId);
      return;
    }
    try {
      const version = await fetchPipelineVersion(pipelineId, number);
      if (!wanted()) return;
      const tab: OpenPipeline = {
        id: tabId,
        scope: "instance",
        pipeline: version.pipeline,
        prompts: version.prompts,
        diagnostics: [],
        dirty: false,
        externalDirty: false,
        version: {
          pipelineId,
          number: version.number,
          title: version.title,
          author: version.author,
          savedAt: version.saved_at,
        },
        libraryId: null,
        libraryScope: null,
      };
      set((s) => placeOpenedTab(s, tab));
    } catch {
      // ignore
    }
  },

  closeRunPipeline: (runId: string) => {
    get().closeTab(`__run__${runId}`);
  },

  closeTab: (id: string) => {
    set((s) => {
      const tabs = s.openTabs.filter((t) => t.id !== id);
      let activeTabId = s.activeTabId;
      if (s.activeTabId === id) {
        activeTabId = tabs.length > 0 ? tabs[tabs.length - 1].id : null;
      }
      // DROP this tab's undo history (ADR-0014): the slot would otherwise leak,
      // and a reused tab id (e.g. reopening `__run__<runId>`) would inherit a
      // stale stack. `closeRunPipeline` routes through here, so it inherits this.
      return {
        openTabs: tabs,
        activeTabId,
        selection: { kind: "none", id: null },
        ...afterClose(s, [id], tabs, activeTabId),
        history: droppedHistory(s.history, id),
      };
    });
  },

  closeTabs: (ids: string[]) => {
    set((s) => {
      const drop = new Set(ids);
      const tabs = s.openTabs.filter((t) => !drop.has(t.id));
      const activeClosed = s.activeTabId != null && drop.has(s.activeTabId);
      // Recompute the active tab ONCE, and only when the active one closed —
      // never point it at a tab in `drop`. Rightmost survivor (mirror
      // `closeTab`/`removePipeline`), or null when everything closed.
      const activeTabId = activeClosed
        ? (tabs.length > 0 ? tabs[tabs.length - 1].id : null)
        : s.activeTabId;
      // Only reset `selection` when the active tab was closed — the
      // `removePipeline` semantics, NOT the unconditional reset of `closeTab`.
      // Keeping the reference stable when a background tab closes avoids a
      // needless render-phase reconciliation pass (#247/#320).
      const selection = activeClosed ? { kind: "none" as const, id: null } : s.selection;
      // DROP each closed tab's undo history by id (ADR-0014). Missing an id
      // would leak its stack and let a reused id inherit a stale one.
      const history = ids.reduce((h, id) => droppedHistory(h, id), s.history);
      return { openTabs: tabs, activeTabId, selection, ...afterClose(s, ids, tabs, activeTabId), history };
    });
  },

  moveTab: (id: string, index: number) => {
    set((s) => {
      const from = s.openTabs.findIndex((t) => t.id === id);
      if (from < 0) return {};
      return { openTabs: moveItem(s.openTabs, from, index) };
    });
  },

  setSingleTabMode: (v: boolean) => {
    // Persist AT THE CHANGE (Trap B): the pref is per-client, independent of the
    // daemon and of the numeric Save button. Update the store so the seams read
    // the mode hot without touching localStorage.
    saveTabsDisabled(v);
    set({ singleTabMode: v });
    if (!v) return; // disabling never closes anything — accumulation resumes.
    const s = get();
    if (s.openTabs.length <= 1) return; // already at most one tab
    const victims = s.openTabs.filter((t) => t.id !== s.activeTabId);
    if (victims.length === 0) return;
    if (victims.some(hasUnsavedWork)) {
      // Park (tab === null ⇒ collapse: keep the active tab, close the rest).
      set({ pendingSingleTab: { tab: null, victims } });
    } else {
      get().closeTabs(victims.map((t) => t.id));
    }
  },

  confirmPendingSingleTab: () => {
    const p = get().pendingSingleTab;
    if (!p) return;
    if (p.tab) {
      // Open-replace: apply the parked tab as the sole tab.
      set((s) => replaceWithTab(s, p.tab!, p.victims));
    } else {
      // Enable-collapse: close the others, keep the active tab. `closeTabs`
      // already drops their history and leaves the active selection intact.
      get().closeTabs(p.victims.map((t) => t.id));
      set({ pendingSingleTab: null });
    }
  },

  cancelPendingSingleTab: () => set({ pendingSingleTab: null }),

  setActiveTab: (id: string) => {
    askCenter(id);
    bringForward(id);
  },

  leaveTabs: () => {
    askCenter(null);
    set((s) => leftTabs(s));
  },

  setSelection: (sel: Selection) => {
    set({ selection: sel });
  },

  setScrollToPort: (port: string | null) => {
    set({ scrollToPort: port });
  },

  };
}
