import { useCallback, useEffect, useState } from "react";
import UnifiedLeftPanel from "../app/UnifiedLeftPanel";
import { useProjects, useRuns } from "../app/useAppData";
import { useDaemonEvents } from "../app/useDaemonEvents";
import ArchiveIncompleteBanner from "../run/components/ArchiveIncompleteBanner";
import { useSelectedRunGestures } from "../run/store/gestureRightsStore";
import { usePresences } from "../run/store/presences";
import { useDaemonSocket } from "../run/store/useDaemonSocket";
import { useSelectedRun } from "../run/store/useSelectedRun";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import Toaster from "../shared/ui/Toaster";
import { useTriggers } from "../trigger/store/useTriggers";

const nothing = () => {};

/**
 * The app around the Runs list, as `app/App.tsx` feeds it: the lists read from the daemon, its event stream,
 * the Run selected and its banner, the toasts. `first` is the Run of the address; `give` hands over the choice
 * of a Run from elsewhere than the list; `said` hears what the list asks of the app.
 */
export default function RunsListHost({ first, give, said }: { first: string | null; give: (select: (runId: string | null) => void) => void; said: (line: string) => void }) {
  const { subscribe } = useDaemonSocket();
  const { runs, refresh: refreshRuns } = useRuns();
  const { projects, deleted, refresh: refreshProjects } = useProjects();
  const { triggers, refresh: refreshTriggers } = useTriggers();
  const { run, select: read, refresh: refreshRun } = useSelectedRun();
  const [selected, setSelected] = useState(first);
  const [shown, setShown] = useState(true);
  const select = useCallback((runId: string | null) => (setSelected(runId), read(runId)), [read]);
  useEffect(() => {
    void refreshRuns();
    void refreshProjects();
    void refreshTriggers();
    read(first);
  }, [refreshRuns, refreshProjects, refreshTriggers, read, first]);
  useEffect(() => {
    give(select);
  }, [give, select]);
  usePresences(selected);
  useSelectedRunGestures(run);
  useDaemonEvents({
    subscribe, refreshRuns, refreshRun, refreshTriggers, refreshProjects, selectedTriggerId: null, refreshSessions: nothing,
    setTriggersPaused: nothing, refreshTriggersPaused: nothing, bumpFiresRefreshKey: nothing,
  });
  return (
    <ExtensionContextProvider selectedRun={run?.run_id === selected ? run : null} runs={runs} projects={projects}>
      <button type="button" onClick={() => setShown((on) => !on)}>
        Left panel
      </button>
      {shown && <UnifiedLeftPanel
        runs={runs}
        selectedRunId={selected}
        selectedRunArchived={run?.status === "archived" && run.run_id === selected}
        onSelectRun={(runId) => (said(`open ${runId}`), select(runId))}
        onNewRun={() => said("new run")}
        triggers={triggers}
        onSelectTrigger={(id) => said(`trigger ${id}`)}
        projects={projects}
        deletedProjects={deleted}
        onOpenProjectSettings={(entry) => said(`settings ${JSON.stringify(entry)}`)}
      />}
      <ArchiveIncompleteBanner run={run} />
      <Toaster />
    </ExtensionContextProvider>
  );
}
