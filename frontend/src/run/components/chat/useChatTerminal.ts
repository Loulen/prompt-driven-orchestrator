import { useCallback, useEffect, useRef, useState } from "react";
import { takeAgentInput, writeAgentInput } from "../../../session/api/sessions";
import { toast } from "../../../shared/ui/toast";
import { readDraft, writeDraft } from "../../store/draftStore";
import { DRAFT_IN_TERMINAL, draftAfterTerminal, draftKeptMessage, inputKeptMessage } from "../../model/draftTerminal";

/** The node whose terminal the Mode Chat shows in its thread's place. */
export interface ChatTerminalTarget {
  runId: string;
  nodeId: string;
  iter: number;
  /** Its session lives: the Brouillon goes into its input and comes back. */
  live: boolean;
}

/**
 * The Mode Chat's terminal in place (CORE-488): one switch between the thread
 * and the node's terminal, in the same column. Opening it types the Run's
 * Brouillon into the agent's input, unsent, and empties the box; closing it
 * takes what the input holds back into the Brouillon. A refusal (another
 * poste drives the terminal, a harness without a Profil de saisie) leaves the
 * text where it is and says so in a toast. Leaving the terminal any other way
 * (another node, another Run, the Mode Canvas) takes the input back as well.
 */
export function useChatTerminal(target: ChatTerminalTarget | null) {
  const [open, setOpen] = useState(false);
  // The switch belongs to the node shown: another node, another Run, the thread again.
  const shown = target ? `${target.runId}/${target.nodeId}/${target.iter}` : null;
  const [openFor, setOpenFor] = useState(shown);
  if (openFor !== shown) {
    setOpenFor(shown);
    setOpen(false);
  }
  const busy = useRef(false);
  // Whether the terminal of the node shown is open, as its leaving reads it.
  const openRef = useRef(false);

  const openTerminal = useCallback(async () => {
    if (!target || busy.current) return;
    setOpen(true);
    openRef.current = true;
    const draft = readDraft(target.runId);
    if (!target.live || draft.trim() === "") return;
    busy.current = true;
    try {
      await writeAgentInput(target.runId, target.nodeId, target.iter, draft);
      // Only what was typed leaves the box: a text written meanwhile stays.
      if (readDraft(target.runId) === draft) writeDraft(target.runId, "");
      toast(DRAFT_IN_TERMINAL, "success");
    } catch (cause) {
      toast(draftKeptMessage(cause), "warning");
    } finally {
      busy.current = false;
    }
  }, [target]);

  const closeTerminal = useCallback(async () => {
    if (!target || busy.current) return;
    setOpen(false);
    openRef.current = false;
    busy.current = true;
    try {
      await takeBack(target);
    } finally {
      busy.current = false;
    }
  }, [target]);

  // The terminal left another way than its button (another node or Run, the page closed): its
  // input comes back into the Brouillon all the same.
  const targetRef = useRef(target);
  useEffect(() => {
    targetRef.current = target;
  });
  useEffect(() => {
    const left = targetRef.current;
    return () => {
      if (!openRef.current || !left) return;
      openRef.current = false;
      void takeBack(left);
    };
  }, [shown]);

  const toggle = useCallback(() => void (open ? closeTerminal() : openTerminal()), [open, openTerminal, closeTerminal]);

  return { open, openTerminal: () => void openTerminal(), closeTerminal: () => void closeTerminal(), toggle };
}

/** What the agent's input of `target` holds, back into its Run's Brouillon; a refusal, said. */
async function takeBack(target: ChatTerminalTarget): Promise<void> {
  if (!target.live) return;
  try {
    const taken = await takeAgentInput(target.runId, target.nodeId, target.iter);
    writeDraft(target.runId, draftAfterTerminal(readDraft(target.runId), taken.text));
  } catch (cause) {
    toast(inputKeptMessage(cause), "warning");
  }
}
