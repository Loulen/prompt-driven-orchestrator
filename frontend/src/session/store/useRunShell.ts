import { useCallback, useState } from "react";
import { openRunShell } from "../api/sessions";
import { armTerminalFocus } from "../model/terminalFocusIntent";
import { runLabel } from "../model/terminalIdentity";
import { toastRefusal } from "../../shared/authorization/refusal";
import type { ShellResponse } from "../../shared/generated/ShellResponse";

/** The run shell opened from a finished Run (#316 / ADR-0021, #598). */
export interface OpenRunShell {
  runId: string;
  /** The tmux session to attach the shell modal to. */
  session: string;
  /** The Run's name, first in the shell's identity; `null` when it has none. */
  runName: string | null;
  /** Where it runs: in the Run's container, or on the machine. */
  place: ShellResponse["place"];
}

/**
 * The ad-hoc bash shell of a terminal Run: open (or re-attach) it, and close its
 * modal. A refusal of the caller's rights is said in a toast; any other
 * failure is silent — the daemon's gate may 409 if the worktree vanished
 * out-of-band, and nothing is actionable from a button.
 */
export function useRunShell() {
  const [shell, setShell] = useState<OpenRunShell | null>(null);

  const open = useCallback(async (runId: string, runName?: string | null) => {
    try {
      const { session, place } = await openRunShell(runId);
      // The shell opens over the page: it takes the keyboard, however it was asked.
      armTerminalFocus();
      setShell({ runId, session, runName: runLabel(runName, runId), place });
    } catch (error) {
      toastRefusal(error);
    }
  }, []);

  const close = useCallback(() => setShell(null), []);

  return { shell, open, close };
}
