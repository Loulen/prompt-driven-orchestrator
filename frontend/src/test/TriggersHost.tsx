import { useCallback, useEffect, useState } from "react";
import { useProjects } from "../app/useAppData";
import { useDaemonEvents } from "../app/useDaemonEvents";
import { useDaemonSocket } from "../run/store/useDaemonSocket";
import type { TriggerListEntry } from "../shared/generated/TriggerListEntry";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import Toaster from "../shared/ui/Toaster";
import TriggerDetailPanel from "../trigger/components/TriggerDetailPanel";
import TriggersListPanel from "../trigger/components/TriggersListPanel";
import { useTriggers } from "../trigger/store/useTriggers";
import { useTriggersPause } from "../trigger/store/useTriggersPause";

const nothing = () => {};

/**
 * The app around the Triggers, as `app/App.tsx` feeds it: their list and the global pause read from the daemon,
 * its event stream, the Trigger chosen and its detail beside. `said` hears what they ask of the app; what `runs`
 * gives is awaited by « Run now ».
 */
export default function TriggersHost({ said, runs, promptRequired }: { said: (line: string) => void; runs: () => unknown; promptRequired?: boolean }) {
  const { subscribe } = useDaemonSocket();
  const { triggers, refresh } = useTriggers();
  const { paused, setPaused, toggle, hydrate } = useTriggersPause();
  const { projects, refresh: refreshProjects } = useProjects();
  const [selected, setSelected] = useState<string | null>(null);
  const [fires, setFires] = useState(0);
  const bump = useCallback(() => setFires((n) => n + 1), []);
  useEffect(() => {
    void refresh();
    void refreshProjects();
    hydrate();
  }, [refresh, refreshProjects, hydrate]);
  useDaemonEvents({
    subscribe, refreshRuns: nothing, refreshRun: nothing, refreshTriggers: refresh, refreshProjects, selectedTriggerId: selected, refreshSessions: nothing,
    setTriggersPaused: setPaused, refreshTriggersPaused: hydrate, bumpFiresRefreshKey: bump,
  });
  const runNow = async (trigger: { id: string }) => (said(`run ${trigger.id}`), await runs());
  const edit = (trigger: { id: string }) => said(`edit ${trigger.id}`);
  const shown: TriggerListEntry | undefined = triggers.find((t) => t.id === selected);
  return (
    <ExtensionContextProvider selectedRun={null} runs={[]} projects={projects}>
      <TriggersListPanel
        triggers={triggers} selectedTriggerId={selected} onSelectTrigger={setSelected} onNewTrigger={() => said("new trigger")} onTriggersChanged={() => void refresh()}
        onRunNow={(t) => void runNow(t)} onEditTrigger={edit} paused={paused} onTogglePause={() => void toggle()} projects={projects} onOpenProjectSettings={(entry) => said(`settings ${JSON.stringify(entry)}`)}
      />
      {shown && (
        <TriggerDetailPanel
          key={shown.id} trigger={shown} onSelectRun={(id) => said(`open ${id}`)} refreshKey={fires} promptRequired={promptRequired}
          onRunNow={() => runNow(shown)} onEdit={() => edit(shown)} projectName={projects.find((p) => p.id === shown.project_id)?.name ?? null}
        />
      )}
      <Toaster />
    </ExtensionContextProvider>
  );
}
