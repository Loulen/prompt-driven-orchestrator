import { createElement } from "react";
import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { vi } from "vitest";
import App from "../app/App";
import { usePalette } from "../app/palette/paletteStore";
import { resetAppearance } from "../hooks/useAppearance";
import { resetCompactNodes } from "../hooks/useCompactNodes";
import { resetPageMode } from "../hooks/usePageMode";
import { resetPanelCollapse } from "../hooks/usePanelCollapse";
import { resetWiringSession } from "../lib/wiringSession";
import type { EditorPipelineDef } from "../pipeline/model/pipeline";
import { startDraftSessions } from "../pipeline/store/draftSessions";
import { useEditStore } from "../pipeline/store/editStore";
import { VANILLA_CHANNEL_NAME } from "../platform/model/updateStatus";
import { useMountedPages } from "../platform/store/mountedPages";
import { resetDiskHealth } from "../run/store/diskHealth";
import { resetDrafts } from "../run/store/draftStore";
import { useLandedNode } from "../run/store/landedNode";
import { resetRunCosts } from "../run/store/runCosts";
import { resetArchiving } from "../run/store/runsList/archivingRuns";
import { resetRetrying } from "../run/store/runsList/retryingTeardowns";
import { resetTerminalFocusIntent } from "../session/model/terminalFocusIntent";
import { resetActorsForTests } from "../shared/actors/store";
import { resetCloseGuards } from "../shared/extensions/closeGuard";
import { followDeepLink, usePages } from "../shared/extensions/deepLink";
import { resetPipelineReturn } from "../shared/extensions/pipelineLinkReturn";
import { resetExtensions } from "../shared/extensions/store";
import { useSupportAgent } from "../session/store/supportAgentStore";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { RunState } from "../shared/generated/RunState";
import type { Trigger } from "../shared/generated/Trigger";
import { resetOperations } from "../shared/http/operations";
import { resetToasts } from "../shared/ui/toast";
import type { Project } from "../workspace/model/project";
import { layOut } from "./canvasPage";
import { pipelineDaemon, PageSocket } from "./pipelineDaemon";
import { clock } from "./runs";
import { settingsDaemon } from "./settingsDaemon";
import { settle } from "./steps";
// Loaded with this file: a held clock does not wait for the parts that load when they are shown.
import "../app/RightPane";
import "../marketplace/components/MarketplaceSurface";
import "../pipeline/components/EditCanvas";
import "../pipeline/components/PipelinesPane";
import "../platform/components/ChangelogModal";
import "../review/components/DiffTab";
import "../run/components/MarkdownArtifactModal";
import "../run/components/NewRunModal";
import "../run/components/chat/ChatModePage";
import "../settings/components/SettingsSurface";
import "../stats/components/StatsModal";
import "../trigger/components/TriggersListPanel";

/** What the modules of the page remember, forgotten between two openings. */
const RESETS = [resetAppearance, resetExtensions, resetToasts, resetActorsForTests, resetArchiving, resetCloseGuards, resetCompactNodes, resetDiskHealth, resetDrafts, resetOperations, resetPageMode, resetPanelCollapse, resetPipelineReturn, resetRetrying, resetRunCosts, resetTerminalFocusIntent, resetWiringSession];

/**
 * The whole app over a daemon in memory, opened at an address: the scenarios of the shell follow
 * its links, its lists, its windows and what the daemon says while it is open.
 */
export let daemon: ReturnType<typeof pipelineDaemon>;
let undo: (() => void)[] = [];

export interface World {
  pipelines?: Record<string, EditorPipelineDef>;
  runs?: Record<string, { run: RunState; entry?: Partial<RunListEntry>; pipeline: EditorPipelineDef }>;
  triggers?: Trigger[];
  projects?: Project[];
  before?: (d: typeof daemon) => void;
}
export const listed = (run: RunState, over: Partial<RunListEntry> = {}): RunListEntry => ({
  run_id: run.run_id, pipeline_name: run.pipeline_name, status: run.status, stalled: false, started_at: run.started_at ?? null, name: run.name ?? undefined, effective_repo: "/code/shop", ...over,
}) as RunListEntry;
export const trigger = (id: string, pipeline: string, over: Partial<Trigger> = {}): Trigger => ({
  id, name: id, pipeline_id: pipeline, pipeline_name: pipeline, target_repo: "/code/shop", input_template: "", variables: {}, cron: "0 3 * * *", overlap_policy: "skip", auto_name: true, enabled: true, ...over,
}) as Trigger;

/** The panels stand side by side: their group reads their order from where they are. */
function sideBySide() {
  Object.defineProperty(HTMLElement.prototype, "offsetLeft", {
    configurable: true,
    get(this: HTMLElement) { return this.dataset.panel ? 100 * [...this.parentElement!.children].indexOf(this) : 0; },
  });
  return () => void delete (HTMLElement.prototype as { offsetLeft?: number }).offsetLeft;
}

/** Opens the app at `address` (`#/runs/r1`). */
export async function openShell(address = "", { pipelines = {}, runs = {}, triggers = [], projects = [], before }: World = {}) {
  vi.useFakeTimers({ now: Date.parse(clock("10:00")) });
  vi.stubEnv("TZ", "UTC");
  window.history.replaceState(null, "", `/${address}`);
  undo = [layOut(), sideBySide(), startDraftSessions(useEditStore)];
  const settings = settingsDaemon().settings();
  daemon = pipelineDaemon(pipelines, Object.fromEntries(Object.entries(runs).map(([id, r]) => [id, { pipeline: r.pipeline, prompts: {}, run: r.run }])), { projects });
  const state = { runs, triggers, paused: false };
  daemon.on("GET /runs", ({ query }: { query: Record<string, string> }) => (query.archived ? [] : Object.values(state.runs).map((r) => listed(r.run, r.entry))));
  for (const id of Object.keys(runs)) daemon.on(`GET /runs/${id}`, () => state.runs[id].run);
  daemon.on("GET /triggers", () => state.triggers);
  daemon.on("GET /triggers/health", () => ({ paused: state.paused }));
  daemon.on("GET /sessions", { sessions: [], live: 0, cap: 20 });
  daemon.on("GET /runs/presences", []);
  daemon.on("GET /projects/deleted", []);
  daemon.on("GET /settings", settings);
  daemon.on("GET /ext", []);
  daemon.on("GET /pages", []);
  daemon.on("GET /marketplace", { extensions: [] });
  daemon.on("GET /update", { channel_name: VANILLA_CHANNEL_NAME, installed_version: "1.0.0", core_version: "1.0.0", latest_version: null, newer_available: false, check_enabled: false });
  daemon.on("GET /sessions/support", { alive: false, session: "s", agent: null, last_choice: null });
  before?.(daemon);
  const view = render(createElement(App));
  await settle(500);
  /** What the page read to open. */
  const reads = daemon.sent(/./);
  return { ...view, state, reads };
}
export async function closeShell() {
  // Closed already by a scenario that opens it several times.
  if (undo.length === 0) return;
  // The hand lets go: a divider of the panels held over the end of the page would look for its panel later.
  fireEvent.pointerUp(document.body);
  cleanup();
  await vi.advanceTimersByTimeAsync(0);
  for (const each of undo.splice(0)) each();
  for (const reset of RESETS) reset();
  useEditStore.setState(useEditStore.getInitialState(), true);
  usePages.setState(usePages.getInitialState(), true);
  useSupportAgent.setState(useSupportAgent.getInitialState(), true);
  usePalette.setState(usePalette.getInitialState(), true);
  useMountedPages.setState(useMountedPages.getInitialState(), true);
  useLandedNode.setState(useLandedNode.getInitialState(), true);
  delete document.documentElement.dataset.brand;
  window.history.replaceState(null, "", "/");
  localStorage.clear();
  sessionStorage.clear();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
}
/** Follows a link the app shows: it moves the address itself, and remembers where from. */
export async function follow(link: string) {
  act(() => followDeepLink(link));
  await settle(300);
}
/** Goes to an address written in the bar, or by a link of a page of its own: the browser says the move, twice. */
export async function typed(hash: string) {
  const from = window.location.href;
  window.history.pushState(null, "", hash);
  // The first follower may write another address: the browser still says the one it went to.
  const to = window.location.href;
  window.dispatchEvent(new PopStateEvent("popstate"));
  window.dispatchEvent(new HashChangeEvent("hashchange", { oldURL: from, newURL: to }));
  await settle(300);
}
/** The browser's « Back ». */
export async function back() {
  window.history.back();
  await settle(300);
}
export { PageSocket };
