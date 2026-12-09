import { useCallback } from "react";
import { usePending } from "../../shared/ui/kit";
import { resumeRun } from "../api/commands";
import { useWhyNotOnRun } from "./gestureRightsStore";

/**
 * Resume a Run set aside without answering (ADR-0133): its Reprise, for whoever
 * wants its live terminal back. `refused`: why the caller may not, greyed.
 */
export function useResumeSetAside(runId: string): { resume: () => void; pending: boolean; refused: string | undefined } {
  const whyNot = useWhyNotOnRun(runId);
  const { pending, run } = usePending();
  const resume = useCallback(() => {
    // The request names its own failure (« Resuming run »), a refusal with it.
    void run(() => resumeRun(runId)).catch(() => {});
  }, [run, runId]);
  return { resume, pending, refused: whyNot("resume_run") };
}
