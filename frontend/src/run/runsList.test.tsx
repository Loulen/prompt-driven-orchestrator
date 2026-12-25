import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../session/model/terminalFocusIntent";
import type { DecorationProps } from "../shared/extensions/contract";
import type { RunPeopleContext } from "../shared/extensions/runPeople";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { later, settle, Status } from "../test/daemon";
import { API, run } from "../test/runEntry";
import { aroundEachList, at, header, hint, inRow, key, list, menu, names, on, open, part, press, row, rows, said, serve, settled } from "../test/runsList";

/** What the rows of the Runs list say. */
aroundEachList();

const failure = { runner: "k1", runner_name: "Rack 2", phase: "cloning", cause: "no token for git.example.com" } as const;
const aside = { since: at("09:52"), runner: "k1", runner_name: "Rack 2" };

it("says of each Run its name, what it is at and, when it stopped or waits, why", async () => {
  await open({
    runs: [
      run("r1", { name: "Add a cart", last_activity_at: at("09:58") }),
      run("r2", { name: "Ask me", status: "awaiting_user", awaiting_reason: "Which currency?" }),
      run("r3", { name: "Pause", status: "paused" }),
      run("r4", { name: "Queue", status: "waiting_for_runner", queue_rank: 2 }),
      run("r5", { name: "Queue, no rank", status: "waiting_for_runner" }),
      run("r6", { name: "Clone", status: "preparing", preparation: { runner: "k1", runner_name: "Rack 2", phase: "cloning" } }),
      run("r7", { name: "Prepare", status: "preparing" }),
      run("r8", { name: "Over", status: "completed" }),
      run("r9", { name: "Broken", status: "failed", failure_reason: "merge conflict on ship", awaiting_reason: "an older question" }),
      run("r10", { name: "Never cloned", status: "failed", preparation_failure: failure }),
      run("r11", { name: "Halted", status: "halted" }),
      run("r12", { name: "Skipped", status: "skipped" }),
      run("r13", { name: "Silent", stalled: true }),
      run("r14", { name: "At the end", waiting_for_started_nodes: 2 }),
      run("r15", { name: "Aside", status: "awaiting_user", set_aside: { ...aside, phase: "set_aside" } }),
      run("r16", { name: "Aside, asked back", status: "awaiting_user", set_aside: { ...aside, phase: "waiting", queue_rank: 3 } }),
      run("r17", { name: "Aside, back", status: "awaiting_user", set_aside: { ...aside, phase: "resuming", resuming_on: "Rack 3" } }),
      run("r18", { name: "From tomorrow's daemon", status: "dreaming" as RunListEntry["status"] }),
      run("20261201-095000-abc1234", { name: undefined, started_at: null }),
    ],
  });
  expect(rows()).toEqual([
    "<loader-circle: Running> Add a cart | ship 2m",
    "<circle-question-mark: Which currency?> Ask me | ship 10m",
    "<circle-pause: Paused> Pause | ship 10m",
    "<hourglass: Waiting for a Runner> Queue | waiting for a Runner · 2nd 10m",
    "<hourglass: Waiting for a Runner> Queue, no rank | waiting for a Runner 10m",
    "<loader-circle: Preparing> Clone | Preparing on Rack 2 · cloning… 10m",
    "<loader-circle: Preparing> Prepare | Preparing 10m",
    "<circle-check: Completed> Over | ship 5m",
    "<circle-x: merge conflict on ship> Broken | ship 5m",
    "<circle-x: Failed> Never cloned | failed · clone failed: no token for git.example.com 5m",
    "<circle-stop: Halted> Halted | ship 5m",
    "<circle-arrow-right: Skipped> Skipped | ship 5m",
    "<hourglass: Stalled> Silent | ship 10m",
    "<loader-circle: Reached End, waiting for 2 started nodes> At the end | ship 10m",
    "<circle-question-mark: Awaiting you> Aside | set aside · awaits you · no place taken <moon> 10m",
    "<circle-question-mark: Awaiting you> Aside, asked back | waiting for a Runner to resume · 3rd <moon> 10m",
    "<circle-question-mark: Awaiting you> Aside, back | resuming on Rack 3… 10m",
    "<loader-circle: Running> From tomorrow's daemon | ship 10m",
    "<loader-circle: Running> 20261201-095000-abc1 | ship",
  ]);
  // What a screen reader says of the row, and the hover on its status.
  expect(list.state.runs.map(({ run_id }) => { const mark = row(run_id).querySelector<HTMLElement>("[role=checkbox]")!; return [row(run_id).getAttribute("aria-label"), mark.title.replace("\nClick to select, Shift+click for a range", "."), mark.dataset.tone].join(" / "); })).toEqual([
    "Add a cart, Running / Running. / running",
    "Ask me, Awaiting you / Awaiting you: Which currency?. / awaiting",
    "Pause, Paused / Paused. / blocked",
    "Queue, Waiting for a Runner / Waiting for a Runner. / skipped",
    "Queue, no rank, Waiting for a Runner / Waiting for a Runner. / skipped",
    "Clone, Preparing / Preparing. / skipped",
    "Prepare, Preparing / Preparing. / skipped",
    "Over, Completed / Completed. / done",
    "Broken, Failed / Failed: merge conflict on ship. / failed",
    "Never cloned, Failed / Failed. / failed",
    "Halted, Halted / Halted. / blocked",
    "Skipped, Skipped / Skipped. / skipped",
    "Silent, Stalled / Stalled. / skipped",
    "At the end, Running / Running: Reached End, waiting for 2 started nodes. / running",
    "Aside, Awaiting you / Awaiting you. / awaiting",
    "Aside, asked back, Awaiting you / Awaiting you. / awaiting",
    "Aside, back, Awaiting you / Awaiting you. / awaiting",
    "From tomorrow's daemon, Running / Running. / running",
    "20261201-095000-abc1, Running / Running. / running",
  ]);
  expect([...["r1", "r6", "r10"].map((id) => row(id).querySelector(".lp-pipe")!.getAttribute("title")), row("r15").querySelector(".lp-deco")!.innerHTML.includes("Set aside"), row("20261201-095000-abc1234").querySelector(".lp-name")!.getAttribute("title")]).toEqual([
    "ship",
    "Preparing on Rack 2 · cloning…",
    "failed · clone failed: no token for git.example.com",
    true,
    "20261201-095000-abc1234",
  ]);
  // Only what works or waits moves.
  expect([...document.querySelectorAll(".d-spin")].map((el) => el.closest<HTMLElement>("[data-run-row]")!.dataset.runRow)).toEqual([
    "r1",
    "r14",
    "r18",
    "20261201-095000-abc1234",
  ]);
});

it("dates a Run by its last activity, else its end, else its start, and says all three on hover", async () => {
  await open({
    runs: [
      run("heard", { last_activity_at: at("09:58"), started_at: on(1, "08:00") }),
      run("over", { status: "completed", started_at: on(-3), completed_at: on(-2) }),
      run("begun", { started_at: at("09:00") }),
      run("queued", { status: "waiting_for_runner", started_at: at("09:30") }),
      run("left the queue", { status: "completed", started_at: at("09:00"), left_queue_at: at("09:20") }),
      run("never had one", { status: "halted", never_had_a_runner: true, started_at: at("09:00") }),
      run("nothing known", { started_at: null }),
      run("old", { status: "archived", archived_at: on(-1), started_at: on(-3), completed_at: on(-2) }),
    ],
    elements: { pipeline: false },
  });
  await press("Expand Archived");
  expect(rows()).toEqual([
    "<loader-circle: Running> heard | 2m",
    "<circle-check: Completed> over | Sat",
    "<loader-circle: Running> begun | 1h",
    "<hourglass: Waiting for a Runner> queued | 30m",
    "<circle-check: Completed> left the queue | 5m",
    "<circle-stop: Halted> never had one | 5m",
    "<loader-circle: Running> nothing known |",
    "<chevron-down> Archived 1",
    "<circle-check: Completed> old | Sun",
  ]);
  const dates: Record<string, unknown> = {};
  for (const el of document.querySelectorAll<HTMLElement>("[data-run-row]")) {
    const date = el.querySelector("time");
    dates[el.dataset.runRow!] = date && (await hint(date));
  }
  expect(dates).toEqual({
    "heard": ["Last activityTue 1 Dec 2026, 09:58:00StartedTue 1 Dec 2026, 08:00:00Ended—"],
    "over": ["Last activitySat 28 Nov 2026, 10:00:00StartedFri 27 Nov 2026, 10:00:00EndedSat 28 Nov 2026, 10:00:00"],
    "begun": ["Last activityTue 1 Dec 2026, 09:00:00StartedTue 1 Dec 2026, 09:00:00Ended—"],
    "queued": ["Last activityTue 1 Dec 2026, 09:30:00CreatedTue 1 Dec 2026, 09:30:00Ended—"],
    "left the queue": ["Last activityTue 1 Dec 2026, 09:55:00StartedTue 1 Dec 2026, 09:20:00EndedTue 1 Dec 2026, 09:55:00"],
    "never had one": ["Last activityTue 1 Dec 2026, 09:55:00CreatedTue 1 Dec 2026, 09:00:00EndedTue 1 Dec 2026, 09:55:00"],
    "nothing known": null,
    "old": ["ArchivedSun 29 Nov 2026, 10:00:00Last activitySat 28 Nov 2026, 10:00:00StartedFri 27 Nov 2026, 10:00:00EndedSat 28 Nov 2026, 10:00:00"],
  });
});

it("shows what this person chose to see, on one line when nothing of the second is left, as another device changes it", async () => {
  const nodes = ["completed", "skipped", "running", "failed", "awaiting_user", "pending", "stopped", "stale", "waiting", "interrupted"].map((status, i) => ({ id: `n${i}`, status })) as RunListEntry["nodes"];
  await open({
    runs: [
      run("r1", { name: "Add a cart", triggered_by: "t1", nodes, provenance: { label: "SHOP-12", link: "/tickets/12", extension: "tickets" } }),
      run("child", { status: "completed", parent_run_id: "r1", nodes: nodes!.slice(0, 2) }),
      run("old", { status: "archived", parent_run_id: "r1", nodes }),
      run("bare", { triggered_by: "gone", started_at: null }),
    ],
    triggers: [{ id: "t1", name: "Nightly" }],
    costs: { r1: 12.345, child: 0, old: 1 },
    projects: [],
  });
  await press("Expand Archived");
  expect(rows()).toEqual([
    "[<chevron-down> Collapse child runs] <loader-circle: Running> Add a cart [SHOP-12] [<zap> Trigger: Nightly] | ship 10m",
    "· <circle-check: Completed> child | ship 5m",
    "<loader-circle: Running> bare [<zap> Trigger: gone] | ship",
    "<chevron-down> Archived 1",
    "<circle-check: Completed> old | ship 2m",
  ]);
  const see = async (elements: Record<string, boolean>) => {
    list.state.elements = elements;
    await list.emit({ type: "resync" });
    await settle(400);
    await settled();
    return rows();
  };
  expect(await see({ "child-pills": true, "node-pips": true, parent: true, cost: true })).toEqual([
    "[<chevron-down> Collapse child runs] <loader-circle: Running> Add a cart [SHOP-12] [<zap> Trigger: Nightly] <circle-check: 1 finished child run>1 completed skipped running failed awaiting_user pending stopped stale +2 | ship 10m $12.35",
    "· <circle-check: Completed> child completed skipped | ship 5m $0.00",
    "<loader-circle: Running> bare [<zap> Trigger: gone] | ship",
    "<chevron-down> Archived 1",
    "<circle-check: Completed> old completed skipped stopped failed stopped pending stopped stale +2 | ship <corner-left-up> Add a cart 2m $1.00",
  ]);
  expect([row("r1").querySelector(".lp-pips")!.getAttribute("aria-label"), row("r1").querySelector(".lp-pills")!.getAttribute("aria-label"), row("r1").querySelector("[data-testid=run-cost]")!.getAttribute("title")]).toEqual([
    "2 of 10 nodes done",
    "1 finished, 0 failed, 0 stale, 0 running child runs",
    "Cost (estimate)",
  ]);
  expect(await see({ trigger: false, "external-source": false })).toEqual([
    "[<chevron-down> Collapse child runs] <loader-circle: Running> Add a cart | ship 10m",
    "· <circle-check: Completed> child | ship 5m",
    "<loader-circle: Running> bare | ship",
    "<chevron-down> Archived 1",
    "<circle-check: Completed> old | ship 2m",
  ]);
  // The first line alone, on every row alike, whatever a Run has to say.
  expect(await see({ pipeline: false, duration: false })).toEqual([
    "[<chevron-down> Collapse child runs] <loader-circle: Running> Add a cart [SHOP-12] [<zap> Trigger: Nightly]",
    "· <circle-check: Completed> child",
    "<loader-circle: Running> bare [<zap> Trigger: gone]",
    "<chevron-down> Archived 1",
    "<circle-check: Completed> old",
  ]);
  const lines = () => ["r1", "bare", "old"].map((id) => row(id).dataset.lines);
  const alone = lines();
  expect(await see({ pipeline: false, duration: false, parent: true })).toEqual([
    "[<chevron-down> Collapse child runs] <loader-circle: Running> Add a cart [SHOP-12] [<zap> Trigger: Nightly] |",
    "· <circle-check: Completed> child |",
    "<loader-circle: Running> bare [<zap> Trigger: gone] |",
    "<chevron-down> Archived 1",
    "<circle-check: Completed> old | <corner-left-up> Add a cart",
  ]);
  // The height of a row goes with it.
  expect([alone, lines()]).toEqual([["1", "1", "1"], ["2", "2", "2"]]);
});

it("reads the costs of the rows in one question, those of the live Runs again while they last, and shows none it cannot tell", async () => {
  const mixed = { usd: 3, partial: true, unpriced_models: ["x"], uncosted_harnesses: [], by_harness: [] };
  await open({
    runs: [run("live"), run("over", { status: "completed" }), run("partial", { status: "failed" }), run("unsaid", { status: "completed" }), run("uncosted", { status: "completed" })],
    costs: { live: 1, over: 2, partial: mixed, uncosted: { ...mixed, uncosted_harnesses: ["pi"] } },
    elements: { cost: true, pipeline: false, duration: false },
  });
  const asked = () => list.asked(/costs/);
  expect([rows(), asked()]).toEqual([
    [
      "<loader-circle: Running> live | $1.00",
      "<circle-check: Completed> over | $2.00",
      "<circle-x: Failed> partial | $3.00",
      "<circle-check: Completed> unsaid |",
      "<circle-check: Completed> uncosted |",
    ],
    ["GET /runs/costs?ids=live,over,partial,unsaid,uncosted"],
  ]);
  list.state.costs = { live: 1.5, over: 9 };
  await settle(59_000);
  expect([rows()[0], asked().length]).toEqual(["<loader-circle: Running> live | $1.00", 1]);
  await settle(62_000);
  expect([rows(), asked().slice(1)]).toEqual([
    [
      "<loader-circle: Running> live | $1.50",
      "<circle-check: Completed> over | $2.00",
      "<circle-x: Failed> partial | $3.00",
      "<circle-check: Completed> unsaid |",
      "<circle-check: Completed> uncosted |",
    ],
    ["GET /runs/costs?ids=live"],
  ]);
  // Over, it is read a last time.
  list.state.costs = { live: 1.75 };
  list.change("live", { status: "completed" }, "run_completed");
  await settle(400);
  await settled();
  expect([rows()[0], asked().slice(1)]).toEqual([
    "<circle-check: Completed> live | $1.75",
    ["GET /runs/costs?ids=live", "GET /runs/costs?ids=live"],
  ]);
  await settle(300_000);
  expect(asked().length).toEqual(3);
});

it("asks for a hundred costs at a time, and again for those the daemon did not answer", async () => {
  await open({ runs: Array.from({ length: 101 }, (_, i) => run(`r${i}`)), refuses: { costs: new Status(500) }, costs: { r0: 1, r100: 2 }, elements: { cost: true, pipeline: false, duration: false } });
  const asked = () => list.asked(/costs/).map((line) => line.split("=")[1].split(","));
  expect([asked().map((ids) => ids.length), rows()[0]]).toEqual([[100, 1], "<loader-circle: Running> r0 |"]);
  list.state.refuses = {};
  await settle(121_000);
  expect([new Set(asked().slice(2).flat()).size, rows()[0], rows()[100]]).toEqual([
    101,
    "<loader-circle: Running> r0 | $1.00",
    "<loader-circle: Running> r100 | $2.00",
  ]);
});

it("opens a Run at a click, Enter or Space, the terminal it shows taking the keys after a mouse alone", async () => {
  await open({ runs: [run("r1", { name: "Add a cart" }), run("r2", { name: "Fix the cart" })] });
  resetTerminalFocusIntent();
  fireEvent.click(row("r1"), { detail: 1 });
  await settled();
  expect([rows(), consumeTerminalFocus(), row("r1").getAttribute("aria-current")]).toEqual([
    ["> <loader-circle: Running> Add a cart | ship 10m", "<loader-circle: Running> Fix the cart | ship 10m"],
    true,
    "true",
  ]);
  act(() => row("r2").focus());
  await key({ key: "Enter" });
  await settled();
  expect([rows(), consumeTerminalFocus()]).toEqual([
    ["<loader-circle: Running> Add a cart | ship 10m", "> <loader-circle: Running> Fix the cart | ship 10m"],
    false,
  ]);
  await key({ key: " " }, row("r1"));
  await key({ key: "x" }, row("r2"));
  await settled();
  expect([said, names()]).toEqual([["open r1", "open r2", "open r1"], ["Add a cart", "Fix the cart"]]);
});

it("leads from a Run to the Trigger that launched it, and to the source an extension gave it", async () => {
  await open({ runs: [run("r1", { triggered_by: "t1", provenance: { label: "SHOP-12", link: "https://pdo.example/#/runs/r2", extension: "tickets" } }), run("r2", { triggered_by: "gone" })], triggers: [{ id: "t1", name: "Nightly" }] });
  expect(["r1", "r2"].map((id) => within(row(id)).getAllByRole("button", { name: /source|Trigger/ }).map((el) => el.getAttribute("aria-label")))).toEqual([
    ["External source: SHOP-12 (tickets) · open", "Trigger: Nightly"],
    ["Trigger: gone"],
  ]);
  await inRow("r1", /^External source/);
  await inRow("r1", /^Trigger/);
  expect([said, location.hash, screen.getByRole("tab", { selected: true }).getAttribute("aria-label")]).toEqual([
    ["trigger t1"],
    "#/runs/r2",
    "Triggers",
  ]);
});

it("shows nobody and nothing of its own beside a Run; the extensions add their marks, the people on it and their gestures", async () => {
  const alice = { kind: "identified", namespace: "test", id: "alice" } as const;
  const bob = { kind: "identified", namespace: "test", id: "bob" } as const;
  const there = (actor: typeof alice | typeof bob) => ({ actor, since: at("09:59") });
  const runs = [run("r1", { name: "Add a cart", created_by: alice, attributes: { "demo/size": "S" } }), run("r2")];
  await open({ runs, presences: { r1: [there(alice)] } });
  expect([rows(), await menu("r1")]).toEqual([
    ["<loader-circle: Running> Add a cart | ship 10m", "<loader-circle: Running> r2 | ship 10m"],
    ["[<pencil> Rename]", "[<pause> Pause]", "[<copy> Copy run id]", "---", "[<trash2> Stop and archive]"],
  ]);

  const called: unknown[] = [];
  const ext = serve(
    [["run/item", "decoration", "size", "Size"], ["run/item/people", "decoration", "people", "People"], ["runs/header", "action", "import", "Import"], ["run/item/menu", "action", "label", "Label"]],
    {
      Size: ({ context }: { context: { entity: { id: string; name?: string; attributes: Record<string, string> } } }) => <i>{`${context.entity.name ?? "nameless"} is ${context.entity.attributes["demo/size"] ?? "unsized"}`}</i>,
      People: ({ context: { entity, presences } }: DecorationProps<RunPeopleContext>) => (
        <b title={`${entity.kind} ${entity.id} ${entity.name}`}>{`by ${(entity.created_by as typeof alice | null)?.id ?? "nobody"}, on it: ${presences.map((p) => (p.actor as typeof alice).id).join(" ") || "nobody"}`}</b>
      ),
      import: (context: object) => void called.push(context),
      label: (context: object) => void called.push(context),
    },
  );
  await open({ runs, presences: { r1: [there(alice)] }, ext });
  expect([rows(), header()]).toEqual([
    [
      "<loader-circle: Running> Add a cart | ship Add a cart is S by alice, on it: alice 10m",
      "<loader-circle: Running> r2 | ship r2 is unsized by nobody, on it: nobody 10m",
    ],
    "[I] [<search> Search runs] [<funnel> Filter] [<plus> New run]",
  ]);
  // People come and go, on the stream; what was said during a read is newer than its answer.
  await list.emit({ type: "presence_arrived", run_id: "r1", presences: [there(alice), there(bob)] });
  expect(rows()[0]).toEqual("<loader-circle: Running> Add a cart | ship Add a cart is S by alice, on it: alice bob 10m");
  await list.emit({ type: "presence_left", run_id: "r1", presences: [] });
  await list.emit({ type: "presence_arrived", run_id: "r2", presences: [there(bob)] });
  expect(rows()).toEqual([
    "<loader-circle: Running> Add a cart | ship Add a cart is S by alice, on it: nobody 10m",
    "<loader-circle: Running> r2 | ship r2 is unsized by nobody, on it: bob 10m",
  ]);
  const read = later({ runs: [{ run_id: "r1", presences: [there(alice)] }, { run_id: "r2", presences: [there(alice)] }] });
  list.on("GET /runs/presences", read.answer);
  await list.emit({ type: "resync" });
  await list.emit({ type: "presence_arrived", run_id: "r1", presences: [there(alice), there(bob)] });
  read.release();
  await settled();
  expect(rows()).toEqual([
    "<loader-circle: Running> Add a cart | ship Add a cart is S by alice, on it: alice bob 10m",
    "<loader-circle: Running> r2 | ship r2 is unsized by nobody, on it: alice 10m",
  ]);
  list.on("GET /runs/presences", () => ({ runs: [{ run_id: "r1", presences: [there(alice)] }] }));
  await list.emit({ type: "resync" });
  expect([rows().map((line) => line.split("on it: ")[1]), ["r1", "r2"].map((id) => row(id).querySelector("b")!.title)]).toEqual([
    ["alice 10m", "nobody 10m"],
    ["run r1 Add a cart", "run r2 r2"],
  ]);
  await press("Import");
  expect(await menu("r1")).toEqual(["[<pencil> Rename]", "[<pause> Pause]", "[<copy> Copy run id]", "---", "Demo", "[LLabel]", "---", "[<trash2> Stop and archive]"]);
  fireEvent.click(screen.getByRole("menuitem", { name: /Label/ }));
  await settled();
  expect(called).toEqual([
    { run: null, project: null, location: "runs/header", extension: { id: "demo", name: "Demo" }, contribution: "import" },
    {
      "run": null,
      "project": null,
      "location": "run/item/menu",
      "entity": { kind: "run", id: "r1", name: "Add a cart", pipeline: "ship", status: "running", attributes: { "demo/size": "S" } },
      "extension": { id: "demo", name: "Demo" },
      "contribution": "label",
    },
  ]);
  // Each is hidden on its own.
  list.state.elements = { "ext.demo:size": false, pipeline: false, duration: false };
  await list.emit({ type: "resync" });
  await settle(400);
  expect(rows()).toEqual(["<loader-circle: Running> Add a cart | by alice, on it: alice", "<loader-circle: Running> r2 | by nobody, on it: nobody"]);
});

it("empty, offers to launch a first Run, with what an extension says of it, until one is there", async () => {
  await open();
  expect([rows(), header(), part("run-archived-section")]).toEqual([
    ["<play> No runs [<plus>New run]"],
    "[<search> Search runs] [<plus> New run]",
    ["(no run-archived-section)"],
  ]);
  fireEvent.click(screen.getByText("New run"));
  fireEvent.click(screen.getByTestId("new-run-button"));
  expect(said).toEqual(["new run", "new run"]);
  // As long as the archived ones are not counted, none is announced.
  await open({ refuses: { archived: new Status(500) } });
  expect([rows(), part("run-archived-section")]).toEqual([["<play> No runs [<plus>New run]"], ["(no run-archived-section)"]]);
  await open({ ext: serve([["runs/empty", "decoration", "why", "Why"]], { Why: () => <p>No Project yet</p> }) });
  expect(rows()).toEqual(["<play> No runs [<plus>New run]", "No Project yet"]);
  list.state.runs = [run("r1")];
  await list.emit({ type: "event", event: { run_id: "r1", kind: "run_created", payload: {} } });
  await settle(400);
  expect([rows(), header()]).toEqual([["<loader-circle: Running> r1 | ship 10m"], "[<search> Search runs] [<funnel> Filter] [<plus> New run]"]);
});

it("greys New run with why where nobody may launch one, and asks again until it may", async () => {
  const projects = [{ id: "P1", name: "Shop", members: [API] }];
  const button = () => screen.getByTestId("new-run-button");
  // One Projet is enough; so is no answer.
  await open({ runs: [run("r1")], projects, denied: { create: "You can't launch Runs." } });
  expect(header()).toEqual("[<search> Search runs] [<funnel> Filter] [<plus> New run]");
  await open({ runs: [run("r1")], projects, refuses: { authorize: new Status(500) } });
  expect(header()).toEqual("[<search> Search runs] [<funnel> Filter] [<plus> New run]");

  await open({ runs: [run("r1")], projects, denied: { "create P1": "You can't launch Runs in Shop.", create: "You can't launch Runs." } });
  expect([header(), await hint(button())]).toEqual([
    "[<search> Search runs] [<funnel> Filter] [off <plus> New run]",
    ["New runYou can't launch Runs."],
  ]);
  fireEvent.click(button());
  expect(said).toEqual([]);
  const asked = () => list.asked(/authorize.*"verb":"create"/).length;
  const before = asked();
  await settle(15_000);
  expect(asked() - before).toEqual(1);
  list.state.refuses = { authorize: new Status(500) };
  await settle(15_000);
  expect([asked() - before, header()]).toEqual([2, "[<search> Search runs] [<funnel> Filter] [off <plus> New run]"]);
  list.state.refuses = {};
  // The page left for another one, then shown again: it asks at once, without the fifteen seconds.
  const visible = vi.spyOn(document, "visibilityState", "get");
  for (const [state, then] of [["hidden", 2], ["visible", 3]] as const) {
    visible.mockReturnValue(state);
    document.dispatchEvent(new Event("visibilitychange"));
    await settled();
    expect(asked() - before).toEqual(then);
  }
  visible.mockRestore();
  list.state.denied = {};
  window.dispatchEvent(new Event("focus"));
  await settled();
  expect([asked() - before, header()]).toEqual([4, "[<search> Search runs] [<funnel> Filter] [<plus> New run]"]);
  // Once it may, it asks no more by itself.
  await settle(60_000);
  const granted = asked();
  await settle(60_000);
  window.dispatchEvent(new Event("focus"));
  await settled();
  expect([asked() - granted, said]).toEqual([0, []]);
});

it("keeps the gestures of a row on its first line, so that the date's hover stays in reach", () => {
  const css = readFileSync(join(import.meta.dirname, "..", "app", "leftList.css"), "utf8");
  expect(css.match(/\.lp-row\[data-run-row\]\[data-lines="2"\] > \.lp-hover \{([^}]*)\}/)![1].match(/(top|transform): [^;]*/g)).toEqual([
    "top: 1px",
    "transform: none",
  ]);
});
