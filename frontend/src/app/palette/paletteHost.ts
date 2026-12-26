import { create } from "zustand";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import type { RunStatus } from "../../shared/generated/RunStatus";
import type { Trigger } from "../../shared/generated/Trigger";

/**
 * The item selected in the interface, as the command field acts on it: a
 * Run, a node of the Run on screen, a Trigger, or the Pipeline of the editor
 * tab.
 */
export type PaletteSelection =
  | { kind: "run"; run: { id: string; name: string | null; pipeline: string; status: RunStatus; attributes: Record<string, string> } }
  | {
      kind: "node";
      run: { id: string; status: RunStatus };
      node: {
        id: string;
        name: string | null;
        type: string | null;
        status: NodeStatus;
        iter: number;
        /** Its latest iteration is interactive and its session lives: « Auto-approve when ready » applies. */
        releasable?: boolean;
        /** Its latest iteration's completion is released (« Auto-approve when ready » armed). */
        released?: boolean;
        /** Why it settled: a lost Runner's node is relaunched, not retried. */
        failureReason?: string | null;
        /** What its Retry replays reads: the last item of a node run once per item, whose status tells the node's others too. */
        retryStatus?: NodeStatus;
      };
    }
  | { kind: "trigger"; trigger: Trigger }
  | { kind: "pipeline"; pipeline: { id: string; name: string; attributes: Record<string, string> } };

/**
 * What the app shell hands the command field: its lists, the selection, and
 * the gestures it opens. The palette reads it when it opens; without a shell
 * (a test of the top bar alone) it lists the commands only.
 */
export interface PaletteHost {
  runs: RunListEntry[];
  triggers: Trigger[];
  selection: PaletteSelection | null;
  openRun: (runId: string) => void;
  openTrigger: (triggerId: string) => void;
  newRun?: () => void;
  /** Why New run is greyed (no Projet allows creating a Run, CORE-5 / CORE-205), else absent. */
  newRunRefused?: string;
  newTrigger?: () => void;
  openSettings?: () => void;
  /** Settings › Appearance (« Customize appearance »). */
  openAppearance?: () => void;
  openStats?: () => void;
  /** The Bug report window, prefilled with the selection. */
  reportBug?: () => void;
  /** The « Set up starter pipelines » window (CORE-522). */
  setupStarterPipelines?: () => void;
}

const NONE: PaletteHost = {
  runs: [],
  triggers: [],
  selection: null,
  openRun: () => {},
  openTrigger: () => {},
};

export const usePaletteHost = create<{ host: PaletteHost; setHost: (host: PaletteHost) => void }>((set) => ({
  host: NONE,
  setHost: (host) => set({ host }),
}));
