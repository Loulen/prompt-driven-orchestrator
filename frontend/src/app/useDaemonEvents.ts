import { useEffect, useRef } from "react";
import { announceArchivedRunsChanged } from "../run/store/runsList/useArchivedRuns";
import { noteArchived } from "../run/store/runsList/archivedSinceLoad";
import { teardownSettled } from "../run/store/runsList/retryingTeardowns";
import type { useDaemonSocket } from "../run/store/useDaemonSocket";
import { useEditStore } from "../pipeline/store/editStore";
import { trailingWindow } from "../shared/lib/trailingWindow";
import { refreshGestureRights } from "../run/store/gestureRightsStore";
import { announceHarnessCatalogueChanged } from "../harness/store/useHarnessCatalog";
import { announceSettingsWritten } from "../settings/store/useSettings";
import { announceLaunchOfferChanged } from "../run/store/useLaunchTargets";
import { syncAppearance } from "../hooks/useAppearance";
import { useExtensionsStore } from "../shared/extensions/store";
import { announceInstalledExtensionsChanged } from "../settings/store/useInstalledExtensions";
import { useSupportAgent } from "../session/store/supportAgentStore";

/** What the live stream refreshes. */
export interface DaemonEventTargets {
  subscribe: ReturnType<typeof useDaemonSocket>["subscribe"];
  selectedTriggerId: string | null;
  refreshRuns: () => void;
  refreshRun: () => void;
  refreshSessions: () => void;
  refreshTriggers: () => void;
  refreshProjects: () => void;
  setTriggersPaused: (paused: boolean) => void;
  /** Read the global Trigger pause again from the daemon. */
  refreshTriggersPaused: () => void;
  bumpFiresRefreshKey: () => void;
}

/** The shell's dispatch of the daemon's `/ws` messages. */
export function useDaemonEvents({
  subscribe,
  selectedTriggerId,
  refreshRuns,
  refreshRun,
  refreshSessions,
  refreshTriggers,
  refreshProjects,
  setTriggersPaused,
  refreshTriggersPaused,
  bumpFiresRefreshKey,
}: DaemonEventTargets) {
  const reloadPipeline = useEditStore((s) => s.reloadPipeline);
  const showListedDraft = useEditStore((s) => s.showListedDraft);
  const loadPipelines = useEditStore((s) => s.loadPipelines);
  // #368: mirror readable inside the stable WS callback (App.tsx subscribe
  // effect) without widening its deps — same latest-value idiom as
  // currentIdRef in useSelectedRun. A ref read during render is banned by
  // react-hooks/refs (see note ~L148), but here read/write are outside render.
  const selectedTriggerIdRef = useRef<string | null>(null);

  // #368: keep the ref in step with the selected Trigger so the stable WS
  // callback below reads the committed value, not the stale-null closure.
  useEffect(() => {
    selectedTriggerIdRef.current = selectedTriggerId;
  }, [selectedTriggerId]);

  // The latest refreshers, so the batched calls below survive a change of
  // them (another Run selected) instead of being dropped with the effect.
  const refreshers = useRef({ refreshRuns, refreshRun, refreshSessions });
  useEffect(() => {
    refreshers.current = { refreshRuns, refreshRun, refreshSessions };
  }, [refreshRuns, refreshRun, refreshSessions]);

  useEffect(() => {
    // ADR-0084: a burst of events costs one refresh of each list per window
    // (~300 ms), not one per event.
    const runs = trailingWindow(() => refreshers.current.refreshRuns());
    const run = trailingWindow(() => refreshers.current.refreshRun());
    const sessions = trailingWindow(() => refreshers.current.refreshSessions());
    // A cascade archives a whole tree: one read of the section Archived.
    const archived = trailingWindow(announceArchivedRunsChanged);
    // What only a resync re-reads, in one window too: the daemon may send
    // several in a burst, and the stream's own may follow one.
    const lists = trailingWindow(() => {
      // The Apparence another device may have changed meanwhile.
      void syncAppearance();
      refreshTriggers();
      refreshTriggersPaused();
      refreshProjects();
      void loadPipelines();
      announceLaunchOfferChanged();
      // The support agent may have asked « Still there? », or closed, meanwhile.
      void useSupportAgent.getState().refresh();
    });
    // A Run that starts changes its session several times in a row.
    const support = trailingWindow(() => void useSupportAgent.getState().refresh());
    // CORE-42: the gestures shown follow the rights and the Projets.
    const gestures = trailingWindow(refreshGestureRights);
    // The Actor's Apparence, kept by the daemon: the local copy painted at boot
    // gives way to it (CONTEXT.md « Apparence »).
    void syncAppearance();
    const unsubscribe = subscribe((msg) => {
      // ADR-0083 §6: back from an absence (the stream reopened, the tab shows
      // again, the network is back) or told by the daemon that this client
      // lost messages. Nothing is replayed: read the whole picture again.
      if (msg.type === "resync") {
        runs();
        archived();
        run();
        sessions();
        lists();
        gestures();
        return;
      }
      // An extension installed, removed, failed or restarted: the top bar, the
      // Settings pages and the Installed list follow, no reload.
      if (msg.type === "extensions_changed") {
        void useExtensionsStore.getState().reload();
        announceInstalledExtensionsChanged();
        return;
      }
      // A Pipeline file written (a save, a rename, an edit outside PDO): the
      // list and an open launch form read it again.
      if (msg.type === "pipeline_changed") {
        if (msg.pipeline_id) reloadPipeline(msg.pipeline_id);
        loadPipelines();
        announceLaunchOfferChanged();
        return;
      }
      // ADR-0088: a Save numbered a new version: the list (and the Save, launch
      // and history windows that read it) learn it, no editor reloads.
      if (msg.type === "pipeline_version_changed") {
        loadPipelines();
        announceLaunchOfferChanged();
        return;
      }
      // ADR-0088: the list shows who has a shared draft open, live.
      if (msg.type === "pipeline_draft_changed" && msg.pipeline_id && msg.draft) {
        showListedDraft(msg.pipeline_id, msg.draft);
        return;
      }
      // A Pipeline's validation changed (another tab or client, or a Projet
      // deleted): the indicators and the launch forms read it from the list.
      if (msg.type === "pipeline_validation_changed") {
        loadPipelines();
        announceLaunchOfferChanged();
        return;
      }
      // #348: global pause flip — reflect it live across every client. The
      // per-Trigger `enabled` state (and hence the Triggers list) is untouched,
      // so no refresh is needed; just mirror the flag.
      if (msg.type === "triggers_paused") {
        setTriggersPaused(!!msg.paused);
        return;
      }
      // The caller's support agent changed: « Still there? » in every tab,
      // answered in one, a new answer, its end.
      if (msg.type === "support_agent_changed") {
        if (msg.support_session && msg.support) {
          useSupportAgent.getState().changed(msg.support_session, msg.support);
        }
        return;
      }
      // The Run of the caller's support agent moved on: prepared, set aside,
      // resumed. What else follows a session follows below.
      if (msg.type === "hosted_session_changed" && useSupportAgent.getState().isMine(msg.session?.key)) support();
      // A harness's catalogue probed again, here or in another browser: every
      // model picker of the tab reads it anew.
      if (msg.type === "harness_catalogue_changed") {
        announceHarnessCatalogueChanged();
        return;
      }
      // A provider of Runners says their Capacité changed: the status bar's gauge.
      if (msg.type === "runner_capacity_changed") {
        sessions();
        return;
      }
      // The instance settings written elsewhere (CORE-232): an open Settings page
      // shows the new values of the fields it is not editing, New Run its offers,
      // the status bar its session cap.
      if (msg.type === "instance_settings_changed") {
        announceSettingsWritten();
        sessions();
        return;
      }
      // #552: a Projet mutation (name/harness/members) — refresh the Projet list
      // so the Runs and Triggers regrouping is live across clients. The Runs /
      // Triggers rows themselves are unchanged, so only the Projet list refetches.
      if (msg.type === "project_changed") {
        refreshProjects();
        announceLaunchOfferChanged();
        gestures();
        return;
      }
      // Trigger lifecycle (#160/#162): create/update/delete refreshes the
      // Triggers list; a fire also creates a Run, so refresh both.
      if (
        msg.type === "trigger_created" ||
        msg.type === "trigger_updated" ||
        msg.type === "trigger_deleted" ||
        msg.type === "trigger_fired"
      ) {
        refreshTriggers();
        // A `trigger_updated` about every Trigger: an extension signalled that
        // the suspensions changed, as when an Actor's rights change.
        if (msg.type === "trigger_updated" && !msg.trigger_id) gestures();
        if (msg.type === "trigger_fired") {
          runs();
          // #341 + #368: only the OPEN trigger's panel refetches, so an
          // unrelated fire doesn't flash/reload the currently-viewed history.
          // Read the ref (not selectedTriggerId) to keep this stable callback
          // out of the effect deps and dodge the stale-null closure.
          if (msg.trigger_id === selectedTriggerIdRef.current) {
            bumpFiresRefreshKey();
          }
        }
        return;
      }
      // #315: an archived run's outputs are now preserved (ADR-0020) and its
      // `/pipeline` endpoint keeps serving, so we no longer prune the open tab
      // on `run_archived`. `refreshRun` below flips the open run's status to
      // `archived`, which turns the open canvas read-only in place — the run the
      // user is watching stays put instead of vanishing, though the list no
      // longer holds it.
      runs();
      run();
      // CORE-377: an archival leaves the list for the section Archived, which
      // the daemon pages apart. The page notes the Run archived at once: the
      // list it refreshes will no longer hold it (CORE-434).
      if (msg.type === "event" && msg.event?.kind === "run_archived") {
        noteArchived(msg.event.run_id);
        archived();
      }
      // CORE-586: a teardown that left folders on the disk, or that ended
      // one: the section Archived reads its rows and its count again; a
      // Retry asked from here ends (a success says what it reclaimed).
      const kind = msg.type === "event" ? msg.event?.kind : undefined;
      if (msg.type === "event" && msg.event && (kind === "run_archive_incomplete" || kind === "run_teardown_done")) {
        teardownSettled(msg.event.run_id, kind === "run_teardown_done");
        archived();
      }
      // Node start/complete/fail/waiting transitions change the live session
      // count (#159) — keep the status-bar counter current.
      sessions();
    });
    return () => {
      unsubscribe();
      runs.cancel();
      run.cancel();
      sessions.cancel();
      archived.cancel();
      lists.cancel();
      support.cancel();
      gestures.cancel();
    };
  }, [
    subscribe,
    refreshTriggers,
    setTriggersPaused,
    refreshTriggersPaused,
    refreshProjects,
    reloadPipeline,
    showListedDraft,
    loadPipelines,
    bumpFiresRefreshKey,
  ]);
}
