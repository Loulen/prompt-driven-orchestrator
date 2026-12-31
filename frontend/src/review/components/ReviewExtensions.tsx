import { useEffect, type ReactNode } from "react";
import { useProjects, useRuns } from "../../app/useAppData";
import ExtensionContextProvider from "../../shared/extensions/ExtensionContextProvider";
import type { RunState } from "../../shared/generated/RunState";
import Toaster from "../../shared/ui/Toaster";

/**
 * What the extensions' actions of the Review page (#30) need around them: the
 * page's Run as the selected Run, with its Projet (the Runs list's rule, hence
 * the Runs and the Projets), the tooltips of their buttons and the toasts of
 * their commands.
 */
export default function ReviewExtensions({ run, children }: { run: RunState | null; children: ReactNode }) {
  const { runs, refresh: refreshRuns } = useRuns();
  const { projects, refresh: refreshProjects } = useProjects();
  useEffect(() => {
    void refreshRuns();
    void refreshProjects();
  }, [refreshRuns, refreshProjects]);
  return (
    <>
      <ExtensionContextProvider selectedRun={run} runs={runs} projects={projects}>
        {children}
        <Toaster />
      </ExtensionContextProvider>
    </>
  );
}
