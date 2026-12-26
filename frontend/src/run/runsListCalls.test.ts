import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { resetToasts, useToasts } from "../shared/ui/toast";
import { fakeDaemon, Status, type FakeDaemon } from "../test/daemon";
import * as commands from "./api/commands";
import * as runs from "./api/runs";

/** What the Runs list, the canvas and the node panel ask of a Run: one line of the wire per gesture. */
let daemon: FakeDaemon;
beforeEach(() => void (daemon = fakeDaemon()));
afterEach(() => {
  resetToasts();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const command = (body: string) => `POST /runs/r%2F1/commands {${body}}`;
/** Each call, the request it sends, and what a toast calls its failure (none: the caller says it). */
const CALLS: [() => Promise<unknown>, string, string | null][] = [
  [() => commands.killNode("r/1", "n", 2), command('"kind":"kill_node","node_id":"n","iter":2'), "Killing node"],
  [() => commands.restartNode("r/1", "n", 2), command('"kind":"restart_node","node_id":"n","iter":2'), "Restarting node"],
  [() => commands.pauseRun("r/1"), command('"kind":"pause_run"'), "Pausing run"],
  [() => commands.cancelRun("r/1"), command('"kind":"cancel_run"'), "Stopping run"],
  [() => commands.resumeRun("r/1"), command('"kind":"resume_run"'), "Resuming run"],
  [() => commands.reopenRun("r/1"), command('"kind":"reopen_run"'), "Reopening run"],
  [() => commands.endRegion("r/1", "loop"), command('"kind":"end_region","region_id":"loop"'), "Ending loop"],
  [() => commands.setRegionMaxCost("r/1", "loop", 2.5), command('"kind":"set_region_max_cost","region_id":"loop","max_cost_usd":2.5'), "Setting loop cost cap"],
  [() => commands.setRegionMaxCost("r/1", "loop", null), command('"kind":"set_region_max_cost","region_id":"loop","max_cost_usd":null'), "Setting loop cost cap"],
  [() => commands.retryAll("r/1"), command('"kind":"retry_all"'), "Retrying run"],
  [() => commands.cleanupRun("r/1"), command('"kind":"cleanup_run"'), "Archiving run"],
  [() => commands.cleanupRun("r/1", { force: true }), command('"kind":"cleanup_run","force":true'), "Archiving run"],
  [() => commands.retryTeardown("r/1"), command('"kind":"retry_teardown"'), "Retrying archive cleanup"],
  [() => commands.checkArchive("r/1"), command('"kind":"cleanup_run","dry_run":true'), null],
  [() => commands.renameRun("r/1", "New"), command('"kind":"rename_run","name":"New"'), "Renaming run"],
  [() => runs.forgetRun("r/1"), "DELETE /runs/r%2F1", "Forgetting run"],
];

it("each gesture on a Run sends one request, and its failure is named", async () => {
  const got: unknown[] = [];
  for (const [call] of CALLS) {
    daemon.down = false;
    await call().catch(() => {});
    const raw = daemon.unknown.pop()!;
    const line = raw + daemon.asked().at(-1)!.slice(decodeURIComponent(raw).length);
    resetToasts();
    daemon.down = true;
    await call().catch(() => {});
    got.push([line, useToasts.getState().toasts.map((toast) => toast.title).join() || null]);
  }
  expect(got).toEqual(CALLS.map(([, request, failure]) => [request, failure && `${failure} failed`]));
});

it("an archive is kept when the daemon says so, or names nothing lost", async () => {
  const said = [];
  for (const body of [{ retained: true }, { retained: false }, {}, null]) {
    daemon.on("POST /runs/*/commands", body);
    said.push(await commands.checkArchive("r1"));
  }
  expect(said.map((verdict) => [verdict.retained, verdict.losses])).toEqual([[true, []], [false, []], [true, []], [true, []]]);
});

it("a page of the archives that does not come says its status", async () => {
  daemon.on("GET /runs", new Status(503, { error: "away" }));
  await expect(runs.fetchArchivedRuns("archived=only")).rejects.toThrow("Loading archived runs: 503");
});
