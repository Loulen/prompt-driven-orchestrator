// The routes of the caller's Agent de support: one per Actor, executed by a Run
// de session of its own.

import type { AgentChoice } from "../../shared/generated/AgentChoice";
import type { CheckSupportRequest } from "../../shared/generated/CheckSupportRequest";
import type { CheckSupportResponse } from "../../shared/generated/CheckSupportResponse";
import type { OpenSupportRequest } from "../../shared/generated/OpenSupportRequest";
import type { SupportStatusResponse } from "../../shared/generated/SupportStatusResponse";
import { request } from "../../shared/http/client";
import { saidByTheWindow } from "../model/supportAgent";

/** The caller's support agent: whether it lives, its agent, the last choice. */
export function fetchSupportAgent(): Promise<SupportStatusResponse> {
  return request<SupportStatusResponse>("GET", "/sessions/support", { label: "support agent" });
}

/** Open it on `choice`, `question` as its first message; `replace` closes the
 *  one open first. Refused while one lives without `replace`. */
export function openSupportAgent(choice: AgentChoice, question: string, replace: boolean): Promise<SupportStatusResponse> {
  const body: OpenSupportRequest = { choice, replace };
  if (question.trim()) body.question = question.trim();
  return request<SupportStatusResponse>("POST", "/sessions/support", {
    body,
    label: "Open support agent",
    quietIf: saidByTheWindow,
  });
}

/** Whether an agent on `choice` would open now, and on which Runner: nothing is
 *  opened, and a refusal is an answer, not an error. */
export function checkSupportAgent(choice: AgentChoice): Promise<CheckSupportResponse> {
  const body: CheckSupportRequest = { choice };
  return request<CheckSupportResponse>("POST", "/sessions/support/check", { body, label: "support agent" });
}

/** Resume the agent set aside, without a question. */
export function resumeSupportAgent(): Promise<SupportStatusResponse> {
  return request<SupportStatusResponse>("POST", "/sessions/support/resume", { label: "Resume the support agent" });
}

/** Give `question` to the live agent: typed and submitted, or read first as it
 *  resumes when it is set aside. */
export function askSupportAgent(question: string): Promise<SupportStatusResponse> {
  return request<SupportStatusResponse>("POST", "/sessions/support/ask", {
    body: { question },
    label: "Ask the support agent",
    // The agent's window says it, whole.
    quietIf: () => true,
  });
}

/** End the agent. */
export function closeSupportAgent(): Promise<SupportStatusResponse> {
  return request<SupportStatusResponse>("DELETE", "/sessions/support", { label: "End session" });
}

/** « Keep »: the agent stays, its idle clock starts over. */
export function keepSupportAgent(): Promise<SupportStatusResponse> {
  return request<SupportStatusResponse>("POST", "/sessions/support/keep", { label: "Keep" });
}
