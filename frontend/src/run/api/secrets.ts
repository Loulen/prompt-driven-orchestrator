import { request } from "../../shared/http/client";

/** The refusals the card says itself, at the gesture. */
const SAID_BY_THE_CARD = [400, 403, 404, 409, 502];

/** Give the Run the secret `name`: every node that waits for it resumes. The
 *  value is in the body, and in no label, message or answer. */
export function giveSecret(runId: string, name: string, value: string): Promise<unknown> {
  return request("PUT", `/runs/${encodeURIComponent(runId)}/secrets/${encodeURIComponent(name)}`, {
    body: { value },
    label: "Giving the secret",
    quietOn: SAID_BY_THE_CARD,
  });
}

/** Refuse the secret `name` the node waits for: its agent goes on without it. */
export function refuseSecret(runId: string, nodeId: string, name: string): Promise<unknown> {
  const node = `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}`;
  return request("POST", `${node}/secret-requests/${encodeURIComponent(name)}/refuse`, {
    label: "Refusing the secret",
    quietOn: SAID_BY_THE_CARD,
  });
}
