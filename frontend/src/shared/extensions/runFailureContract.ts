/**
 * What the banner of a failed Run hands its extensions' actions
 * (`run/failure`, API 0.49), part of the contract of `contract.ts`, which
 * re-exports it.
 */

import type { LocationContext } from "./contract";

/**
 * Why a Run failed (`run/failure`, API 0.49): its `reason`, and for a Run
 * whose preparation on its Runner failed, the phase, the cause and the
 * remedy apart, and the code of a named refusal (`git_credentials_refused`).
 */
export interface RunFailure {
  reason: string;
  phase: "cloning" | "provisioning" | null;
  cause: string | null;
  remedy: string | null;
  code: string | null;
}

/** The banner of a failed Run (`run/failure`): its `run` is the failed Run. */
export interface RunFailureContext extends LocationContext {
  failure: RunFailure;
}
