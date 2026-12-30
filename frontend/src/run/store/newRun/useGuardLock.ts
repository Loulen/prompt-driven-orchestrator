import { useMemo } from "react";
import { useRefusals } from "../../../shared/authorization/useRefusals";
import { writeGuardOperations } from "../../../trigger/store/useTriggerRefusals";
import type { OpenIntent } from "../../model/openIntent";
import type { NewRunState } from "./useNewRunState";

/** The guard of the Trigger form, and whether the caller may write it. */
export interface GuardLock {
  /** The command the form saves: the one typed, or the saved one while locked. */
  guardCommand: string;
  /** The guard the edited Trigger has (`""` for none); `null` for a new Trigger. */
  savedGuard: string | null;
  /** Why the caller may not write the guard (ACD-717): its field is locked. */
  guardRefusal: string | undefined;
}

/**
 * Whether the caller may write the guard of the Trigger the form creates or
 * edits, asked in the Projet it launches in (and in the one it leaves).
 * Refused, the form keeps the guard as it is, whatever was typed before; the
 * rest of the Trigger stays editable.
 */
export function useGuardLock(open: boolean, openIntent: OpenIntent, state: NewRunState): GuardLock {
  const { mode, editingTriggerId, projectId, guardCommand } = state;
  const trigger = openIntent.kind === "edit-trigger" && openIntent.trigger.id === editingTriggerId ? openIntent.trigger : null;
  const id = trigger?.id ?? null;
  const from = trigger?.project_id ?? null;
  const operations = useMemo(
    () => writeGuardOperations(id === null ? null : { id, project_id: from }, projectId),
    [id, from, projectId],
  );
  const guardRefusal = useRefusals(operations, open && mode === "trigger").find((refusal) => refusal !== undefined);
  const savedGuard = trigger ? (trigger.guard_command ?? "") : null;
  return { guardCommand: guardRefusal ? (savedGuard ?? "") : guardCommand, savedGuard, guardRefusal };
}
