import { createContext, useContext } from "react";

/**
 * What an injected component may ask of the conversation around it. Only
 * Mode Chat provides it, and only while its Réponse box is on screen: without
 * a provider a component hides the gestures that need one. A gesture never
 * sends anything itself (ADR draft « Les composants injectés… »).
 */
export interface InjectedActions {
  /** Put `text` in the Réponse box, unsent, and focus it. */
  prefillReply: (text: string) => void;
}

export const InjectedActionsContext = createContext<InjectedActions | null>(null);

export function useInjectedActions(): InjectedActions | null {
  return useContext(InjectedActionsContext);
}
