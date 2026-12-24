import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { Actor } from "../shared/generated/Actor";
import { later, Status } from "../test/daemon";
import { serve } from "../test/runsList";
import { aroundEachTrigger, at, choose, detail, fire, hint, look, on, open, part, press, runs, said, sent, settled, tab, trigger, triggers } from "../test/triggersPage";
import type { Project } from "../workspace/model/project";

/** The detail of a Trigger: how it is set, its guard tried without firing, and what each of its fires came to. */
aroundEachTrigger();

/** Each line of the configuration: its name, what it says, and its hover. */
const lines = () => part("trigger-detail-panel", true);
const REFUSED = "the Run is refused: no Runner carries the project shop. Start one, or change its tags.";

it("says how it is set: its schedule in words, its next fire here and there, its Pipeline, its place, its overlap, its sandbox", async () => {
  const ada = { kind: "identified", namespace: "iam", id: "ada" } as Actor;
  const full = trigger("t1", {
    name: "Nightly sweep", next_fire_at: on(2, "03:00"), cron: "0 3 * * *", last_fired_at: at("03:00"), last_outcome: "fired", last_editor: ada, project_id: "P1", target_repo: "/home/me/code/shop", source_branch: "main",
    overlap_policy: "allow", max_concurrent: 2, sandbox: "full", input_template: "Sweep\n{date}", guard_command: "test -s inbox",
  });
  const bare = trigger("t2", { name: "Bare", cron: "*/5 * * * *", target_repo: "/srv/shop", pipeline_name: "", pipeline_id: "p-9", project_id: "gone", last_outcome: "error" });
  await open({ triggers: [full, bare, trigger("t3", { enabled: false, cron: "0 9 * * 1" }), trigger("t4", { suspension: { reason: "No budget left", extension: "budget" } })], projects: [{ id: "P1", name: "Shop", members: [] }] as unknown as Project[] });
  const shown: Record<string, unknown> = {};
  for (const id of ["t1", "t2", "t3", "t4"]) {
    await choose(id);
    // The next fire is also said in the reader's own time, on hover.
    shown[id] = lines().map((l) => l.replace(/‹Dec \d+, \d\d:\d\d [^›]*›/, "‹here›"));
  }
  expect(shown).toEqual({
    "t1": [
      "<circle-check>‹Last outcome: Fired⏎Last fired Dec 1, 03:00 UTC›",
      "Nightly sweep‹Nightly sweep›",
      "[<play>Run]‹Run now› [<pencil> Edit trigger]",
      "[<chevron-down> Configuration]",
      "Schedule‹Schedule› daily at 03:00 UTC‹daily at 03:00 UTC · 0 3 * * *›",
      "Next‹Next› Dec 2, 03:00 UTC‹here›",
      "Last editor‹Last editor› ada (iam)",
      "Pipeline‹Pipeline› ship‹ship›",
      "Project‹Project› Shop‹Shop›",
      "Repo‹Repo› ~/code /shop‹/home/me/code/shop›‹/home/me/code/shop›",
      "Branch‹Branch› main‹main›",
      "Overlap‹Overlap› allow (max 2 concurrent)‹allow (max 2 concurrent)›",
      "Sandbox‹Sandbox› full‹full›",
      "[<chevron-down> Guard]",
      "$ test -s inbox‹test -s inbox› [<flask-conical>Test]‹Test guard (no side effect)›",
      "[<chevron-down> Input template]",
      "Sweep",
      "{date}",
      "[<chevron-down> Fires 0] [All outcomes <chevron-down>]‹All outcomes›",
      "No fire",
    ],
    "t2": [
      "<circle-x>‹Last outcome: Error⏎Never fired›",
      "Bare‹Bare›",
      "[<play>Run]‹Run now› [<pencil> Edit trigger]",
      "[<chevron-down> Configuration]",
      "Schedule‹Schedule› */5 * * * *‹*/5 * * * *›",
      "Next‹Next› Not scheduled‹Run now or disable and enable it to resume›",
      "Pipeline‹Pipeline› p-9‹p-9›",
      "Project‹Project› gone‹gone›",
      "Repo‹Repo› /srv /shop‹/srv/shop›‹/srv/shop›",
      "Overlap‹Overlap› skip (default)‹skip (default)›",
      "Sandbox‹Sandbox› Instance default‹Instance default›",
      "[<chevron-down> Fires 0] [All outcomes <chevron-down>]‹All outcomes›",
      "No fire",
    ],
    "t3": [
      "<circle>‹Never fired›",
      "t3‹t3›",
      "disabled [off <play>Run] [<pencil> Edit trigger]",
      "[<chevron-down> Configuration]",
      "Schedule‹Schedule› 0 9 * * 1 UTC‹0 9 * * 1 UTC›",
      "Next‹Next› off",
      "Pipeline‹Pipeline› ship‹ship›",
      "Overlap‹Overlap› skip (default)‹skip (default)›",
      "Sandbox‹Sandbox› Instance default‹Instance default›",
      "[<chevron-down> Fires 0] [All outcomes <chevron-down>]‹All outcomes›",
      "No fire",
    ],
    "t4": [
      "<circle>‹Never fired›",
      "t4‹t4›",
      "<pause> suspended [<pencil> Edit trigger]",
      "<pause> Suspended · does not fire‹No budget left⏎Suspended by the extension budget.›",
      "[<chevron-down> Configuration]",
      "Schedule‹Schedule› daily at 09:00 UTC‹daily at 09:00 UTC · 0 9 * * *›",
      "Next‹Next› Not scheduled‹Run now or disable and enable it to resume›",
      "Pipeline‹Pipeline› ship‹ship›",
      "Overlap‹Overlap› skip (default)‹skip (default)›",
      "Sandbox‹Sandbox› Instance default‹Instance default›",
      "[<chevron-down> Fires 0] [All outcomes <chevron-down>]‹All outcomes›",
      "No fire",
    ],
  });
  await choose("t1");
  for (const button of ["run-now", "edit"]) fireEvent.click(screen.getByTestId(`trigger-detail-${button}`));
  await settled();
  expect([said, triggers.asked(/settings|fires/)]).toEqual([
    ["run t1", "edit t1"],
    ["GET /triggers/t1/fires", "GET /settings", "GET /triggers/t2/fires", "GET /settings", "GET /triggers/t3/fires", "GET /settings", "GET /triggers/t4/fires", "GET /settings", "GET /triggers/t1/fires", "GET /settings"],
  ]);
  // No home is known: the place is read whole.
  triggers.on("GET /settings", {});
  await choose("t2");
  await choose("t1");
  expect(lines().find((l) => l.startsWith("Repo"))).toEqual("Repo‹Repo› /home/me/code /shop‹/home/me/code/shop›‹/home/me/code/shop›");
});

it("Run now is busy until the fire answers, and again after one that fails", async () => {
  await open({ triggers: [trigger("t1")] });
  await choose("t1");
  const button = () => screen.getByTestId("trigger-detail-run-now");
  const slow = later(undefined);
  runs.wait = slow.answer();
  fireEvent.click(button());
  await settled();
  const steps = [look(button())];
  fireEvent.click(button());
  slow.release();
  await settled();
  steps.push(look(button()));
  runs.wait = Promise.reject(new Error("refused"));
  fireEvent.click(button());
  await settled();
  steps.push(look(button()));
  expect([steps, said]).toEqual([[["[off <loader-circle>Running…]"], ["[<play>Run]"], ["[<play>Run]"]], ["run t1", "run t1"]]);
});

it("its guard is tried without firing anything: would it fire, on what input, or why not", async () => {
  await open({ promptRequired: true, triggers: [trigger("t1", { guard_command: " gh issue list ", target_repo: "/home/me/shop", project_id: "P1" }), trigger("t2", { guard_command: "true", input_template: "Sweep" }), trigger("t3")] });
  await choose("t1");
  const said_: Record<string, unknown> = {};
  const answer = (over: object) => ({ outcome: "pass", stdout: "", stderr: "", exit_code: 0, detail: null, ...over });
  const cases: Record<string, unknown> = {
    "it would fire": answer({ stdout: "#1\n#2\n" }), "on nothing": answer({ stdout: " \n" }), "it would skip": answer({ outcome: "skip", exit_code: 1, stderr: "no issue" }),
    "it breaks": answer({ outcome: "error", exit_code: null, stdout: "half", stderr: "killed" }), "the daemon refuses": new Status(500, { error: "no shell here" }),
  };
  const guard = () => [part("guard-test-result"), part("guard-test-error"), screen.queryByTestId("guard-test-result")?.dataset.st];
  for (const [name, value] of Object.entries(cases)) {
    triggers.on("POST /triggers/guard/test", value);
    await press("Test");
    said_[name] = guard();
  }
  const slow = later(answer({}));
  triggers.on("POST /triggers/guard/test", slow.answer);
  await press("Test");
  said_["while it runs"] = [look(screen.getByTestId("guard-test-button")), part("guard-test-error")];
  slow.release();
  await settled();
  said_["the fires come meanwhile"] = (await triggers.emit({ type: "trigger_fired", trigger_id: "t1" }), guard()[0]);
  await choose("t2");
  said_["another Trigger"] = guard();
  await press("Test");
  said_["with an input of its own"] = guard()[0];
  await choose("t3");
  said_["without a guard"] = screen.queryByTestId("guard-test-button");
  expect([said_, sent().slice(0, 1), sent().at(-1)]).toEqual([
    {
      "it would fire": [["<circle-check> Would fire exit 0", "stdout #1", "#2"], ["(no guard-test-error)"], "done"],
      "on nothing": [["<circle-check> Would fire exit 0 Empty input: the fire would be rejected"], ["(no guard-test-error)"], "done"],
      "it would skip": [["<circle-arrow-right> Would skip exit 1", "stderr no issue"], ["(no guard-test-error)"], "skipped"],
      "it breaks": [["<circle-x> Guard error", "stdout half", "stderr killed"], ["(no guard-test-error)"], "failed"],
      "the daemon refuses": [["(no guard-test-result)"], ["no shell here"], undefined],
      "while it runs": [["[off <flask-conical>Testing…]"], ["(no guard-test-error)"]],
      "the fires come meanwhile": ["<circle-check> Would fire exit 0 Empty input: the fire would be rejected"],
      "another Trigger": [["(no guard-test-result)"], ["(no guard-test-error)"], undefined],
      "with an input of its own": ["<circle-check> Would fire exit 0"],
      "without a guard": null,
    },
    ["POST /triggers/guard/test {\"guard_command\":\"gh issue list\",\"target_repo\":\"/home/me/shop\",\"project_id\":\"P1\"}"],
    "POST /triggers/guard/test {\"guard_command\":\"true\"}",
  ]);
});

const FIRES = [
  fire(8, { ts: "2026-12-01T09:00:00Z", run_id: "20261201-a1", source: "manual" }),
  fire(7, { ts: "2026-12-01T03:00:00Z", run_id: "20261201-b2", source: "cron" }),
  fire(6, { ts: "2026-11-30T03:00:00Z", outcome: "skipped-overlap", reason: "1 Run still live" }),
  fire(5, { ts: "2026-11-29T03:00:00Z", outcome: "guard-exit-nonzero", guard_exit_code: 1, guard_stdout: "0 issues", guard_stderr: "warning: slow" }),
  fire(4, { ts: "2026-11-28T03:00:00Z", outcome: "guard-exit-nonzero", guard_exit_code: 2, guard_stdout: " ", guard_stderr: "boom" }),
  fire(3, { ts: "2026-11-27T03:00:00Z", outcome: "guard-exit-nonzero", guard_exit_code: 3 }),
  fire(2, { ts: "2026-11-26T03:00:00Z", outcome: "guard-error", reason: "timed out", guard_stderr: "late" }),
  fire(1, { ts: "2026-11-25T03:00:00Z", outcome: "error", reason: "its Pipeline is gone" }),
  fire(0, { ts: "2026-11-24T03:00:00Z", outcome: "skipped-suspended" }),
  fire(-1, { ts: "2026-11-23T03:00:00Z", outcome: "something-new" }),
];
const table = (titles = false) => [...document.querySelectorAll(".tg-fires tr")].map((tr) => [...tr.children].map((cell) => look(cell, titles).join(" ") || cell.getAttribute("aria-label") || "").join(" | "));
it("each fire says when, how, what came of it and which Run it made; a guard that skipped shows what it wrote", async () => {
  await open({ triggers: [trigger("t1")], fires: FIRES });
  await choose("t1");
  expect([table(true), [...document.querySelectorAll(".tg-fire__ic [role=img]")].map((el) => el.getAttribute("aria-label")), part("fire-outcome-filter")]).toEqual([
    [
      "Outcome icon | Time | Source | Outcome | Run | Exit",
      "<circle-check> | Dec 1, 09:00 UTC‹2026-12-01T09:00:00Z› | <hand>‹Run now› | Fired‹Fired (fired)› | [20261201-a1]‹Open 20261201-a1› | ",
      "<circle-check> | Dec 1, 03:00 UTC‹2026-12-01T03:00:00Z› | <clock>‹Schedule› | Fired‹Fired (fired)› | [20261201-b2]‹Open 20261201-b2› | ",
      "<triangle-alert> | Nov 30, 03:00 UTC‹2026-11-30T03:00:00Z› | <clock>‹Schedule› | Skipped, overlap 1 Run still live‹Skipped, overlap · 1 Run still live› | – | ",
      "<triangle-alert> | Nov 29, 03:00 UTC‹2026-11-29T03:00:00Z› | <clock>‹Schedule› | [<chevron-right> Guard output]‹Guard output› Guard skip‹Guard skip (guard-exit-nonzero)› | – | 1",
      "<triangle-alert> | Nov 28, 03:00 UTC‹2026-11-28T03:00:00Z› | <clock>‹Schedule› | [<chevron-right> Guard output]‹Guard output› Guard skip‹Guard skip (guard-exit-nonzero)› | – | 2",
      "<triangle-alert> | Nov 27, 03:00 UTC‹2026-11-27T03:00:00Z› | <clock>‹Schedule› | Guard skip‹Guard skip (guard-exit-nonzero)› | – | 3",
      "<triangle-alert> | Nov 26, 03:00 UTC‹2026-11-26T03:00:00Z› | <clock>‹Schedule› | Guard error timed out‹Guard error · timed out› | – | ",
      "<circle-x> | Nov 25, 03:00 UTC‹2026-11-25T03:00:00Z› | <clock>‹Schedule› | Error its Pipeline is gone‹Error · its Pipeline is gone› | – | ",
      "<triangle-alert> | Nov 24, 03:00 UTC‹2026-11-24T03:00:00Z› | <clock>‹Schedule› | Skipped, suspended‹Skipped, suspended (skipped-suspended)› | – | ",
      "<circle-arrow-right> | Nov 23, 03:00 UTC‹2026-11-23T03:00:00Z› | <clock>‹Schedule› | something-new‹something-new (something-new)› | – | ",
    ],
    ["Run now", "Schedule", "Schedule", "Schedule", "Schedule", "Schedule", "Schedule", "Schedule", "Schedule", "Schedule"],
    ["[All outcomes <chevron-down>]"],
  ]);
  await press("20261201-b2");
  const toggles = screen.getAllByRole("button", { name: "Guard output" });
  const steps: unknown[] = [said, toggles.length];
  for (const el of toggles) {
    fireEvent.click(el);
    await settled();
    steps.push([el.getAttribute("aria-expanded"), look(document.querySelector(".tg-fire__more")!)]);
    fireEvent.click(el);
    await settled();
  }
  steps.push(document.querySelector(".tg-fire__more"));
  expect(steps).toEqual([["open 20261201-b2"], 2, ["true", ["stdout 0 issues", "stderr warning: slow"]], ["true", ["stderr boom"]], null]);
});

it("the fires are kept by outcome, by the daemon: the choice is this browser's, for every Trigger", async () => {
  localStorage.setItem("pdo.ui.triggerFireOutcomes", JSON.stringify(["error", "nonsense", "fired"]));
  await open({ triggers: [trigger("t1"), trigger("t2")], fires: FIRES });
  await choose("t1");
  const state = () => [part("fire-outcome-filter").join(), table().length, document.querySelector("[data-stale]") !== null, localStorage.getItem("pdo.ui.triggerFireOutcomes"), triggers.asked(/fires/).at(-1)];
  const pick = async (name: string) => (fireEvent.click(screen.getByRole("option", { name })), settled());
  const steps: unknown[] = [state()];
  fireEvent.click(within(screen.getByTestId("fire-outcome-filter")).getByRole("button", { name: "Outcome" }));
  await settled();
  steps.push(look(screen.getByRole("listbox")));
  const slow = later(FIRES.slice(0, 1));
  triggers.on("GET /triggers/*/fires", slow.answer);
  await pick("Error");
  steps.push(state());
  slow.release();
  await settled();
  steps.push(state());
  triggers.on("GET /triggers/*/fires", []);
  await pick("Refused");
  steps.push([state(), part("fire-history-filtered-empty")]);
  await press("Clear filter");
  steps.push([state(), part("fire-history-empty")]);
  // Two choices in a row: the answer to the first, late, does not take the place of the second.
  const first = later(FIRES);
  triggers.on("GET /triggers/*/fires", first.answer);
  await pick("Fired");
  triggers.on("GET /triggers/*/fires", FIRES.slice(0, 1));
  await pick("Error");
  const second = table().length;
  first.release();
  await settled();
  steps.push([second, table().length]);
  triggers.on("GET /triggers/*/fires", []);
  for (const name of ["Fired", "Error"]) await pick(name);
  // Chosen in another tab of the browser; then where the browser keeps nothing.
  localStorage.setItem("pdo.ui.triggerFireOutcomes", '["refused"]');
  await act(async () => void window.dispatchEvent(new StorageEvent("storage", { key: "pdo.ui.triggerFireOutcomes" })));
  await settled();
  steps.push(state());
  await choose("t2");
  steps.push(state());
  // A fire that lands is asked for with the filter on.
  const before = triggers.asked(/fires/).length;
  await triggers.emit({ type: "trigger_fired", trigger_id: "t2" });
  await settled();
  steps.push(triggers.asked(/fires/).slice(before));
  const full = vi.spyOn(Storage.prototype, "removeItem").mockImplementation(() => { throw new Error("quota"); });
  await press("Clear filter");
  steps.push(state());
  full.mockRestore();
  localStorage.setItem("pdo.ui.triggerFireOutcomes", "{");
  await choose("t1");
  steps.push(state());
  expect(steps).toEqual([
    ["[2 outcomes <chevron-down>]", 4, false, "[\"error\",\"nonsense\",\"fired\"]", "GET /triggers/t1/fires?outcome=fired,error"],
    [
      "[on {on } <circle-check> Fired [Only]]",
      "[{} <triangle-alert> Skipped, overlap [Only]]",
      "[{} <triangle-alert> Skipped, suspended [Only]]",
      "[{} <triangle-alert> Guard skip [Only]]",
      "[{} <triangle-alert> Guard error [Only]]",
      "[on {on } <circle-x> Error [Only]]",
      "[{} <circle-x> Refused [Only]]",
    ],
    ["[Fired <chevron-down>]", 4, true, "[\"fired\"]", "GET /triggers/t1/fires?outcome=fired"],
    ["[Fired <chevron-down>]", 2, false, "[\"fired\"]", "GET /triggers/t1/fires?outcome=fired"],
    [["[2 outcomes <chevron-down>]", 0, false, "[\"fired\",\"refused\"]", "GET /triggers/t1/fires?outcome=fired,refused"], ["No fire matches the filter [<x>Clear filter]"]],
    [["[All outcomes <chevron-down>]", 0, false, null, "GET /triggers/t1/fires"], ["No fire"]],
    [2, 2],
    ["[Refused <chevron-down>]", 0, false, "[\"refused\"]", "GET /triggers/t1/fires?outcome=refused"],
    ["[Refused <chevron-down>]", 0, false, "[\"refused\"]", "GET /triggers/t2/fires?outcome=refused"],
    ["GET /triggers/t2/fires?outcome=refused"],
    ["[All outcomes <chevron-down>]", 0, false, "[\"refused\"]", "GET /triggers/t2/fires"],
    ["[All outcomes <chevron-down>]", 0, false, "{", "GET /triggers/t1/fires"],
  ]);
});

it("a fire that lands is there at once; the last one refused says so in red, until another does better", async () => {
  await open({ triggers: [trigger("t1", { last_outcome: "refused" })], fires: [fire(2, { outcome: "refused", reason: REFUSED, ts: at("09:59") })] });
  const slow = later([fire(2, { outcome: "refused", reason: REFUSED, ts: at("09:59") })]);
  triggers.on("GET /triggers/*/fires", slow.answer);
  await choose("t1");
  const steps: unknown[] = [part("trigger-detail-panel").slice(-2)];
  slow.release();
  await settled();
  steps.push([part("trigger-last-fire-refused"), table().slice(1)]);
  triggers.on("GET /triggers/*/fires", [fire(3, { outcome: "refused", ts: "" })]);
  await triggers.emit({ type: "trigger_fired", trigger_id: "t1" });
  await settled();
  steps.push(part("trigger-last-fire-refused"));
  triggers.on("GET /triggers/*/fires", [fire(4), fire(3, { outcome: "refused" })]);
  await triggers.emit({ type: "trigger_fired", trigger_id: "t1" });
  await settled();
  steps.push([part("trigger-last-fire-refused"), table().length]);
  // Another Trigger's fire reads nothing again.
  const read = triggers.asked(/fires/).length;
  await triggers.emit({ type: "trigger_fired", trigger_id: "another" });
  await settled();
  steps.push(triggers.asked(/fires/).length - read);
  expect(steps).toEqual([
    ["[<chevron-down> Fires] [All outcomes <chevron-down>]", "Loading…"],
    [
      ["<circle-x> Last fire refused · Dec 1, 09:59 UTC no Runner carries the project shop. Start one, or change its tags."],
      ["<circle-x> | Dec 1, 09:59 UTC | <clock> | Refused the Run is refused: no Runner carries the project shop. Start one, or change its tags. | – | "],
    ],
    ["<circle-x> Last fire refused"],
    [["(no trigger-last-fire-refused)"], 3],
    0,
  ]);
});

it("greys what this person may not do, or what a Trigger switched off cannot, and says why", async () => {
  const denied = { "t1 fire": "Only a Developer runs it.", "t1 update": "Only its editor changes it.", test_guard: "Only an administrator tries a guard." };
  await open({ triggers: [trigger("t1", { guard_command: "true", project_id: "P1" }), trigger("t2", { enabled: false })], denied });
  await choose("t1");
  await settled();
  const greyed = async () => {
    const all = [];
    for (const el of within(screen.getByTestId("trigger-detail-panel")).getAllByRole("button").filter((b) => b.getAttribute("aria-disabled") === "true")) {
      fireEvent.click(el);
      await settled();
      all.push([look(el)[0], await hint(el), el.title]);
    }
    return all;
  };
  const first = [await greyed(), triggers.asked(/authorize/).at(-1)];
  await choose("t2");
  expect([first, await greyed(), detail().slice(0, 1), said, sent()]).toEqual([
    [
      [
        ["[off <play>Run]", ["Only a Developer runs it."], ""],
        ["[off <pencil> Edit trigger]", ["Edit triggerOnly its editor changes it."], ""],
        ["[off <flask-conical>Test]", ["Only an administrator tries a guard."], ""],
      ],
      "POST /authorize {\"operations\":[{\"resource\":\"trigger\",\"verb\":\"update\",\"target\":\"t1\",\"projects\":[\"P1\"]},{\"resource\":\"trigger\",\"verb\":\"delete\",\"target\":\"t1\",\"projects\":[\"P1\"]},{\"resource\":\"trigger\",\"verb\":{\"action\":\"fire\"},\"target\":\"t1\",\"projects\":[\"P1\"]},{\"resource\":\"trigger\",\"verb\":{\"action\":\"test_guard\"},\"projects\":[]}]}",
    ],
    [["[off <play>Run]", ["Disabled: enable it first"], ""]],
    ["<circle>"],
    [],
    [],
  ]);
});

it("the extensions add their tabs after its own", async () => {
  const ext = serve([["trigger/detail", "tab", "notes", "Notes"]], { Notes: ({ context }: { context: object }) => <p>{JSON.stringify(context)}</p> });
  await open({ triggers: [trigger("t1", { attributes: { "demo/by": "ada" } }), trigger("t2")], ext });
  await choose("t1");
  const tabs = () => screen.getAllByRole("tab").map((el) => `${el.textContent} ${el.getAttribute("aria-selected")}`);
  const steps: unknown[] = [[tabs(), detail().length]];
  await tab("Notes");
  steps.push([tabs(), detail().slice(-1)]);
  await tab("Details");
  steps.push(tabs());
  await tab("Notes");
  await choose("t2");
  steps.push(tabs());
  await open({ triggers: [trigger("t1")] });
  await choose("t1");
  steps.push(screen.queryAllByRole("tab").length);
  expect(steps).toEqual([
    [["Details true", "Notes false"], 12],
    [["Details false", "Notes true"], ["{\"run\":null,\"project\":null,\"location\":\"trigger/detail\",\"entity\":{\"kind\":\"trigger\",\"id\":\"t1\",\"name\":\"t1\",\"attributes\":{\"demo/by\":\"ada\"}}}"]],
    ["Details true", "Notes false"],
    ["Details true", "Notes false"],
    0,
  ]);
});

it("a gesture refused to this person is greyed on its own, and says why", async () => {
  const steps: unknown[] = [];
  for (const gesture of ["t1 fire", "t1 update", "t1 delete", "test_guard", "none"]) {
    await open({ triggers: [trigger("t1", { guard_command: "test -f go" } as never)], denied: { [gesture]: `Not ${gesture}.` } });
    await choose("t1");
    const greyed = [...screen.getByTestId("trigger-detail-panel").querySelectorAll<HTMLElement>("[aria-disabled=true]")];
    const why: unknown[] = [];
    for (const el of greyed) why.push([look(el)[0], await hint(el)]);
    steps.push([gesture, why]);
  }
  expect(steps).toEqual([
    ["t1 fire", [["[off <play>Run]", ["Not t1 fire."]]]],
    ["t1 update", [["[off <pencil> Edit trigger]", ["Edit triggerNot t1 update."]]]],
    ["t1 delete", []],
    ["test_guard", [["[off <flask-conical>Test]", ["Not test_guard."]]]],
    ["none", []],
  ]);
});
