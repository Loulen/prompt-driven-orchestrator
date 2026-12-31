/**
 * The Pipeline Manager's commands on a Run (`POST /runs/{id}/commands`), as
 * the UI sends them: on a node (kill, restart, recover), on the Run (pause, resume,
 * reopen, rename, archive, retry all), on a loop region (end, give laps, force
 * its exit).
 */

import type { CreateRunResponse } from "./createRun";
import type { RunStatus } from "../../shared/generated/RunStatus";
import { request } from "../../shared/http/client";
import { alreadyRanOf } from "../model/lateRoute";
import { lossesOf, workNotRetainedOf, type RunLoss } from "../model/retainedWork";

export function killNode(
  runId: string,
  nodeId: string,
  iter: number,
): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "kill_node", node_id: nodeId, iter }, responseMode: "void", label: "Killing node" },
  );
}

export function restartNode(
  runId: string,
  nodeId: string,
  iter: number,
): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "restart_node", node_id: nodeId, iter }, responseMode: "void", label: "Restarting node" },
  );
}

/** How a dead node was recovered (`recover_node`, ADR-0049 §3). */
export interface RecoverNodeResult {
  ok: boolean;
  /**
   * Its session resumed; a new agent started on its partial files; or the
   * reason of the refusal of its work told to its agent, still alive.
   */
  mechanism: "reattach" | "restart_with_artifacts" | "live_session";
  /** Why a new agent started, when the daemon can tell. */
  reason?: string | null;
}

/** Recover the interrupted iteration `iter` of a node: its conversation goes on when PDO holds it. */
export function recoverNode(runId: string, nodeId: string, iter: number): Promise<RecoverNodeResult> {
  return request<RecoverNodeResult>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "recover_node", node_id: nodeId, iter }, label: "Reopening node" },
  );
}

export function pauseRun(runId: string): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "pause_run" }, responseMode: "void", label: "Pausing run" },
  );
}

/** Stop a Run: its live nodes stopped, the Run `halted` (« cancelled »); a waiting Run ends without starting anything. */
export function cancelRun(runId: string): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "cancel_run" }, responseMode: "void", label: "Stopping run" },
  );
}

/** Resume a paused Run; on a Run set aside, ask its Reprise (ADR-0133). */
export function resumeRun(runId: string): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "resume_run" }, responseMode: "void", label: "Resuming run" },
  );
}

/** What setting a Run aside answers: the nodes it set aside, the Runner it gave its place back to. */
export interface SetAsideResponse {
  ok: boolean;
  nodes: string[];
  runner_name?: string;
}

/**
 * Set a Run aside (ADR-0133): its sessions stopped while its nodes wait for a
 * person, its place on its Runner given back. `turnDelaySecs`: how long a node
 * still working may take to end its turn first (the daemon caps it at 1800).
 * Refused 409 (a node it cannot set aside) or 404 `run_not_found`.
 */
export function setAsideRun(runId: string, turnDelaySecs?: number): Promise<SetAsideResponse> {
  return request<SetAsideResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/set-aside`,
    {
      body: turnDelaySecs === undefined ? {} : { turn_delay_secs: turnDelaySecs },
      label: "Setting the run aside",
    },
  );
}

/**
 * The global re-open (#598 / ADR-0049): "re-project + drive the new". Surfaced by
 * the Play button in the run-level toolbar. Lifts a terminal (or incident-parked)
 * run back to `running` by a safe re-projection — satisfied `(node, iter)` are
 * frozen (never re-spawned, anti-#221), only the unsatisfied work runs. Distinct
 * from `retryAll` (which archives and forks a NEW run with a different id).
 */
export function reopenRun(runId: string): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "reopen_run" }, responseMode: "void", label: "Reopening run" },
  );
}

/**
 * Route a loop region by id from the Pipeline Manager (ADR-0011 / #152): end it
 * (fire its completion) so a region out of laps leaves the
 * region and the run proceeds. The daemon resumes the run as part of the command.
 */
export function endRegion(runId: string, regionId: string): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "end_region", region_id: regionId }, responseMode: "void", label: "Ending loop" },
  );
}

/** What a command on the routing answers (`ReEvalSummary::into_body`, CORE-752). */
export interface CommandAnswer {
  /** The Run after the command. */
  run_status: RunStatus;
  /** The nodes it started, each at its lap; absent when none did. */
  spawned?: { node_id: string; iter: number }[];
  /** The command changed nothing. */
  noop?: boolean;
  /** Why no node started. */
  reason?: string;
  /** The nodes the forced target waits for (CORE-751). */
  waits_for?: string[];
}

/**
 * Give `laps` more laps to a bounded loop (`bump_region`): a loop out of laps
 * starts the next one at once, the Run reopened.
 */
export function bumpRegion(runId: string, regionId: string, laps: number): Promise<CommandAnswer> {
  return request<CommandAnswer>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "bump_region", region_id: regionId, additional_iter: laps }, label: "Adding laps" },
  );
}

/**
 * Send the Run from `from` (a node or a loop) to `target`, whatever its edges
 * say (`force_route`); `End` ends the Run. The refusal of a route that comes too
 * late (`409 next_node_already_ran`) is the caller's to say, never toasted.
 */
export function forceRoute(runId: string, from: string, target: string): Promise<CommandAnswer> {
  return request<CommandAnswer>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    {
      body: { kind: "force_route", from, target },
      label: "Continuing the run",
      quietIf: (error) => alreadyRanOf(error) !== null,
    },
  );
}

/**
 * Edit a bounded loop region's Plafond de coût in flight
 * (`set_region_max_cost`): an absolute dollar cap, or `null` to remove it. No
 * floor: a cap under the spend stops the loop at its next re-entry. On a Run
 * parked « budget reached » the daemon lifts the park itself and re-checks the
 * re-entry, so a raised cap starts the next lap.
 */
export function setRegionMaxCost(
  runId: string,
  regionId: string,
  maxCostUsd: number | null,
): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    {
      body: { kind: "set_region_max_cost", region_id: regionId, max_cost_usd: maxCostUsd },
      responseMode: "void",
      label: "Setting loop cost cap",
    },
  );
}

export function retryAll(runId: string): Promise<CreateRunResponse> {
  return request<CreateRunResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "retry_all" }, label: "Retrying run", done: "Run retried" },
  );
}

/**
 * Archive a Run and its finished descendants (`cleanup_run`). Unforced, the
 * daemon first checks their work is retained: a refusal (`409
 * work_not_retained`) is the caller's to say (the archive dialog reopens on
 * it), never toasted. `force` archives anyway, losing that work.
 */
export function cleanupRun(runId: string, opts: { force?: boolean } = {}): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    {
      body: opts.force ? { kind: "cleanup_run", force: true } : { kind: "cleanup_run" },
      responseMode: "void",
      label: "Archiving run",
      done: "Run archived",
      quietIf: (error) => workNotRetainedOf(error) !== null,
    },
  );
}

/**
 * Queue again the teardown of an archived Run whose archive is incomplete
 * (`retry_teardown`, the archive's right). The daemon answers at once; the
 * outcome comes as an event (`run_teardown_done`, or `run_archive_incomplete`
 * again).
 */
export function retryTeardown(runId: string): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "retry_teardown" }, responseMode: "void", label: "Retrying archive cleanup" },
  );
}

/** The verdict of a dry-run archive: whether the work of the Run and its cascade is retained. */
export interface ArchiveVerdict {
  retained: boolean;
  losses: RunLoss[];
}

/**
 * Check, without archiving, that archiving `runId` loses nothing (`cleanup_run`
 * with `dry_run`). A read: silent, no Opération en cours.
 */
export async function checkArchive(runId: string): Promise<ArchiveVerdict> {
  const body = await request<unknown>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "cleanup_run", dry_run: true }, silent: true, label: "Checking the run's work" },
  );
  const losses = lossesOf(body);
  const retained = (body as { retained?: unknown } | null)?.retained;
  return { retained: retained === true || (retained === undefined && losses.length === 0), losses };
}

export function renameRun(runId: string, name: string): Promise<void> {
  return request<void>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/commands`,
    { body: { kind: "rename_run", name }, responseMode: "void", label: "Renaming run" },
  );
}
