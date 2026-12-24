import { closeStarterSetup, useStarterSetup } from "../../store/starterSetup";
import { lazyView } from "../../../shared/lib/lazyView";

const StarterSetupModal = lazyView(() => import("./StarterSetupModal"), { closedBy: (p) => p.onClose });

/**
 * The « Set up starter pipelines » window while it is open, mounted once by
 * the app shell: the Run it creates is opened by `onCreated`.
 */
export default function StarterSetupHost({ onCreated }: { onCreated: (runId: string) => void }) {
  const open = useStarterSetup((s) => s.open);
  if (!open) return null;
  return (
    <StarterSetupModal
      onClose={closeStarterSetup}
      onCreated={(runId) => {
        closeStarterSetup();
        onCreated(runId);
      }}
    />
  );
}
