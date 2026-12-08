/**
 * Whether the Mode Chat's thread shows the brief PDO gave each node
 * (CORE-489), read from the Actor's Apparence (`useAppearance`, ADR-0096): the
 * thread and the « Chat mode » block of Settings › Appearance read the same
 * value. Hidden by default.
 */
import { chatBriefShown, withChatBrief } from "../lib/appearance";
import { updateAppearance, useAppearance } from "./useAppearance";

export function setChatBrief(shown: boolean): void {
  updateAppearance((appearance) => withChatBrief(appearance, shown));
}

export function useChatBrief(): { shown: boolean; setShown: (shown: boolean) => void } {
  return { shown: chatBriefShown(useAppearance()), setShown: setChatBrief };
}
