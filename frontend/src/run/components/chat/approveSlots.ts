import { createContext } from "react";

/**
 * Where the Mode Chat shows Approve (CORE-481, design « Approve aux deux
 * endroits »): a check in the head of the thread, always in sight, and the
 * full button (with its menu) as the foot of the current node's card in the
 * Path. The page owns the two places; the thread, which holds the node's
 * gestures, fills them. A refusal reads under the head, whatever is below it
 * (the thread or the terminal); in the Path's drawer while it covers a phone
 * (CORE-723). A place the page has not drawn yet is `null`.
 */
export interface ApproveSlots {
  head: HTMLElement | null;
  path: HTMLElement | null;
  verdict: HTMLElement | null;
}

export const ApproveSlotsContext = createContext<ApproveSlots | null>(null);
