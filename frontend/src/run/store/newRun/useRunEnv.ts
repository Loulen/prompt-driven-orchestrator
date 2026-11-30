import { useMemo, useState } from "react";
import { rowErrors, toDeclared, type EnvRow } from "../../../workspace/model/envVars";
import { useInheritedEnv } from "../../../workspace/store/useEnvLayer";

/**
 * New Run's « Env » (CORE-382): the Run layer of the declared variables, over the
 * instance's and the chosen Projet's (read while the form is open in Run mode). Each
 * opening starts with no variable and the row collapsed.
 */
export function useRunEnv(open: boolean, projectId: string | null, mode: string) {
  const [rows, setRows] = useState<EnvRow[]>([]);
  const [expanded, setExpanded] = useState(false);
  // Reset at each opening, during the render (no effect to wait for).
  const [openedFor, setOpenedFor] = useState(open);
  if (openedFor !== open) {
    setOpenedFor(open);
    if (open) {
      setRows([]);
      setExpanded(false);
    }
  }
  const inherited = useInheritedEnv(projectId, open && mode === "run");
  const declared = useMemo(() => toDeclared(rows), [rows]);
  const valid = useMemo(() => rowErrors(rows).size === 0, [rows]);
  return { rows, setRows, expanded, setExpanded, inherited, declared, valid };
}

export type RunEnv = ReturnType<typeof useRunEnv>;
