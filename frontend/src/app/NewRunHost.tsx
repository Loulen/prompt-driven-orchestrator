import type { useLaunchActions } from "./useLaunchActions";
import type { useSurfaces } from "./useSurfaces";
import { lazyView } from "../shared/lib/lazyView";
import AppLayer from "./AppLayer";

const NewRunModal = lazyView(() => import("../run/components/NewRunModal"), { shownWhen: (p) => p.open, closedBy: (p) => p.onClose });

interface Props {
  launch: ReturnType<typeof useLaunchActions>;
  openSettings: ReturnType<typeof useSurfaces>["openSettings"];
  /** The Run was created, and New Run is closed. */
  onCreated: (runId: string) => void;
  onTriggerSaved: () => void;
  /** #824: the one thing a tour cannot do by observing — the training repo is
   *  not in recents (nothing has run in it), so the step that says "click the
   *  magnifier" also says where it opens. Undefined outside a tour. */
  repoExplorerStartPath?: string;
}

/** New Run, in front of the surface under the top bar or behind it: the last one opened is in front. */
export default function NewRunHost({ launch, openSettings, onCreated, onTriggerSaved, repoExplorerStartPath }: Props) {
  return (
    // Behind, not drawn: the surface covers it, and its scrim would dim the top bar.
    <AppLayer behind={launch.behind.newRun} behindClassName="invisible" returnFocus data-testid="new-run-layer">
      <NewRunModal
        open={launch.newRunModalOpen}
        onClose={launch.handleCloseNewRunModal}
        onCreated={(runId) => {
          launch.handleCloseNewRunModal();
          onCreated(runId);
        }}
        openIntent={launch.openIntent}
        onTriggerSaved={onTriggerSaved}
        // #691: the one programmatic door into Settings from New Run — lands on the section,
        // pulses it once; New Run stays mounted underneath.
        onManageStagingProfiles={() => openSettings({ category: "sandbox", section: "staging-profiles" })}
        repoExplorerStartPath={repoExplorerStartPath}
      />
    </AppLayer>
  );
}
