import { createContext, useContext } from "react";

/** What an injected component may do in the thread: send a Réponse as the person (CORE-468). */
export interface InjectedReply {
  /**
   * Send `text` to the agent as the person's Réponse; resolves to the refusal's
   * words, or `null` once sent. Absent: the agent cannot be answered now.
   */
  send?: (text: string) => Promise<string | null>;
  /**
   * The Réponse the thread holds for the form, or `null`: a form so answered
   * is locked and shows the values it sent (CORE-468, CORE-482).
   */
  answer: string | null;
}

export const InjectedReplyContext = createContext<InjectedReply>({ answer: null });

export function useInjectedReply(): InjectedReply {
  return useContext(InjectedReplyContext);
}
