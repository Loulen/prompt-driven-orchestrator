import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Decision } from "../shared/authorization/api";
import type { NodeState } from "../shared/generated/NodeState";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { RunStatus } from "../shared/generated/RunStatus";
import { ApiError } from "../shared/http/client";
import { on } from "../test/clock";
import { run } from "../test/runEntry";
import { table } from "../test/table";
import * as archive from "./model/archiveIncomplete";
import * as work from "./model/retainedWork";
import * as dates from "./model/runDateFilter";
import { formatDuration, runStart, useRunDuration, type RunStartFields } from "./model/runDuration";
import { EMPTY_RUN_FILTER, knownFilter, runFilterOptions } from "./model/runFilter";
import * as gestures from "./model/runGestures";
import { runLastActivity } from "./model/runLastActivity";
import { preparationFailureLine } from "./model/runPreparation";
import { shownNodes } from "./model/runRowNodes";
import * as status from "./model/runStatus";
import { rowStatus } from "./model/runStatusWord";
import { buildRunTree, cascadeImpact, rootOf, runCountBucket } from "./model/runTree";

/** The rules of the Runs list that a scenario only reaches by their corners, or that other views of a Run read too. */
afterEach(() => vi.useRealTimers());

const STATUSES: Record<RunStatus, true> = { running: true, awaiting_user: true, completed: true, failed: true, skipped: true, halted: true, paused: true, archived: true, waiting_for_runner: true, preparing: true };
const EVERY = Object.keys(STATUSES) as RunStatus[];
const NOON = new Date(on(1, "12:00"));

describe("a status", () => {
  it("is live or over, never both; a node is at work in two of them", () => {
    expect(EVERY.map((s) => [s, status.isLiveRun(s) ? "live" : "", status.isTerminalRun(s) ? "over" : "", status.isNodeActiveRun(s) ? "at work" : "", status.isWaitingForRunner(s) ? "waits" : "", runCountBucket(run("r", { status: s })), runCountBucket(run("r", { status: s, stalled: true }))].filter(Boolean).join(" "))).toEqual([
      "running live at work running stale",
      "awaiting_user live at work running stale",
      "completed over finished finished",
      "failed over failed failed",
      "skipped over finished finished",
      "halted over finished finished",
      "paused live running stale",
      "archived over finished finished",
      "waiting_for_runner live waits running stale",
      "preparing live running stale",
    ]);
  });
  it("says a place in line", () => {
    expect([1, 2, 3, 4, 10, 11, 12, 13, 21, 22, 23, 101, 111, 112, 113].map(status.ordinal).join(" ")).toEqual("1st 2nd 3rd 4th 10th 11th 12th 13th 21st 22nd 23rd 101st 111th 112th 113th");
    expect([status.waitingForRunnerTitle(1), status.waitingForRunnerTitle(null), status.waitingLine(undefined)]).toEqual([
      "Waiting for a Runner · 1st in line",
      "Waiting for a Runner",
      "waiting for a Runner",
    ]);
  });
  it("says at which step a preparation failed", () => {
    const failure = { runner: "8f1c", runner_name: "box-1", cause: "disk full" };
    expect((["cloning", "provisioning"] as const).map((phase) => preparationFailureLine({ ...failure, phase }))).toEqual(["failed · clone failed: disk full", "failed · provisioning failed: disk full"]);
  });
  it("of a row is that of the end once archived, and one this page knows", () => {
    const row = (over: object) => rowStatus(run("r", over as Partial<RunListEntry>));
    expect([row({ status: "archived", archived_from: "failed" }), row({ status: "archived", archived_from: undefined }), row({ status: "archived", archived_from: "dreaming" }), row({ status: "archived", archived_from: "failed", stalled: true })]).toEqual([
      { status: "failed", word: "Failed, archived" },
      { status: "archived", word: "Archived" },
      { status: "archived", word: "Archived" },
      { status: "stalled", word: "Stalled" },
    ]);
  });
  it("of the nodes at work stops with the Run archived", () => {
    const nodes = ["pending", "running", "awaiting_user", "waiting", "interrupted", "completed", "failed", "stopped"].map((s) => ({ id: s, status: s })) as RunListEntry["nodes"];
    expect(shownNodes(run("r", { status: "archived", nodes })).map((n) => `${n.id}: ${n.status}`)).toEqual([
      "pending: pending",
      "running: stopped",
      "awaiting_user: stopped",
      "waiting: stopped",
      "interrupted: stopped",
      "completed: completed",
      "failed: failed",
      "stopped: stopped",
    ]);
    expect(shownNodes(run("r", { status: "completed", nodes }))).toEqual(nodes);
    expect(shownNodes(run("r", { status: "archived" }))).toEqual([]);
  });
});

describe("a family of Runs", () => {
  const RUNS = [
    run("root", { status: "completed" }), run("done", { parent_run_id: "root", status: "completed" }), run("failed", { parent_run_id: "root", status: "failed" }),
    run("gone", { parent_run_id: "root", status: "archived" }), run("below gone", { parent_run_id: "gone", status: "completed" }), run("skipped", { parent_run_id: "done", status: "skipped" }),
    run("asks", { parent_run_id: "failed", status: "awaiting_user" }), run("other", { status: "completed" }), run("other's", { parent_run_id: "other", status: "completed" }),
    run("a", { parent_run_id: "b", status: "completed" }), run("b", { parent_run_id: "a", status: "completed" }),
  ];
  it("goes with the Runs archived, but those already chosen or archived", () => {
    const cascade = (...ids: string[]) => cascadeImpact(RUNS, ids);
    expect([cascade("root"), cascade("root", "done"), cascade("other's"), cascade("root", "other"), cascade("a"), cascade("unknown")]).toEqual([
      { finished: 4, live: 1 },
      { finished: 3, live: 1 },
      { finished: 0, live: 0 },
      { finished: 5, live: 1 },
      { finished: 1, live: 0 },
      { finished: 0, live: 0 },
    ]);
  });
  it("links to its parent when the other section lists it, never to one nobody lists", () => {
    const link = (parent: string | undefined, elsewhere: string[] = []) => buildRunTree([run("r", { parent_run_id: parent })], new Set(elsewhere))[0].sectionParentLink;
    expect([link("p", ["p"]), link("p"), link("r", ["r"]), link(undefined)]).toEqual(["p", null, null, null]);
  });
  it("has one root, on the same side of the archive", () => {
    expect(["skipped", "root", "gone", "below gone", "a", "unknown"].map((id) => `${id}: ${rootOf(RUNS, id)?.run_id}`)).toEqual([
      "skipped: root",
      "root: root",
      "gone: gone",
      "below gone: below gone",
      "a: b",
      "unknown: undefined",
    ]);
  });
});

describe("the filters", () => {
  it("offer each value once, the Projets first, then by name", () => {
    const projects = new Map([["p1", { id: "p1", name: "Checkout" }], ["p2", { id: "p2", name: "Billing" }]]);
    const of = (id: string | null | undefined) => projects.get(id ?? "") ?? null;
    const source = (label: string, extension = "demo") => ({ label, link: "#/ext/x", extension });
    const runs = [
      run("1", { effective_repo: "/code/zebra/", pipeline_name: "deploy", triggered_by: "t1" }), run("2", { project_id: "p1", pipeline_name: "audit", triggered_by: "gone" }), run("3", { project_id: "p2", pipeline_name: "  " }),
      run("4", { project_id: "p1", effective_repo: "/code/alpha", provenance: source("Sync"), triggered_by: "t1" }), run("5", { effective_repo: "", provenance: source("Demo") }), run("6", { effective_repo: "/code/alpha", provenance: source("Demo") }),
      run("7", { effective_repo: "/", provenance: source("Demo", "other") }),
    ];
    expect(runFilterOptions(runs, [{ id: "t1", name: "Nightly" }, { id: "t2", name: "Never fired" }], of)).toEqual({
      "project": [
        { value: "project:p2", label: "Billing" },
        { value: "project:p1", label: "Checkout" },
        { value: "__none__", label: "(no project)" },
        { value: "/", label: "/" },
        { value: "/code/alpha", label: "alpha" },
        { value: "/code/zebra/", label: "zebra" },
      ],
      "pipeline": [
        { value: "__none__", label: "(unnamed)" },
        { value: "audit", label: "audit" },
        { value: "deploy", label: "deploy" },
        { value: "ship", label: "ship" },
      ],
      "trigger": [
        { value: "__manual__", label: "By hand" },
        { value: "__trigger__", label: "A trigger" },
        { value: "gone", label: "gone", group: "Triggers" },
        { value: "t1", label: "Nightly", group: "Triggers" },
        { value: "__source__", label: "An external source" },
        { value: "__source__:demo:Demo", label: "Demo", group: "External sources", hint: "2", title: "Demo (demo)" },
        { value: "__source__:other:Demo", label: "Demo", group: "External sources", hint: "1", title: "Demo (other)" },
        { value: "__source__:demo:Sync", label: "Sync", group: "External sources", hint: "1", title: "Sync (demo)" },
      ],
    });
    expect(runFilterOptions([], [{ id: "t2", name: "Never fired" }], of, { projects: [{ id: "p3", name: "New" }], pipelines: ["ship"], triggers: true })).toEqual({
      "project": [{ value: "project:p3", label: "New" }],
      "pipeline": [{ value: "ship", label: "ship" }],
      "trigger": [
        { value: "__manual__", label: "By hand" },
        { value: "__trigger__", label: "A trigger" },
        { value: "t2", label: "Never fired", group: "Triggers" },
      ],
    });
    expect([run("1"), run("1", { provenance: source("Sync") })].map((r) => runFilterOptions([r], []).trigger.map((o) => o.label))).toEqual([["By hand"], ["An external source", "Sync"]]);
    expect([runFilterOptions([run("1", { triggered_by: "t1" })], []).trigger, runFilterOptions([], []).trigger]).toEqual([
      [{ value: "__trigger__", label: "A trigger" }, { value: "t1", label: "t1", group: "Triggers" }],
      [],
    ]);
  });
  it("forget what is not offered any more, but what only an archived Run may carry", () => {
    const options = runFilterOptions([run("1")], []);
    const kept = { ...EMPTY_RUN_FILTER, projects: ["project:gone", "/code/old"], pipelines: ["ship", "gone"], launchers: ["t9", "__source__", "__source__:demo:Demo"] };
    expect(knownFilter(kept, options)).toEqual({
      "projects": ["/code/old"],
      "pipelines": ["ship"],
      "launchers": ["__source__", "__source__:demo:Demo"],
      "date": { mode: "active", range: null },
    });
    expect(knownFilter(EMPTY_RUN_FILTER, options)).toBe(EMPTY_RUN_FILTER);
    // One of them gone alone is dropped too: the list is never emptied by a choice nobody can undo.
    const gone = { projects: "project:gone", pipelines: "gone", launchers: "gone" };
    expect(Object.entries(gone).map(([axis, value]) => knownFilter({ ...EMPTY_RUN_FILTER, [axis]: [value] }, options))).toEqual([EMPTY_RUN_FILTER, EMPTY_RUN_FILTER, EMPTY_RUN_FILTER]);
  });
  it("read a day as this browser's, over a change of month, of year or of hour", () => {
    const day = (d: Date) => dates.dayString(d);
    expect([new Date(2026, 0, 1, 3), new Date(2026, 2, 1), new Date(2026, 2, 29, 12)].map((now) => (["today", "yesterday", "7d", "30d"] as const).map((preset) => Object.values(dates.rangeDays({ preset }, now)).join(" to ")))).toEqual([
      ["2026-01-01 to 2026-01-01", "2025-12-31 to 2025-12-31", "2025-12-25 to 2026-01-01", "2025-12-02 to 2026-01-01"],
      ["2026-03-01 to 2026-03-01", "2026-02-28 to 2026-02-28", "2026-02-22 to 2026-03-01", "2026-01-30 to 2026-03-01"],
      ["2026-03-29 to 2026-03-29", "2026-03-28 to 2026-03-28", "2026-03-22 to 2026-03-29", "2026-02-27 to 2026-03-29"],
    ]);
    const bounds = (from: string, to: string) => {
      const range = dates.rangeBounds({ from, to }, NOON);
      return range && [new Date(range.start), new Date(range.end)].map((d) => `${day(d)} ${d.getHours()}h`).join(" to ");
    };
    expect([bounds("2026-03-29", "2026-03-29"), bounds("2026-12-31", "2026-12-01"), bounds("", "2026-12-01"), bounds("2026-12-01", "tomorrow")]).toEqual([
      "2026-03-29 0h to 2026-03-30 0h",
      "2026-12-01 0h to 2027-01-01 0h",
      null,
      null,
    ]);
    // Midnight belongs to the day it opens: a Run at work until then was active on both.
    const late = run("r", { activity: [{ from: on(1, "22:00"), to: on(2, "00:00") }] } as never);
    const active = (day: string) => dates.runMatchesDate(late, { mode: "active", range: { from: day, to: day } }, NOON);
    expect(["2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03"].map(active)).toEqual([false, true, true, false]);
    // A day half typed narrows nothing.
    expect(dates.runMatchesDate(run("r"), { mode: "started", range: { from: "2026-1", to: "" } }, NOON)).toBe(true);
  });
});

describe("the time of a Run", () => {
  it("reads as a short length", () => {
    table<number | null, string | null>({ nothing: [null, null], "less than none": [-1, null], "no number": [Infinity, null], "not a number": [NaN, null], none: [0, "0s"], "nearly a second": [999, "1s"], seconds: [30_400, "30s"], "rounded up": [30_673, "31s"], "nearly a minute": [59_600, "1m 0s"], "at a millisecond of it": [59_999, "1m 0s"], minutes: [252_000, "4m 12s"], "minutes, rounded up": [170_599, "2m 51s"], "nearly an hour": [3_599_700, "1h 0m"], "an hour": [3_600_000, "1h 0m"], days: [98_580_000, "27h 23m"] }, formatDuration);
  });
  it("starts as it leaves the queue, and not before anything of it did", () => {
    const [created, left] = [on(1, "09:00"), on(1, "09:20")];
    table<Partial<RunStartFields>, unknown>(
      {
        running: [{ status: "running" }, { label: "Started", at: created, ranFrom: created, waitedMs: null }],
        waiting: [{ status: "waiting_for_runner" }, { label: "Created", at: created, ranFrom: null, waitedMs: null }],
        "being prepared": [{ status: "preparing", left_queue_at: left }, { label: "Created", at: created, ranFrom: null, waitedMs: null }],
        "stopped as it waited": [{ status: "halted", never_had_a_runner: true }, { label: "Created", at: created, ranFrom: null, waitedMs: null }],
        "out of the queue": [{ status: "completed", left_queue_at: left }, { label: "Started", at: left, ranFrom: left, waitedMs: 1_200_000 }],
        "out before it came": [{ status: "completed", left_queue_at: on(0) }, { label: "Started", at: on(0), ranFrom: on(0), waitedMs: null }],
        "with no creation": [{ status: "completed", started_at: null, left_queue_at: left }, { label: "Started", at: left, ranFrom: left, waitedMs: null }],
        "with nothing": [{ status: "running", started_at: null }, { label: "Started", at: null, ranFrom: null, waitedMs: null }],
      },
      (over) => runStart({ status: "running", started_at: created, ...over } as RunStartFields),
    );
  });
  it("runs each second while it is live, and stops at its end", () => {
    vi.useFakeTimers({ now: NOON });
    const start = on(1, "11:00");
    const { result, rerender } = renderHook(([started, completed, s]: [string | null, string | null, RunStatus]) => useRunDuration(started, completed, s), { initialProps: [start, null, "running"] });
    const read = [result.current];
    act(() => void vi.advanceTimersByTime(2000));
    read.push(result.current);
    for (const next of [[start, on(1, "11:30"), "completed"], [start, null, "completed"], [start, null, "preparing"], [start, null, "waiting_for_runner"], [null, null, "running"], ["soon", null, "running"], [start, "later", "running"], [on(2), null, "running"]] as const) {
      rerender([...next]);
      act(() => void vi.advanceTimersByTime(3000));
      read.push(result.current);
    }
    expect(read).toEqual([3600000, 3602000, 1800000, 3602000, null, null, null, null, null, 0]);
  });
  it("was last active at the latest start or end of it, its nodes or their iterations", () => {
    const node = (over: Partial<NodeState>) => ({ started_at: null, completed_at: null, ...over }) as NodeState;
    const [a, b, c, d] = ["09:00", "09:10", "09:20", "09:30"].map((clock) => on(1, clock));
    const last = (started_at: string | null, completed_at: string | null, ...nodes: Partial<NodeState>[]) => runLastActivity({ started_at, completed_at, nodes: Object.fromEntries(nodes.map((n, i) => [i, node(n)])) } as Parameters<typeof runLastActivity>[0]);
    const lap = (started_at: string | null, completed_at: string | null) => ({ iterations: [{ iter: 1, status: "completed", started_at, completed_at }] }) as Partial<NodeState>;
    expect([last(a, null), last(a, d, { completed_at: c }), last(a, null, { started_at: c }, { completed_at: b }), last(a, b, { completed_at: d }), last(a, null, lap(b, c)), last(a, null, lap(d, null)), last(null, null, {}), last("soon", null)].map((at) => at && new Date(at).toLocaleTimeString("en-GB").slice(0, 5))).toEqual([
      "09:00",
      "09:30",
      "09:20",
      "09:30",
      "09:20",
      "09:30",
      null,
      null,
    ]);
    expect(runLastActivity({ started_at: a, completed_at: null } as never)).toBe(a);
  });
});

describe("a work kept nowhere else", () => {
  const repo = (over: object = {}) => ({ repo: "/home/me/shop", reason: "not_integrated", commits: [], files: [], ...over });
  const commit = (sha: string) => ({ sha, subject: "s" });
  it("is read from what the daemon says, without what does not read", () => {
    expect(work.lossesOf({ runs: [{ run_id: "r1", repos: [repo({ commits: [commit("abc"), { sha: "def" }, { subject: "none" }, null], files: ["a", 3], detail: "d", branch: "b", runner: "r" }), repo({ commits: 3, files: "a", detail: 3, branch: 3, runner: 3 }), { repo: "/x" }, { reason: "y" }, null] }, { run_id: 3, repos: [repo()] }, { run_id: "r2", repos: [] }, { run_id: "r3" }, null] })).toEqual([
      {
        "run_id": "r1",
        "repos": [
          {
            "repo": "/home/me/shop",
            "reason": "not_integrated",
            "commits": [{ sha: "abc", subject: "s" }, { sha: "def", subject: "" }],
            "files": ["a"],
            "detail": "d",
            "branch": "b",
            "runner": "r",
          },
          { repo: "/home/me/shop", reason: "not_integrated", commits: [], files: [] },
        ],
      },
    ]);
    expect([work.lossesOf(null), work.lossesOf({}), work.lossesOf({ runs: "none" })]).toEqual([[], [], []]);
  });
  it("is a refusal of its own among the failures", () => {
    const body = { error: "work_not_retained", runs: [{ run_id: "r1", repos: [repo({ files: ["a"] })] }] };
    const error = (at: number, with_: unknown) => new ApiError("x", { status: at, body: with_ });
    expect([error(409, body), error(409, { ...body, error: "busy" }), error(500, body), error(409, { ...body, runs: [] }), error(409, undefined), new Error("x"), null].map((e) => work.workNotRetainedOf(e)?.length ?? null)).toEqual([
      1,
      null,
      null,
      null,
      null,
      null,
      null,
    ]);
  });
  it("is counted once, and named", () => {
    const sum = (...repos: object[]) => work.lossConsequence(repos.map((r, i) => ({ run_id: `r${i}`, repos: [repo(r)] })));
    expect([sum({ commits: [commit("a")] }, { commits: [commit("a"), commit("b")], files: ["x"] }), sum({ commits: [commit("a")], files: ["x", "y"] }), sum({ reason: "runner_unreachable" }), sum({ reason: "runner_unreachable" }, { reason: "runner_unreachable" }), sum({ reason: "unreadable" }), sum({ reason: "unreadable" }, { reason: "unreadable" }), sum({ reason: "runner_clone" })]).toEqual([
      "Loses 2 commits, 1 file",
      "Loses 1 commit, 2 files",
      "Loses an unchecked clone",
      "Loses 2 unchecked clones",
      "Loses an unreadable repository",
      "Loses 2 unreadable repositories",
      "Loses its work",
    ]);
  });
  it("says why, and of whom", () => {
    expect([...["not_integrated", "uncommitted", "unreadable", "runner_clone", "runner_unreachable", "locked_by_git"].map((reason) => work.reasonText(repo({ reason }))), ...["unreadable", "runner_unreachable", "locked_by_git"].map((reason) => work.reasonText(repo({ reason, detail: "the detail" }))), work.reasonText(repo({ reason: "runner_unreachable", detail: "the detail", runner: "builder" }))]).toEqual([
      "not merged, no other branch holds its head",
      "files not committed",
      "git could not tell",
      "its Runner's clone holds work not pushed",
      "Runner shop did not answer: its clone could not be checked.",
      "locked by git",
      "git could not tell: the detail",
      "Runner the detail did not answer: its clone could not be checked.",
      "the detail",
      "Runner builder did not answer: its clone could not be checked.",
    ]);
    expect(["/home/me/shop/", "shop", "C:\\code\\shop\\", "/"].map(work.repoName)).toEqual(["shop", "shop", "shop", "/"]);
    expect([work.branchOf("r1", repo()), work.branchOf("r1", repo({ branch: "b" }))]).toEqual(["pdo/run-r1", "b"]);
  });
});

it("says what an incomplete archive left", () => {
  const left = { cause: "locked", left_on_disk: ["/r/a", "/m/b", "/m/c"], bytes_left: 1.4 * 1024 ** 3, at: on(1, "11:19") };
  const none = { ...left, bytes_left: undefined, left_on_disk: [] };
  expect([left, none].map((l) => [archive.whatIsLeft(l), Object.values(archive.incompleteRowLine(l)).join(""), archive.incompleteDetail(l, NOON), archive.reclaimedToast(l.bytes_left)])).toEqual([
    [
      "1.4 GB left on disk · Run folder /r/a, /m/b, /m/c",
      "Archive incomplete · 1.4 GB left on disk",
      "locked · last attempt 41 min ago",
      "Archive completed · 1.4 GB reclaimed",
    ],
    ["Folders left on disk", "Archive incomplete · folders left on disk", "locked · last attempt 41 min ago", "Archive completed"],
  ]);
  expect(archive.whatIsLeft({ ...left, left_on_disk: ["/r/a"] })).toBe("1.4 GB left on disk · Run folder /r/a");
  expect([archive.incompleteDetail({ ...left, at: "" }, NOON), archive.incompleteCountLabel(2)]).toEqual([
    "locked",
    "2 archive incomplete: disk not reclaimed",
  ]);
});

describe("the gestures asked about", () => {
  const rows = (n: number) => Array.from({ length: n }, (_, i) => ({ runId: `r${i}`, runGestures: gestures.RUN_ROW_GESTURES, nodeIds: [] as string[] }));
  const nodes = (n: number) => Array.from({ length: n }, (_, i) => `n${i}`);
  it("are the Operations the daemon asks itself", () => {
    expect(gestures.gestureQuestions([{ runId: "r1", runGestures: ["pause_run", "delete"], nodeIds: ["a"] }])).toEqual([
      { resource: "run", verb: { action: "pause_run" }, target: "r1" },
      { resource: "run", verb: "delete", target: "r1" },
      { resource: "node", verb: { action: "stop" }, target: "r1/a" },
      { resource: "node", verb: { action: "retry" }, target: "r1/a" },
      { resource: "node", verb: { action: "start" }, target: "r1/a" },
      { resource: "node", verb: { action: "mark_node_done" }, target: "r1/a" },
      { resource: "node", verb: { action: "release_completion" }, target: "r1/a" },
      { resource: "node", verb: { action: "kill_node" }, target: "r1/a" },
      { resource: "node", verb: { action: "restart_node" }, target: "r1/a" },
    ]);
  });
  it("go by five hundred at most, in order, a Run of many nodes in parts", () => {
    const sizes = (questions: gestures.GestureQuestion[], max?: number) => gestures.batches(questions, max).map((part) => gestures.gestureQuestions(part).length);
    const big = { runId: "big", runGestures: ["pause_run"] as const, nodeIds: nodes(150) };
    expect([sizes([]), sizes(rows(83)), sizes(rows(84)), sizes([...rows(80), big, ...rows(2)]), sizes([{ ...big, nodeIds: nodes(3) }], 10)]).toEqual([
      [],
      [498],
      [498, 6],
      [480, 498, 497, 68],
      [8, 7, 7],
    ]);
    const all = [...rows(80), big, ...rows(2)];
    expect(gestures.gestureQuestions(gestures.batches(all).flat())).toEqual(gestures.gestureQuestions(all));
  });
  it("are refused one by one, until they are asked again", () => {
    const [allow, deny]: Decision[] = [{ decision: "allow" }, { decision: "deny", reason: "policy", sentence: "Not yours" }];
    const question = { runId: "r1", runGestures: ["pause_run", "retry_all"] as const, nodeIds: ["a", "b"] };
    const answers = gestures.gestureQuestions([question]).map(({ verb, target }) => (target === "r1/a" || (typeof verb === "object" && verb.action === "retry_all") ? deny : allow));
    const first = gestures.withDecisions(gestures.NOTHING_REFUSED, [question], answers);
    expect([...first.refused]).toEqual([
      ["r1 retry_all", "Not yours"],
      ["r1/a stop", "Not yours"],
      ["r1/a retry", "Not yours"],
      ["r1/a start", "Not yours"],
      ["r1/a mark_node_done", "Not yours"],
      ["r1/a release_completion", "Not yours"],
      ["r1/a kill_node", "Not yours"],
      ["r1/a restart_node", "Not yours"],
    ]);
    // An extension that gives no words leaves them to the page.
    expect([...gestures.withDecisions(first, [{ runId: "r1", runGestures: ["retry_all"], nodeIds: [] }], [{ decision: "deny", reason: "policy" } as Decision]).refused][0]).toEqual([
      "r1 retry_all",
      "You don't have the rights to do this.",
    ]);
    const again = gestures.withDecisions(first, [{ runId: "r1", runGestures: ["retry_all"], nodeIds: [] }], [allow]);
    expect([again.refused.size, gestures.mayOnRun(again, "r1", "retry_all"), gestures.mayOnRun(first, "r1", "retry_all"), gestures.mayOnRun(first, "r2", "retry_all"), gestures.whyNotOnNode(again, "r1", "a", "stop"), gestures.mayOnNode(again, "r1", "a", "stop"), gestures.mayOnNode(again, "r1", "b", "stop")]).toEqual([
      7,
      true,
      false,
      true,
      "Not yours",
      false,
      true,
    ]);
  });
});
