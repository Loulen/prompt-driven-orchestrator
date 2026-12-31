import { useEndedOn } from "../../run/store/runsList/archivedRunRows";
import type { RunState } from "../../shared/generated/RunState";
import type { OpenPipeline } from "./editState";

/**
 * The Run the canvas draws, and the status it ended on when it is archived.
 * The live status applies only when the active tab is the Run-scoped tab of the
 * loaded RunState: otherwise (a template pipeline, a different Run) every node
 * stays "pending". An archived Run whose row is held says what it ended on
 * before its state arrives.
 */
export function useActiveRunState(tab: OpenPipeline | undefined, runState: RunState | null | undefined) {
  const activeRunState = tab?.runId && runState && tab.runId === runState.run_id ? runState : null;
  return { activeRunState, endedOn: useEndedOn(tab?.runId, activeRunState?.status) };
}
