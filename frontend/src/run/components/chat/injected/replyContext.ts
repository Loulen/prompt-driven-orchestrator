import { createContext, useContext } from "react";

/** What an injected component may do in the thread: send a Réponse as the person (CORE-468). */
export interface InjectedReply {
  /**
   * Send `text` to the agent as the person's Réponse; resolves to the refusal's
   * words, or `null` once sent. Absent: the agent cannot be answered now.
   */
  send?: (text: string) => Promise<string | null>;
  /** The message's form was already answered (the thread holds the Réponse). */
  answered: boolean;
}

export const InjectedReplyContext = createContext<InjectedReply>({ answered: false });

export function useInjectedReply(): InjectedReply {
  return useContext(InjectedReplyContext);
}
