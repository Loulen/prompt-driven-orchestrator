import { act, cleanup, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step } from "../test/runs";
import { archivedSinceLoad, resetArchivedSinceLoad } from "../run/store/runsList/archivedSinceLoad";
import { settingsDaemon } from "../test/settingsDaemon";
import { closeShell, daemon, follow, openShell, trigger, type World } from "../test/shell";
import { click, look, press, settle } from "../test/steps";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** What the daemon says while the app is open, and what the page reads again. */
afterEach(closeShell);

const ship = flow([node("a"), node("b")], ["a.out>b.in"], { name: "ship" });
const WORLD: World = {
  pipelines: { ship },
  runs: { r1: { run: runOf({ a: step("running") }, { pipeline_name: "ship", pipeline_id: "ship", node_defs: [{ id: "a", name: "A", node_type: "agent" }, { id: "b", name: "B", node_type: "agent" }] as never }), pipeline: ship } },
  triggers: [trigger("nightly", "ship")],
};
/** What the page read since, but for the panel of the node on screen, which follows it by itself: each route once, `×n` when more. */
const read = () => {
  const lines = daemon.sent(/^(GET|POST)/).map((l) => l.replace(/ \{.*/, "").replace(/^GET /, "")).filter((l) => !/^\/actors\/me$|^\/runs\/r1\/./.test(l));
  return [...new Set(lines)].sort().map((l) => (lines.filter((x) => x === l).length > 1 ? `${l} ×${lines.filter((x) => x === l).length}` : l)).join(" ");
};

it("reads again what an event changed, and only that", async () => {
  await openShell("#/runs/r1", WORLD);
  await settle(1000);
  read();
  const seen: Record<string, string> = {};
  // All of it before the first of the reads the page makes at intervals.
  for (const [what, message] of Object.entries({
    "a node ended": { type: "event", event: { kind: "node_completed", run_id: "r1" } },
    "another run began": { type: "event", event: { kind: "run_started", run_id: "r7" } },
    "a run was archived": { type: "event", event: { kind: "run_archived", run_id: "r7" } },
    "extensions changed": { type: "extensions_changed" },
    "a pipeline was written": { type: "pipeline_changed", pipeline_id: "ship" },
    "a pipeline was written, unnamed": { type: "pipeline_changed" },
    "a version was saved": { type: "pipeline_version_changed", pipeline_id: "ship" },
    "a pipeline was offered to others": { type: "pipeline_validation_changed", pipeline_id: "ship" },
    "a trigger was made": { type: "trigger_created", trigger_id: "t2" },
    "a trigger changed": { type: "trigger_updated", trigger_id: "nightly" },
    "triggers changed": { type: "trigger_updated" },
    "a trigger went": { type: "trigger_deleted", trigger_id: "t2" },
    "a trigger fired": { type: "trigger_fired", trigger_id: "nightly" },
    "a project changed": { type: "project_changed" },
    "the settings were written": { type: "instance_settings_changed" },
    "the models of the harnesses changed": { type: "harness_catalogue_changed" },
    "a runner took a run": { type: "runner_capacity_changed" },
    "nothing was said for a while": { type: "resync" },
  })) {
    act(() => daemon.say(message));
    await settle(1200);
    seen[what] = read();
  }
  // A burst reads once.
  for (let i = 0; i < 20; i++) act(() => daemon.say({ type: "event", event: { kind: "node_started", run_id: "r1" } }));
  await settle(1200);
  seen["twenty events at once"] = read();
  expect(seen).toEqual({
    "a node ended": "/runs /runs/r1 /sessions",
    "another run began": "/runs /runs/r1 /sessions",
    "a run was archived": "/runs ×2 /runs/r1 /sessions",
    "extensions changed": "/ext /marketplace",
    "a pipeline was written": "/pipelines",
    "a pipeline was written, unnamed": "/pipelines",
    "a version was saved": "/pipelines",
    "a pipeline was offered to others": "/pipelines",
    "a trigger was made": "/triggers",
    "a trigger changed": "/triggers",
    "triggers changed": "/triggers POST /authorize",
    "a trigger went": "/triggers",
    "a trigger fired": "/runs /triggers",
    "a project changed": "/projects /projects/deleted POST /authorize ×2",
    "the settings were written": "/sessions",
    "the models of the harnesses changed": "",
    "a runner took a run": "/sessions",
    "nothing was said for a while": "/actors/me/appearance /pages /pipelines /projects /projects/deleted /runs ×2 /runs/presences /runs/r1 /sessions /sessions/support /triggers /triggers/health POST /authorize ×2",
    "twenty events at once": "/runs /runs/r1 /sessions",
  });
});

it("reads again what is open when it is written, fired or put away", async () => {
  const seen: Record<string, string> = {};
  const say = async (what: string, message: object) => {
    await settle(1000);
    read();
    act(() => daemon.say(message));
    await settle(1200);
    seen[what] = read();
  };
  await openShell("#/pipelines/instance/ship", WORLD);
  daemon.down(true);
  daemon.down(false);
  await settle(5000);
  await say("the pipeline on screen", { type: "pipeline_changed", pipeline_id: "ship" });
  await say("another", { type: "pipeline_changed", pipeline_id: "other" });
  await click("left-tab-triggers");
  await click(document.querySelector('main [title="nightly"]')!);
  await say("the trigger on screen", { type: "trigger_fired", trigger_id: "nightly" });
  await say("another trigger", { type: "trigger_fired", trigger_id: "t9" });
  for (const kind of ["run_archive_incomplete", "run_teardown_done"]) await say(kind, { type: "event", event: { kind, run_id: "r7" } });
  await follow("#/runs/r1");
  await say("the Run opened since", { type: "event", event: { kind: "node_completed", run_id: "r1" } });
  await click(screen.getByRole("button", { name: "New run" }));
  await say("the form of a Run, after a silence", { type: "resync" });
  expect(seen).toEqual({ "the pipeline on screen": "/pipelines", another: "/pipelines", "the trigger on screen": "/runs /triggers /triggers/nightly/fires", "another trigger": "/runs /triggers", "the Run opened since": "/runs /runs/r1 /sessions", "the form of a Run, after a silence": "/actors/me/appearance /pages /pipelines ×2 /projects ×2 /projects/deleted /runs ×2 /runs/presences /runs/r1 /sessions /sessions/support /triggers /triggers/health POST /authorize ×3", run_archive_incomplete: "/runs ×2 /sessions", run_teardown_done: "/runs ×2 /sessions" });
});

it("notes at once a run put away, and drops what it was about to read once closed", async () => {
  await openShell("#/runs/r1", WORLD);
  await settle(1000);
  resetArchivedSinceLoad();
  for (const [kind, run_id] of [["run_completed", "r1"], ["run_archived", "r7"]]) act(() => daemon.say({ type: "event", event: { kind, run_id } }));
  expect(archivedSinceLoad()).toEqual(["r7"]);
  cleanup();
  read();
  await vi.advanceTimersByTimeAsync(5000);
  expect(read()).toBe("");
});

it("tells the windows that are open", async () => {
  const settings = settingsDaemon().settings();
  await openShell("", { ...WORLD, before: (d) => d.on("GET /settings", settings) });
  const seen: Record<string, string> = {};
  const tell = async (window_: string, kinds: object[]) => {
    await settle(500);
    read();
    for (const message of kinds) {
      act(() => daemon.say(message));
      await settle(1200);
      seen[`${window_}: ${(message as { type: string }).type}`] = read();
    }
  };
  await click("topbar-new-run");
  await tell("New run", [{ type: "project_changed" }, { type: "pipeline_validation_changed", pipeline_id: "ship" }, { type: "pipeline_changed", pipeline_id: "ship" }, { type: "harness_catalogue_changed", harness: "claude" }]);
  await press("Escape");
  await click("open-settings");
  await tell("Settings", [{ type: "instance_settings_changed" }, { type: "harness_catalogue_changed", harness: "claude" }, { type: "extensions_changed" }]);
  expect(seen).toEqual({
    "New run: project_changed": "/pipelines /projects ×2 /projects/deleted POST /authorize ×3",
    "New run: pipeline_validation_changed": "/pipelines ×2 /projects POST /authorize",
    "New run: pipeline_changed": "/pipelines ×2 /projects POST /authorize",
    "New run: harness_catalogue_changed": "",
    "Settings: instance_settings_changed": "/sessions /settings",
    "Settings: harness_catalogue_changed": "/settings",
    "Settings: extensions_changed": "/ext /marketplace",
  });
});

it("shows at once what the event itself carries", async () => {
  await openShell("", WORLD);
  await click("left-tab-triggers");
  await settle(200);
  const triggers = () => look(document.querySelector(".lp-pane")!)!.filter((l) => /[Pp]ause|[Rr]esume/.test(l));
  const seen: unknown[] = [triggers()];
  act(() => daemon.say({ type: "triggers_paused", paused: true }));
  await settle();
  seen.push(triggers());
  await click("left-tab-library");
  await settle(200);
  act(() => daemon.say({ type: "pipeline_draft_changed", pipeline_id: "ship", draft: { changes: 3, nodes: 2, participants: [] } }));
  await settle();
  seen.push(useEditStore.getState().pipelines.map((p) => [p.id, p.draft?.changes]), daemon.sent(/PUT|DELETE/));
  expect(seen).toEqual([
    [
      "[<pause> Pause all triggers] [<plus> New trigger] [<panel-left-close> Collapse the Triggers list]",
      "[on Disable trigger]‹Disable trigger› nightly‹nightly› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> —‹Not scheduled: Run now or disable and enable it to resume⏎daily at 03:00 UTC› [<play> Run now] [<pencil> Edit trigger] [<trash2> Delete trigger] [<ellipsis> More actions for nightly]‹More actions›",
    ],
    [
      "[on <play> Resume all triggers] [<plus> New trigger] [<panel-left-close> Collapse the Triggers list]",
      "<circle-question-mark> All triggers paused Scheduled fires are suppressed; Run now still works. [Resume]‹Scheduled fires are suppressed; Run now still works.›",
      "[on Disable trigger]‹Disable trigger› nightly‹nightly› <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› ship‹ship› <calendar-clock> paused‹All triggers paused⏎daily at 03:00 UTC› [<play> Run now] [<pencil> Edit trigger] [<trash2> Delete trigger] [<ellipsis> More actions for nightly]‹More actions›",
    ],
    [["ship", 3]],
    [],
  ]);
});
