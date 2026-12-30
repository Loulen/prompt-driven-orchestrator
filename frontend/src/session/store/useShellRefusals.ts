import { useCallback, useMemo } from "react";
import type { OperationQuestion } from "../../shared/authorization/api";
import { useRefusals } from "../../shared/authorization/useRefusals";

/** What opening the shell of a Run depends on: its Projet, and whether it is sandboxed. */
export interface ShellRun {
  project_id?: string | null;
  sandboxed?: boolean;
}

const keyOf = (run: ShellRun) => JSON.stringify([run.project_id ?? null, !!run.sandboxed]);

/**
 * Why the caller may not open the shell of each of `runs`, `undefined` when
 * they may: `session` × `create` in the Run's Projet, saying where the shell
 * runs, as the daemon asks it (ACD-717). Asked once per Projet and place, not
 * per Run; pass only the Runs a shell is offered on.
 */
export function useShellRefusals(runs: readonly ShellRun[]): (run: ShellRun) => string | undefined {
  const keys = JSON.stringify([...new Set(runs.map(keyOf))].sort());
  const operations = useMemo(
    () =>
      (JSON.parse(keys) as string[]).map((key): OperationQuestion => {
        const [project, sandboxed] = JSON.parse(key) as [string | null, boolean];
        return {
          resource: "session",
          verb: "create",
          projects: project ? [project] : [],
          place: sandboxed ? "container" : "machine",
        };
      }),
    [keys],
  );
  const refusals = useRefusals(operations);
  return useCallback((run) => refusals[(JSON.parse(keys) as string[]).indexOf(keyOf(run))], [refusals, keys]);
}
