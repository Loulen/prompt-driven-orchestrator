import { afterEach, expect, it } from "vitest";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import type { RunState } from "../shared/generated/RunState";
import { ApiError } from "../shared/http/client";
import { Status } from "../test/daemon";
import { aroundEachPart, daemon } from "../test/parts";
import { table } from "../test/table";
import { markNodeDone, releaseNodeCompletion } from "./api/completion";
import { destinationOf } from "./components/capacityText";
import { normalizePrefs, scopeAllows } from "./model/alertScope";
import { chimeVoices } from "./model/chimes";
import { providedRunners } from "./model/diskHealth";
import { pickLatestLiveNode } from "./model/pickLatestLiveNode";
import { rankClaims } from "./model/tabCoordinator";
import { groupHits, moveSelection } from "./model/runSearch";
import { treeAmount } from "./model/treeCost";
import { decideWaitingAlert } from "./model/waitingAlert";
import { chosenNode, useLandedNode } from "./store/landedNode";

/** What the pages read of the state of a Run before they draw it. */
aroundEachPart();
afterEach(() => useLandedNode.getState().forget());

it("reads each answer to Approve as what it did: a refusal is a verdict, a call that broke is an error (#490, ADR-0035)", async () => {
  const refusal = (error: string, over: object = {}) => new Status(409, { error, ...over });
  const answers: Record<string, unknown> = {
    "completed": { ok: true },
    "completed, answered in plain text": () => new Response("ok"),
    "completed already": { ok: true, noop: true, reason: "already completed" },
    "completed already, no reason": { noop: true },
    "a refusal said with a 200 (an old daemon)": { status: "script_validation_failed" },
    "a refusal of an unknown cause said with a 200": { status: "later_cause" },
    "outputs missing": refusal("missing_outputs", { recoverable: true, missing: ["review", 3, "notes"] }),
    "fields wrong": refusal("frontmatter_retry_exhausted", { recoverable: false, violations: [{ port: "review", field: "verdict", reason: "not in enum" }, { port: "review", field: "score" }, { port: "review" }, null] }),
    "a script that failed": refusal("script_validation_failed", { detail: { missing: ["out"], violations: [{ port: "out", field: "f", reason: "r" }] } }),
    "the guard of the Run": refusal("completion_rejected", { recoverable: false, message: "run r1 is Failed: resume the run first" }),
    "a cause not known here (ADR-0001)": refusal("later_cause", { message: "nope" }),
    "a refusal in plain text": () => new Response("no", { status: 409 }),
    "no such node": new Status(404, { error: "not_found", message: "no node impl" }),
    "a Run forgotten": new Status(410, { error: "gone" }),
    "a daemon that breaks": () => new Response("oops", { status: 500 }),
  };
  const said = async (route: string, call: () => Promise<{ kind: string; body?: unknown }>, names = Object.keys(answers)) => {
    const all: Record<string, unknown> = {};
    for (const name of names) {
      daemon.on(route, answers[name]);
      all[name] = await call().then(({ body, ...outcome }) => (void body, outcome), (cause: ApiError) => [cause.name, cause.status, cause.message]);
    }
    return all;
  };
  const approve = await said("POST /runs/*/commands", () => markNodeDone("r 1", "impl", 3));
  expect(approve).toEqual({
    "completed": { kind: "completed" },
    "completed, answered in plain text": { kind: "completed" },
    "completed already": { kind: "noop", reason: "already completed" },
    "completed already, no reason": { kind: "noop", reason: "the node iteration was already terminal" },
    "a refusal said with a 200 (an old daemon)": { kind: "refused", slug: "script_validation_failed", recoverable: null, message: "script_validation_failed", missing: [], violations: [] },
    "a refusal of an unknown cause said with a 200": { kind: "refused", slug: null, recoverable: null, message: "later_cause", missing: [], violations: [] },
    "outputs missing": { kind: "refused", slug: "missing_outputs", recoverable: true, message: "missing_outputs", missing: ["review", "notes"], violations: [] },
    "fields wrong": {
      kind: "refused",
      slug: "frontmatter_retry_exhausted",
      recoverable: false,
      message: "frontmatter_retry_exhausted",
      missing: [],
      violations: [{ port: "review", field: "verdict", reason: "not in enum" }, { port: "review", field: "score", reason: "" }],
    },
    "a script that failed": {
      kind: "refused",
      slug: "script_validation_failed",
      recoverable: null,
      message: "script_validation_failed",
      missing: ["out"],
      violations: [{ port: "out", field: "f", reason: "r" }],
    },
    "the guard of the Run": { kind: "refused", slug: "completion_rejected", recoverable: false, message: "run r1 is Failed: resume the run first", missing: [], violations: [] },
    "a cause not known here (ADR-0001)": { kind: "refused", slug: null, recoverable: null, message: "nope", missing: [], violations: [] },
    "a refusal in plain text": { kind: "refused", slug: null, recoverable: null, message: "mark_node_done refused: 409", missing: [], violations: [] },
    "no such node": ["ApiError", 404, "no node impl"],
    "a Run forgotten": ["ApiError", 410, "gone"],
    "a daemon that breaks": ["ApiError", 500, "mark_node_done failed: 500"],
  });
  const release = await said("POST /runs/*/nodes/*/release", () => releaseNodeCompletion("r 1", "impl", 3), Object.keys(answers).filter((name) => !name.endsWith("(an old daemon)") && !name.endsWith("a 200")));
  expect(release).toEqual({
    "completed": { kind: "released" },
    "completed, answered in plain text": { kind: "released" },
    "completed already": { kind: "released" },
    "completed already, no reason": { kind: "released" },
    "outputs missing": { kind: "refused", slug: "missing_outputs", recoverable: true, message: "missing_outputs" },
    "fields wrong": { kind: "refused", slug: "frontmatter_retry_exhausted", recoverable: false, message: "frontmatter_retry_exhausted" },
    "a script that failed": { kind: "refused", slug: "script_validation_failed", recoverable: null, message: "script_validation_failed" },
    "the guard of the Run": { kind: "refused", slug: "completion_rejected", recoverable: false, message: "run r1 is Failed: resume the run first" },
    "a cause not known here (ADR-0001)": { kind: "refused", slug: "later_cause", recoverable: null, message: "nope" },
    "a refusal in plain text": { kind: "refused", slug: null, recoverable: null, message: "release refused: 409" },
    "no such node": ["ApiError", 404, "no node impl"],
    "a Run forgotten": ["ApiError", 410, "gone"],
    "a daemon that breaks": ["ApiError", 500, "release completion failed: 500"],
  });
  expect([...new Set(daemon.asked(/./))]).toEqual(["POST /runs/r 1/commands {\"kind\":\"mark_node_done\",\"node_id\":\"impl\",\"iter\":3}", "POST /runs/r 1/nodes/impl/release {\"iter\":3}"]);
});

it("follows the node that started last among those at work, else among those that wait", () => {
  const run = (nodes: [string, NodeStatus, string?][]) => ({ nodes: Object.fromEntries(nodes.map(([id, status, at]) => [id, { node_id: id, status, started_at: at ? `2026-12-01T${at}:00Z` : null }])) }) as unknown as RunState;
  table<RunState, string | null>(
    {
      "no node": [run([]), null],
      "none alive": [run([["a", "completed", "09:00"], ["b", "pending"], ["c", "failed", "09:10"]]), null],
      "one at work": [run([["a", "completed", "09:30"], ["b", "running", "09:00"]]), "b"],
      "the last started, whatever the order": [run([["a", "running", "09:00"], ["b", "running", "09:05"], ["c", "running", "08:00"]]), "b"],
      "at work before one that waits": [run([["a", "running", "09:00"], ["b", "awaiting_user", "09:10"]]), "a"],
      "the last that waits": [run([["a", "completed", "09:30"], ["b", "awaiting_user", "09:00"], ["c", "awaiting_user", "09:10"], ["d", "awaiting_user"]]), "c"],
      "not started is the oldest": [run([["a", "running"], ["b", "running", "09:00"]]), "b"],
    },
    pickLatestLiveNode,
  );
});

it("tells the node a person chose from the one the app opened by itself, until the Sélection leaves it (CORE-489)", () => {
  table<[string | null, string | null, Record<string, string>], string | null>(
    {
      "opened by the app": [["r1", "a", { r1: "a" }], null],
      "another node": [["r1", "b", { r1: "a" }], "b"],
      "opened by the app on another Run": [["r1", "a", { r2: "a" }], "a"],
      "nothing opened by the app": [["r1", "a", {}], "a"],
      "no node": [["r1", null, { r1: "a" }], null],
      "no Run": [[null, "a", { r1: "a" }], "a"],
    },
    ([run, node, landed]) => chosenNode(run, node, landed),
  );
  const tab = (runId: string) => ({ id: `__run__${runId}`, scope: "run", runId, pipeline: { nodes: [], edges: [] } }) as unknown as OpenPipeline;
  const pipeline = { id: "p", scope: "library", pipeline: { nodes: [], edges: [] } } as unknown as OpenPipeline;
  const { land, forget } = useLandedNode.getState();
  const landed = () => useLandedNode.getState().landed;
  const show = (run: string, id: string) => useEditStore.setState({ openTabs: [tab("r1"), tab("r2"), pipeline], activeTabId: run === "p" ? "p" : `__run__${run}`, selection: { kind: "node", id } });
  const select = (id: string) => useEditStore.getState().setSelection({ kind: "node", id });
  show("r1", "a");
  land("r1", "a");
  land("r2", "x");
  const seen: Record<string, unknown> = {};
  select("a");
  seen["the same node again"] = landed();
  show("r2", "x");
  show("p", "a");
  select("b");
  show("r1", "a");
  seen["another tab and back"] = landed();
  select("b");
  select("a");
  seen["another node and back"] = landed();
  land("r1", "a");
  useEditStore.getState().setSelection({ kind: "none" } as never);
  seen["nothing selected"] = landed();
  land("r1", "a");
  forget("r1");
  forget("r3");
  seen["forgotten by a gesture"] = landed();
  forget();
  seen["all forgotten"] = landed();
  expect(seen).toEqual({
    "the same node again": { r1: "a", r2: "x" },
    "another tab and back": { r1: "a", r2: "x" },
    "another node and back": { r2: "x" },
    "nothing selected": { r2: "x" },
    "forgotten by a gesture": { r2: "x" },
    "all forgotten": {},
  });
});

it("an alert follows what this browser kept: what does not read is the default, nothing on, the Runs I launched", () => {
  const nothing = { notification: false, sound: false, scope: "launched", projects: [] };
  expect([null, "all", 3, [], { scope: "moon", projects: "p", sound: "yes" }].map(normalizePrefs)).toEqual([nothing, nothing, nothing, nothing, nothing]);
  expect(normalizePrefs({ notification: true, sound: true, scope: "projects", projects: ["p", "", 3, "p", "q"] })).toEqual({ notification: true, sound: true, scope: "projects", projects: ["p", "q"] });

  const [me, bob] = ["me", "bob"].map((id) => ({ type: "user", id, name: id }) as never);
  const allows = (scope: string, root: object | null, who = me) => scopeAllows({ scope, projects: ["p"] } as never, root as never, who);
  expect({
    "every Run, one nobody knows included": [allows("all", null), allows("all", { created_by: bob })],
    "mine, another's, nobody's, one read before I am known": [{ created_by: me }, { created_by: bob }, {}, null].map((root) => allows("launched", root)).concat(allows("launched", { created_by: me }, null as never)),
    "of a Projet chosen, of another, of none": [{ project_id: "p" }, { project_id: "q" }, {}, null].map((root) => allows("projects", root)),
  }).toEqual({
    "every Run, one nobody knows included": [true, true],
    "mine, another's, nobody's, one read before I am known": [true, false, false, false, false],
    "of a Projet chosen, of another, of none": [true, false, false, false],
  });
});

it("a wait is nothing to do with both switches off, in sight of any tab, or refused by the browser", () => {
  const wait = { type: "event", event: { id: 1, run_id: "r1", ts: "2026-12-01T10:00:00Z", kind: "node_awaiting_user", node_id: "ask", iter: 1, payload: { cause: "declared" } } };
  const decide = (prefs: object, over: object = {}) => {
    const decision = decideWaitingAlert({ message: wait, prefs: { notification: false, sound: false, ...prefs }, permission: "granted", anyTabVisible: false, lastSoundAt: null, now: 0, ...over } as never);
    return decision && [decision.notify, decision.sound];
  };
  expect([decide({}), decide({ notification: true }), decide({ sound: true }), decide({ notification: true }, { permission: "denied" }), decide({ sound: true }, { anyTabVisible: true })]).toEqual([null, [true, false], [false, true], null, null]);
});

it("the claims of several tabs are ranked alike in each: the earliest, then the smallest name", () => {
  const rank = (a: [string, number], b: [string, number]) => Math.sign(rankClaims({ tabId: a[0], ts: a[1] }, { tabId: b[0], ts: b[1] }));
  expect([rank(["b", 1], ["a", 2]), rank(["b", 2], ["a", 1]), rank(["a", 1], ["b", 1]), rank(["b", 1], ["a", 1]), rank(["a", 1], ["a", 1])]).toEqual([-1, 1, -1, 1, 0]);
});

it("a chime is one sine per note and partial, which rises, then decays, the partials sharing the gain of the note", () => {
  const recipe = { attack: 0.5, partials: [{ ratio: 1, gain: 3, decay: 1 }, { ratio: 2, gain: 1, decay: 0.5 }], notes: [{ freq: 440, at: 1, dur: 2, gain: 0.8 }] } as never;
  expect(chimeVoices(recipe)).toEqual([
    { freq: 440, start: 1, peak: expect.closeTo(0.6), peakAt: 1.5, end: 3.5 },
    { freq: 880, start: 1, peak: expect.closeTo(0.2), peakAt: 1.5, end: 2.5 },
  ]);
});

it("a link of the gauge is named by the page of the extension it leads to, else by nothing", () => {
  const extension = { entry: { id: "fleet", ui: { contributions: [{ location: "settings/page", label: "Machines" }, { location: "topbar/start", label: "Fleet" }] } } } as never;
  const to = (link: string) => destinationOf(link, [extension]);
  expect([to("https://example.org"), to("#/ext/fleet/settings/page"), to("#/ext/fleet/topbar/start"), to("#/ext/fleet/run/tab"), to("#/ext/gone/topbar/start")]).toEqual([{ kind: "link" }, { kind: "settings", page: "Machines" }, { kind: "page", page: "Fleet" }, { kind: "link" }, { kind: "link" }]);
});

it("the amount of a tree reads like a Run's cost, never $0 for want of a figure", () => {
  const amount = (cost: object | null) => treeAmount(cost as never);
  expect([amount(null), amount({ usd: 0.8, partial: false }), amount({ usd: 0.8, uncosted_harnesses: ["aider"] }), amount({ usd: 0.8, partial: true, unpriced_models: ["m"] })]).toEqual([{ text: "—", dagger: false }, { text: "~$0.8000", dagger: false }, { text: "—", dagger: false }, { text: "~$0.8000", dagger: true }]);
});

it("the hits of a search are grouped as long as they follow one another in a node's iteration, and the arrows stay among them", () => {
  const groups = groupHits([["build", 1], ["build", 1], ["build", 2], ["review", 2], ["build", 2]].map(([node_id, iter]) => ({ node_id, iter }) as never));
  expect(groups.map((g) => `${g.nodeId}/${g.iter} from ${g.first}: ${g.hits.length}`)).toEqual(["build/1 from 0: 2", "build/2 from 2: 1", "review/2 from 3: 1", "build/2 from 4: 1"]);
  expect([moveSelection(0, 1, 0), moveSelection(0, -1, 3), moveSelection(1, 1, 3), moveSelection(2, 1, 3)]).toEqual([0, 0, 2, 2]);
});

it("the Settings list the disks of the provided Runners, not the daemon's own twice", () => {
  const runners = [{ name: "here", embedded: true }, { name: "aws-1", embedded: false }];
  expect([providedRunners({ runners } as never), providedRunners({} as never)]).toEqual([[runners[1]], []]);
});
