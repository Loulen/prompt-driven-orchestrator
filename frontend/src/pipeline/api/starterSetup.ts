/**
 * The setup of the starter pipelines (CORE-521): `POST /starter-pipelines/setup`
 * starts the Run d'initialisation of a Projet and answers its id.
 */

import { i18n } from "../../i18n";
import { request } from "../../shared/http/client";
import type { StarterSetupRequest } from "../../shared/generated/StarterSetupRequest";

/** Starts the Run d'initialisation; a refusal throws an `ApiError` the window says itself. */
export function setUpStarterPipelines(asked: StarterSetupRequest): Promise<{ run_id: string }> {
  return request<{ run_id: string }>("POST", "/starter-pipelines/setup", {
    body: asked,
    label: i18n.t("starterSetup.operation", { ns: "pipeline" }),
    // The window shows a refusal in its Banner; a breakdown (5xx) is toasted as well.
    quietOn: [400, 403, 404, 409, 422],
  });
}
