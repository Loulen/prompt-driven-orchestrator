import { act, fireEvent, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { later, refused, settle, Status } from "../test/daemon";
import { run } from "../test/runEntry";
import { at } from "../test/clock";
import { answer, aroundEachList, check, choice, copied, dialog, hint, hover, inRow, key, list, menu, names, open, part, press, row, rows, said, sent, serve, settled, toasts, type } from "../test/runsList";
import { layTerminalsOut } from "../test/terminals";

/** What a person does to the Runs of the list, one at a time or many at once. */
aroundEachList();

const archived = (id: string, over: object = {}) => run(id, { status: "archived", ...over });
const refreshed = async () => (await settle(320), settled());
/** The archive window's own button, which says « Archive », « Archive anyway » or that it waits. */
const confirm = () => screen.getByTestId("cleanup-confirm-button") as HTMLButtonElement;
const closed = () => screen.queryByRole("dialog") === null;
const commits = (n: number, from = 0) => Array.from({ length: n }, (_, i) => ({ sha: `${from + i}abcdef0123`, subject: `Commit ${from + i}` }));
const lost = (run_id: string, ...repos: object[]) => ({ run_id, repos });
const NOT_MERGED = { repo: "/home/me/shop", reason: "not_integrated", commits: commits(2), files: [] };
/** The daemon refuses to archive a work kept nowhere else. */
const notRetained = (...runs: object[]) => new Status(409, { error: "work_not_retained", runs });

const EACH = [
  run("running"), run("awaiting", { status: "awaiting_user" }), run("paused", { status: "paused" }), run("waiting", { status: "waiting_for_runner" }), run("preparing", { status: "preparing" }),
  run("completed", { status: "completed" }), run("failed", { status: "failed" }), run("halted", { status: "halted" }), run("skipped", { status: "skipped" }), archived("archived"),
];

it("offers on a row the one gesture its status calls for, and in its menu all it can take", async () => {
  await open({ runs: EACH });
  await press("Expand Archived");
  const offered: Record<string, unknown> = {};
  for (const { run_id } of EACH) {
    offered[run_id] = [hover(run_id), (await menu(run_id)).join(" ")];
    await key({ key: "Escape" });
    await settled();
  }
  expect(offered).toEqual({
    "running": [
      "[<pause> Pause] [<ellipsis> More actions for running]",
      "[<pencil> Rename] [<pause> Pause] [<copy> Copy run id] --- [<trash2> Stop and archive]",
    ],
    "awaiting": [
      "[<pause> Pause] [<ellipsis> More actions for awaiting]",
      "[<pencil> Rename] [<pause> Pause] [<copy> Copy run id] --- [<trash2> Stop and archive]",
    ],
    "paused": [
      "[<play> Resume] [<ellipsis> More actions for paused]",
      "[<pencil> Rename] [<play> Resume] [<copy> Copy run id] --- [<trash2> Stop and archive]",
    ],
    "waiting": ["[<ellipsis> More actions for waiting]", "[<pencil> Rename] [<copy> Copy run id] --- [<trash2> Stop and archive]"],
    "preparing": ["[<ellipsis> More actions for preparing]", "[<pencil> Rename] [<copy> Copy run id] --- [<trash2> Stop and archive]"],
    "completed": [
      "[<rotate-ccw> Retry all] [<ellipsis> More actions for completed]",
      "[<pencil> Rename] [<rotate-ccw> Retry all] [<square-terminal> Open shell] [<copy> Copy run id] --- [<trash2> Cleanup]",
    ],
    "failed": [
      "[<rotate-ccw> Retry all] [<ellipsis> More actions for failed]",
      "[<pencil> Rename] [<rotate-ccw> Retry all] [<square-terminal> Open shell] [<copy> Copy run id] --- [<trash2> Cleanup]",
    ],
    "halted": [
      "[<rotate-ccw> Retry all] [<ellipsis> More actions for halted]",
      "[<pencil> Rename] [<rotate-ccw> Retry all] [<square-terminal> Open shell] [<copy> Copy run id] --- [<trash2> Cleanup]",
    ],
    "skipped": [
      "[<rotate-ccw> Retry all] [<ellipsis> More actions for skipped]",
      "[<pencil> Rename] [<rotate-ccw> Retry all] [<square-terminal> Open shell] [<copy> Copy run id] --- [<trash2> Cleanup]",
    ],
    "archived": ["[<trash2> Forget] [<ellipsis> More actions for archived]", "[<pencil> Rename] [<copy> Copy run id] --- [<trash2> Forget]"],
  });
  await inRow("running", "Pause");
  await choice("awaiting", "Pause");
  await inRow("paused", "Resume");
  await refreshed();
  expect([sent(), hover("running"), hover("paused"), said, toasts()]).toEqual([
    ["POST /runs/running {\"kind\":\"pause_run\"}", "POST /runs/awaiting {\"kind\":\"pause_run\"}", "POST /runs/paused {\"kind\":\"resume_run\"}"],
    "[<play> Resume] [<ellipsis> More actions for running]",
    "[<pause> Pause] [<ellipsis> More actions for paused]",
    [],
    [],
  ]);
  // Refused, or lost on the way: said, the row as it was.
  list.state.refuses = { "paused pause_run": refused("Pausing is for the owners"), "running resume_run": new Status(500, { error: "the store is locked" }) };
  await inRow("paused", "Pause");
  await inRow("running", "Resume");
  expect([toasts(), hover("running"), hover("paused")]).toEqual([
    [
      "<circle-alert> Pausing run failed: Pausing is for the owners [<x> Dismiss]",
      "<circle-alert> Resuming run failed: the store is locked [<x> Dismiss]",
    ],
    "[<play> Resume] [<ellipsis> More actions for running]",
    "[<pause> Pause] [<ellipsis> More actions for paused]",
  ]);
});

it("renames a Run in its row, from the menu or with F2, and gives up with Escape", async () => {
  await open({ runs: [run("r1", { name: "Add a cart" }), run("r2", { name: undefined })] });
  const field = () => screen.getByTestId("rename-input") as HTMLInputElement;
  await choice("r1", "Rename");
  await settle(10);
  expect([rows()[0], document.activeElement === field(), part("run-row-actions")]).toEqual([
    "<loader-circle: Running> {Name: Add a cart} | ship 10m",
    true,
    ["[<pause> Pause] [<ellipsis> More actions for r2]"],
  ]);
  await type(field(), "  Add a basket ");
  await key({ key: "Enter" }, field());
  await refreshed();
  expect([sent(), names(), said]).toEqual([["POST /runs/r1 {\"kind\":\"rename_run\",\"name\":\"Add a basket\"}"], ["Add a basket", "r2"], []]);
  act(() => row("r2").focus());
  await key({ key: "F2" }, row("r2"));
  await settled();
  expect(field().value).toEqual("");
  await type(field(), "Half a name");
  fireEvent.click(field());
  await key({ key: "Escape" }, field());
  expect([names(), sent().length, said]).toEqual([["Add a basket", "r2"], 1, []]);
  // Leaving the field keeps what it says; empty, the Run has its id for a name again.
  await key({ key: "F2" }, row("r1"));
  await type(field(), "");
  fireEvent.blur(field());
  await refreshed();
  expect([sent().at(-1), names()]).toEqual(["POST /runs/r1 {\"kind\":\"rename_run\",\"name\":\"\"}", ["r1", "r2"]]);
  list.state.refuses = { "r1 rename_run": refused("Not yours to name") };
  await key({ key: "F2" }, row("r1"));
  await type(field(), "Mine");
  await key({ key: "Enter" }, field());
  await settled();
  expect([names(), toasts()]).toEqual([["r1", "r2"], ["<circle-alert> Renaming run failed: Not yours to name [<x> Dismiss]"]]);
});

it("copies the id of a Run, and opens a shell in one that is over", async () => {
  layTerminalsOut();
  await open({ runs: [run("r1", { status: "completed", name: "Add a cart" }), run("r2", { status: "failed" })], refuses: { "r2 shell": new Status(409, { error: "worktree_gone" }) } });
  await choice("r1", "Copy run id");
  expect([copied, toasts()]).toEqual([["r1"], ["<info> Run id copied [<x> Dismiss]"]]);
  Object.defineProperty(navigator, "clipboard", { value: { writeText: () => Promise.reject(new Error("no")) }, configurable: true });
  await choice("r2", "Copy run id");
  expect(toasts()).toEqual(["<info> Run id copied [<x> Dismiss]", "<circle-alert> The clipboard is not available [<x> Dismiss]"]);
  await choice("r2", "Open shell");
  expect([closed(), sent()]).toEqual([true, ["POST /sessions/r2/shell"]]);
  await choice("r1", "Open shell");
  expect([part("run-shell-modal")[0], sent().at(-1)]).toEqual(["Run shell Add a cart", "POST /sessions/r1/shell"]);
  await press("Close shell");
  expect(part("run-shell-modal")).toEqual(["(no run-shell-modal)"]);
});

it("retries a whole Run after a confirmation, which opens the fresh one and keeps a failure on screen", async () => {
  await open({ runs: [run("r1", { status: "failed", name: "Add a cart" })] });
  await inRow("r1", "Retry all");
  expect([dialog(), sent()]).toEqual([
    ["Retry all nodes?", "[100%] [<maximize2> Expand] [<x> Close]", "Archives this run, starts a fresh one", "[Cancel] [Retry all]"],
    [],
  ]);
  await press("Cancel");
  expect([closed(), sent()]).toEqual([true, []]);
  list.state.refuses = { "r1 retry_all": new Status(409, { error: "a child run is still live" }) };
  await choice("r1", "Retry all");
  await answer("Retry all");
  expect([dialog(), toasts()]).toEqual([
    [
      "Retry all nodes?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "<circle-x> Retry all failed a child run is still live",
      "Archives this run, starts a fresh one",
      "[Cancel] [Retry]",
    ],
    [],
  ]);
  expect(screen.getByRole("alert")).toHaveTextContent("Retry all failed");
  list.state.refuses = {};
  const slow = later(undefined);
  list.state.hold = slow.answer();
  await answer("Retry");
  expect(dialog()).toEqual([
    "Retry all nodes?",
    "[100%] [<maximize2> Expand] [off <x> Close]",
    "Archives this run, starts a fresh one",
    "[off Cancel] [off <loader-circle>Retrying…]",
  ]);
  slow.release();
  await refreshed();
  expect([closed(), said, rows(), toasts()]).toEqual([
    true,
    ["open r1-again"],
    ["> <loader-circle: Running> r1-again | ship 10m", "<chevron-right> Archived 1"],
    [],
  ]);
});

it("forgets an archived Run after a confirmation, for good", async () => {
  await open({ runs: [archived("old", { name: "Old one" }), archived("older")] });
  await press("Expand Archived");
  await inRow("old", "Forget");
  expect([dialog(), sent()]).toEqual([
    ["Forget this run permanently?", "[100%] [<maximize2> Expand] [<x> Close]", "Deletes its event log, for good", "old", "[Cancel] [Forget]"],
    [],
  ]);
  list.state.refuses = { "old delete": refused("Only an owner forgets a run") };
  await answer("Forget");
  expect([dialog(), names()]).toEqual([
    [
      "Forget this run permanently?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "<circle-x> Forgetting failed Only an owner forgets a run",
      "Deletes its event log, for good",
      "old",
      "[Cancel] [Retry]",
    ],
    ["Old one", "older"],
  ]);
  expect(screen.getByRole("alert")).toHaveTextContent("Forgetting failed");
  list.state.refuses = {};
  const slow = later(undefined);
  list.state.hold = slow.answer();
  await answer("Retry");
  expect(dialog()).toEqual([
    "Forget this run permanently?",
    "[100%] [<maximize2> Expand] [off <x> Close]",
    "Deletes its event log, for good",
    "old",
    "[off Cancel] [off <loader-circle>Forgetting…]",
  ]);
  slow.release();
  await refreshed();
  expect([closed(), rows(), sent()]).toEqual([
    true,
    ["<chevron-down> Archived 1", "<circle-check: Completed> older | ship 2m"],
    ["DELETE /runs/old", "DELETE /runs/old"],
  ]);
  await choice("older", "Forget");
  await answer("Forget");
  await refreshed();
  expect(rows()).toEqual(["<play> No runs [<plus>New run]"]);
});

it("archives a Run over once its work is known kept elsewhere, the row waiting for its end", async () => {
  await open({ runs: [run("20261201-095000-abc1234", { name: "Add a cart", status: "completed" }), run("child", { parent_run_id: "20261201-095000-abc1234", status: "failed" }), run("solo", { status: "completed" })] });
  const id = "20261201-095000-abc1234";
  const check = later({ retained: true, runs: [] });
  list.on("POST /runs/*/commands", check.answer);
  await choice(id, "Cleanup");
  expect([dialog(), confirm().disabled, sent()]).toEqual([
    [
      "Archive this run?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Removes its worktrees, keeps its outputs",
      "20261201-095000-abc1234",
      "1 finished child run will be archived with it.",
      "<loader-circle>Checking that its work is kept elsewhere…",
      "[Cancel] [off Archive]",
    ],
    true,
    ["POST /runs/20261201-095000-abc1234 {\"kind\":\"cleanup_run\",\"dry_run\":true}"],
  ]);
  fireEvent.click(confirm());
  await settled();
  expect([closed(), sent().length]).toEqual([false, 1]);
  check.release();
  await settled();
  expect([dialog(), confirm().disabled]).toEqual([
    [
      "Archive this run?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Removes its worktrees, keeps its outputs",
      "20261201-095000-abc1234",
      "1 finished child run will be archived with it.",
      "<circle-check>Its work is kept: no commit nor file only it holds.",
      "[Cancel] [Archive]",
    ],
    false,
  ]);
  await open({ runs: list.state.runs });
  const slow = later(undefined);
  list.state.hold = slow.answer();
  await choice(id, "Cleanup");
  fireEvent.click(confirm());
  await settled();
  expect([closed(), sent(), rows(), { ...row(id).dataset }, row(id).getAttribute("aria-busy")]).toEqual([
    true,
    [
      "POST /runs/20261201-095000-abc1234 {\"kind\":\"cleanup_run\",\"dry_run\":true}",
      "POST /runs/20261201-095000-abc1234 {\"kind\":\"cleanup_run\"}",
    ],
    [
      "[<chevron-down> Collapse child runs] <loader-circle: Archiving> Add a cart | ship archiving",
      "· <circle-x: Failed> child | ship 5m",
      "<circle-check: Completed> solo | ship 5m",
    ],
    { runRow: "20261201-095000-abc1234", lines: "2", depth: "0", archiving: "true" },
    "true",
  ]);
  slow.release();
  await refreshed();
  expect([rows(), toasts()]).toEqual([["<circle-check: Completed> solo | ship 5m", "<chevron-right> Archived 2"], []]);
  await press("Expand Archived");
  expect(rows()).toEqual([
    "<circle-check: Completed> solo | ship 5m",
    "<chevron-down> Archived 2",
    "[<chevron-down> Collapse child runs] <circle-check: Completed> Add a cart | ship now",
    "· <circle-x: Failed> child | ship now",
  ]);
  // Refused, the row is given back and the daemon's words are said.
  list.state.refuses = { "solo cleanup_run": new Status(500, { error: "the disk is read-only" }) };
  await choice("solo", "Cleanup");
  fireEvent.click(confirm());
  await settled();
  expect([closed(), rows()[0], row("solo").getAttribute("aria-busy"), toasts()]).toEqual([
    true,
    "<circle-check: Completed> solo | ship 5m",
    null,
    ["<circle-alert> Archiving run failed: the disk is read-only [<x> Dismiss]"],
  ]);
});

it("asks to type the end of its id before it stops and archives a live Run", async () => {
  const id = "20261201-095000-abc1234";
  await open({ runs: [run(id), run("live", { parent_run_id: id }), run("done", { parent_run_id: id, status: "completed" }), run("done2", { parent_run_id: "live", status: "completed" }), run("live2", { parent_run_id: "live", status: "paused" })] });
  await choice(id, "Stop and archive");
  const field = screen.getByTestId("cleanup-confirm-input");
  expect([dialog(), confirm().disabled, document.activeElement === field]).toEqual([
    [
      "Archive this run before it completes?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Kills its active sessions",
      "20261201-095000-abc1234",
      "2 finished child runs will be archived with it. 2 child runs are still live: the daemon will refuse until they are stopped.",
      "<circle-check>Its work is kept: no commit nor file only it holds.",
      "Type abc1234 to confirm",
      "{abc1234: (abc1234)}",
      "[Cancel] [off Archive]",
    ],
    true,
    true,
  ]);
  await type(field, "abc123");
  await key({ key: "Enter" }, field);
  expect([confirm().disabled, sent().length]).toEqual([true, 1]);
  await type(field, " abc1234 ");
  expect(confirm().disabled).toEqual(false);
  await key({ key: "Enter" }, field);
  fireEvent.submit(field);
  await settled();
  expect([closed(), sent()]).toEqual([
    true,
    [
      "POST /runs/20261201-095000-abc1234 {\"kind\":\"cleanup_run\",\"dry_run\":true}",
      "POST /runs/20261201-095000-abc1234 {\"kind\":\"cleanup_run\"}",
    ],
  ]);
  await open({ runs: [run(id), run("live", { parent_run_id: id })] });
  await choice(id, "Stop and archive");
  expect(part("cleanup-cascade")).toEqual(["1 child run is still live: the daemon will refuse until it is stopped."]);
  await press("Cancel");
  expect([closed(), sent().length, dialogs()]).toEqual([true, 1, 0]);
});
const dialogs = () => screen.queryAllByRole("dialog").length;

it("lists what an archive would lose, by Run and by repository, before it archives anyway", async () => {
  const runs = [run("r1", { name: "Add a cart", status: "completed" }), run("child-7654321", { name: "Child", parent_run_id: "r1", status: "completed" })];
  await open({
    runs,
    checks: {
      r1: { retained: false, runs: [
        lost("r1",
          { ...NOT_MERGED, commits: commits(5), files: ["a.txt", "b.txt"], branch: "feature/cart" },
          { repo: "/home/me/api/", reason: "uncommitted", files: ["src/deep/main.rs"], commits: [] },
          { repo: "/home/me/docs", reason: "unreadable", detail: "bad object HEAD", commits: [], files: [] }),
        lost("child-7654321",
          { repo: "/srv/shop", reason: "runner_clone", commits: commits(1), files: [] },
          { repo: "/srv/api", reason: "runner_unreachable", runner: "builder", commits: [], files: [] }),
      ] },
    },
  });
  await choice("r1", "Cleanup");
  expect([dialog(), confirm().textContent]).toEqual([
    [
      "Archive this run and lose its work?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Loses 5 commits, 3 files, an unchecked clone, an unreadable repository",
      "r1",
      "1 finished child run will be archived with it.",
      "A child run holds work no other branch keeps. Archiving deletes it for the whole family:",
      "[<chevron-down> Add a cart r1]",
      "shop feature/cart",
      "not merged, no other branch holds its head",
      "<git-commit-horizontal> 0abcdef Commit 0",
      "<git-commit-horizontal> 1abcdef Commit 1",
      "<git-commit-horizontal> 2abcdef Commit 2",
      "<git-commit-horizontal> 3abcdef Commit 3",
      "[+ 3 more]",
      "api pdo/run-r1",
      "files not committed",
      "<file-diff> src/deep/main.rs uncommitted",
      "docs pdo/run-r1",
      "git could not tell: bad object HEAD",
      "[<chevron-down> Child 7654321 child run]",
      "shop pdo/run-child-7654321",
      "its Runner's clone holds work not pushed",
      "<git-commit-horizontal> 0abcdef Commit 0",
      "api",
      "Runner builder did not answer: its clone could not be checked.",
      "To keep it, merge or push its branch first, then archive.",
      "[Cancel] [Archive anyway]",
    ],
    "Archive anyway",
  ]);
  await press("+ 3 more");
  expect(part("unretained-work").slice(0, 12)).toEqual([
    "[<chevron-down> Add a cart r1]",
    "shop feature/cart",
    "not merged, no other branch holds its head",
    "<git-commit-horizontal> 0abcdef Commit 0",
    "<git-commit-horizontal> 1abcdef Commit 1",
    "<git-commit-horizontal> 2abcdef Commit 2",
    "<git-commit-horizontal> 3abcdef Commit 3",
    "<git-commit-horizontal> 4abcdef Commit 4",
    "<file-diff> a.txt uncommitted",
    "<file-diff> b.txt uncommitted",
    "api pdo/run-r1",
    "files not committed",
  ]);
  fireEvent.click(screen.getAllByTestId("unretained-toggle")[1]);
  expect(part("unretained-work").slice(-2)).toEqual([
    "git could not tell: bad object HEAD",
    "[<chevron-right> Child 7654321 child run 1 commit, an unchecked clone]",
  ]);
  fireEvent.click(confirm());
  await refreshed();
  expect([closed(), sent().at(-1), rows(), toasts()]).toEqual([
    true,
    "POST /runs/r1 {\"kind\":\"cleanup_run\",\"force\":true}",
    ["<chevron-right> Archived 2"],
    [],
  ]);
});

it("says that a check failed, and leaves it to the archive", async () => {
  await open({ runs: [run("r1", { status: "completed" })] });
  list.on("POST /runs/*/commands", new Status(500, { error: "git is missing" }));
  await choice("r1", "Cleanup");
  expect([dialog(), confirm().disabled, toasts()]).toEqual([
    [
      "Archive this run?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Removes its worktrees, keeps its outputs",
      "r1",
      "Could not check its work (git is missing). The archive checks it again.",
      "[Cancel] [Archive]",
    ],
    false,
    [],
  ]);
  // An older daemon answers what would be lost alone.
  await open({ runs: [run("r1", { status: "completed" })], checks: { r1: { runs: [] } } });
  await choice("r1", "Cleanup");
  expect(part("cleanup-retained")).toEqual(["<circle-check>Its work is kept: no commit nor file only it holds."]);
});

it("opens the archive again on what it would lose, when the work changed since the check", async () => {
  await open({ runs: [run("r1", { status: "completed" })], refuses: { "r1 cleanup_run": notRetained(lost("r1", NOT_MERGED)) } });
  await choice("r1", "Cleanup");
  fireEvent.click(confirm());
  await settled();
  expect([dialog(), sent(), toasts(), row("r1").getAttribute("aria-busy")]).toEqual([
    [
      "Archive this run and lose its work?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Loses 2 commits",
      "r1",
      "No other branch keeps this work. Archiving deletes it:",
      "r1 r1",
      "shop pdo/run-r1",
      "not merged, no other branch holds its head",
      "<git-commit-horizontal> 0abcdef Commit 0",
      "<git-commit-horizontal> 1abcdef Commit 1",
      "To keep it, merge or push its branch first, then archive.",
      "[Cancel] [Archive anyway]",
    ],
    ["POST /runs/r1 {\"kind\":\"cleanup_run\",\"dry_run\":true}", "POST /runs/r1 {\"kind\":\"cleanup_run\"}"],
    [],
    null,
  ]);
  fireEvent.click(confirm());
  await refreshed();
  expect([closed(), sent().at(-1), rows()]).toEqual([
    true,
    "POST /runs/r1 {\"kind\":\"cleanup_run\",\"force\":true}",
    ["<chevron-right> Archived 1"],
  ]);
});

it("asks for the end of the id again when the archive of a live Run comes back refused", async () => {
  const id = "20261201-095000-abc1234";
  await open({ runs: [run(id)], refuses: { [`${id} cleanup_run`]: notRetained(lost(id, NOT_MERGED)) } });
  await choice(id, "Stop and archive");
  await type(screen.getByTestId("cleanup-confirm-input"), "abc1234");
  fireEvent.click(confirm());
  await settled();
  expect([dialog()![0], dialog()!.slice(-3), confirm().disabled]).toEqual([
    "Archive this run and lose its work?",
    ["Type abc1234 to confirm", "{abc1234: (abc1234)}", "[Cancel] [off Archive anyway]"],
    true,
  ]);
});

it("greys the gestures refused to this person, and says why", async () => {
  const denied = Object.fromEntries(["running", "paused", "completed"].flatMap((id) => ["pause_run", "resume_run", "retry_all", "cleanup_run", "rename_run"].map((verb) => [`${id} ${verb}`, verb === "rename_run" ? "Only its author names a run" : "Reserved to the owners"])));
  await open({ runs: EACH, denied: { ...denied, "archived delete": "Nobody forgets here" } });
  await press("Expand Archived");
  const greyed: Record<string, unknown> = {};
  for (const id of ["running", "paused", "completed", "archived", "failed"]) {
    greyed[id] = [hover(id), await hint(row(id).querySelector(".lp-hover button")!), (await menu(id)).join(" ")];
    await key({ key: "Escape" });
    await settled();
  }
  expect(greyed).toEqual({
    "running": [
      "[off <pause> Pause] [<ellipsis> More actions for running]",
      ["PauseReserved to the owners"],
      "[off <pencil> Rename] [off <pause> Pause] [<copy> Copy run id] --- [off <trash2> Stop and archive] <lock> Only its author names a run <lock> Reserved to the owners",
    ],
    "paused": [
      "[off <play> Resume] [<ellipsis> More actions for paused]",
      ["ResumeReserved to the owners"],
      "[off <pencil> Rename] [off <play> Resume] [<copy> Copy run id] --- [off <trash2> Stop and archive] <lock> Only its author names a run <lock> Reserved to the owners",
    ],
    "completed": [
      "[off <rotate-ccw> Retry all] [<ellipsis> More actions for completed]",
      ["Retry allReserved to the owners"],
      "[off <pencil> Rename] [off <rotate-ccw> Retry all] [<square-terminal> Open shell] [<copy> Copy run id] --- [off <trash2> Cleanup] <lock> Only its author names a run <lock> Reserved to the owners",
    ],
    "archived": [
      "[off <trash2> Forget] [<ellipsis> More actions for archived]",
      ["ForgetNobody forgets here"],
      "[<pencil> Rename] [<copy> Copy run id] --- [off <trash2> Forget] <lock> Nobody forgets here",
    ],
    "failed": [
      "[<rotate-ccw> Retry all] [<ellipsis> More actions for failed]",
      ["Retry all"],
      "[<pencil> Rename] [<rotate-ccw> Retry all] [<square-terminal> Open shell] [<copy> Copy run id] --- [<trash2> Cleanup]",
    ],
  });
  await inRow("running", "Pause");
  await choice("paused", "Resume");
  await key({ key: "Escape" });
  await key({ key: "F2" }, row("running"));
  expect([sent(), part("rename-input")]).toEqual([[], ["(no rename-input)"]]);
  // Once per Run, and again when the window comes back.
  const asked = () => list.asked(/authorize/).map((line) => (line.match(/"target"/g) ?? []).length).filter((n) => n > 1);
  expect(asked()).toEqual([54, 54, 6]);
  list.state.denied = {};
  await act(async () => void window.dispatchEvent(new Event("focus")));
  await settled();
  expect([hover("running"), asked()]).toEqual(["[<pause> Pause] [<ellipsis> More actions for running]", [54, 54, 6, 60]]);
});

it("acts on the Runs selected that can take it, and says how far it is", async () => {
  await open({ runs: EACH });
  await check("running");
  expect([part("bulk-action-bar"), await hint(screen.getByTestId("bulk-note"))]).toEqual([
    ["1 selected <loader-circle>1 [<trash2> Cleanup] [off <rotate-ccw> Retry] [<pause> Pause] [<x> Clear selection]"],
    ["1 running will stop"],
  ]);
  await check("awaiting");
  await check("paused");
  await check("failed");
  expect([part("bulk-action-bar"), await hint(screen.getByTestId("bulk-action-pause"))]).toEqual([
    ["4 selected <loader-circle>3 [<trash2> Cleanup] [<rotate-ccw> Retry] [<pause> Pause] [<x> Clear selection]"],
    ["Pause"],
  ]);
  const slow = later(undefined);
  list.state.hold = slow.answer();
  fireEvent.click(screen.getByTestId("bulk-action-pause"));
  await settled();
  expect([dialog(), sent()]).toEqual([
    ["Pausing…", "[100%] [<maximize2> Expand] [off <x> Close]", "<loader-circle>", "Pausing… 0/2"],
    ["POST /runs/running {\"kind\":\"pause_run\"}"],
  ]);
  await key({ key: "Escape" });
  fireEvent.click(screen.getByTestId("bulk-action-backdrop"));
  expect(closed()).toEqual(false);
  slow.release();
  await settled();
  expect([sent(), closed(), part("bulk-count"), names().filter((id) => row(id).dataset.checked)]).toEqual([
    ["POST /runs/running {\"kind\":\"pause_run\"}", "POST /runs/awaiting {\"kind\":\"pause_run\"}"],
    true,
    ["2 selected <loader-circle>1"],
    ["paused", "failed"],
  ]);
  await press("Retry");
  expect(dialog()).toEqual([
    "<triangle-alert>",
    "Retry 1 run?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "This archives each selected run and starts a fresh run of the same pipeline. The archived runs stay viewable (read-only).",
    "[Cancel] [Retry all]",
  ]);
  await key({ key: "Escape" });
  expect([closed(), sent().length]).toEqual([true, 2]);
  await press("Retry");
  await answer("Retry all");
  await refreshed();
  expect([closed(), sent().at(-1), rows().filter((line) => line.startsWith("* ")), names()]).toEqual([
    true,
    "POST /runs/failed {\"kind\":\"retry_all\"}",
    ["* <circle-pause: Paused> <check> paused | ship 10m"],
    ["failed-again", "running", "awaiting", "paused", "waiting", "preparing", "completed", "halted", "skipped"],
  ]);
});

it("counts one as one and several as several, in what a gesture on many Runs says", async () => {
  await open({
    runs: [
      run("epic", { status: "completed" }), run("kid", { parent_run_id: "epic", status: "completed" }), run("live1", { parent_run_id: "epic" }), run("live2", { parent_run_id: "epic" }),
      run("busy1"), run("busy2"), run("bad1", { status: "failed" }), run("bad2", { status: "failed" }),
    ],
  });
  for (const id of ["epic", "busy1", "busy2"]) await check(id);
  await press("Cleanup");
  expect([dialog()![1], dialog()!.find((line) => line.startsWith("This removes"))]).toEqual([
    "Cleanup 3 runs and 1 finished child run?",
    expect.stringContaining("2 running runs will be stopped first. 2 child runs are still live: the daemon will refuse to archive their parent until they are stopped."),
  ]);
  await press("Cancel");
  await press("Clear selection");
  for (const id of ["bad1", "bad2"]) await check(id);
  await press("Retry");
  expect(dialog()![1]).toBe("Retry 2 runs?");
});

it("cleans up many Runs after a confirmation that counts what goes with them", async () => {
  const family = [run("epic", { status: "completed" }), run("kid", { parent_run_id: "epic", status: "completed" }), run("kid2", { parent_run_id: "epic", status: "failed" }), run("live", { parent_run_id: "kid" })];
  await open({ runs: [...family, run("solo", { status: "completed" }), run("busy")] });
  await check("solo");
  expect(part("bulk-action-bar")).toEqual(["1 selected [<trash2> Cleanup] [<rotate-ccw> Retry] [off <pause> Pause] [<x> Clear selection]"]);
  await key({ key: "Delete" }, row("solo"));
  expect(dialog()).toEqual([
    "<triangle-alert>",
    "Cleanup 1 run?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "This removes the selected runs' worktrees from disk and archives them. Completed outputs are kept — each run stays viewable (read-only). This can't be undone.",
    "[Cancel] [Cleanup]",
  ]);
  await press("Cancel");
  await check("epic");
  await check("busy");
  await press("Cleanup");
  expect(dialog()).toEqual([
    "<triangle-alert>",
    "Cleanup 3 runs and 2 finished child runs?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "This removes the selected runs' worktrees from disk and archives them. 1 running run will be stopped first. 1 child run is still live: the daemon will refuse to archive its parent until it is stopped. Completed outputs are kept — each run stays viewable (read-only). This can't be undone.",
    "[Cancel] [Cleanup]",
  ]);
  list.state.refuses = { "epic cleanup_run": new Status(409, { error: "live is still live" }) };
  fireEvent.click(screen.getByTestId("bulk-confirm"));
  await refreshed();
  expect([dialog(), sent(), rows()]).toEqual([
    ["<triangle-alert>", "2 archived, 1 failed", "[100%] [<maximize2> Expand] [<x> Close]", "epic — live is still live", "[Close]"],
    ["POST /runs/epic {\"kind\":\"cleanup_run\"}", "POST /runs/solo {\"kind\":\"cleanup_run\"}", "POST /runs/busy {\"kind\":\"cleanup_run\"}"],
    [
      "* [<chevron-down> Collapse child runs] <circle-check: Completed> <check> epic | ship 5m",
      "· [<chevron-down> Collapse child runs] <circle-check: Completed> kid | ship 5m",
      "· · <loader-circle: Running> live | ship 10m",
      "· <circle-x: Failed> kid2 | ship 5m",
      "<chevron-right> Archived 2",
    ],
  ]);
  fireEvent.click(screen.getByTestId("bulk-result-close"));
  expect([closed(), part("bulk-count")]).toEqual([true, ["1 selected"]]);
  await press("Clear selection");
  await key({ key: "Delete" }, row("epic"));
  expect(closed()).toEqual(true);
});

it("tells apart the archives refused for a work not kept, and archives those anyway", async () => {
  const runs = [run("ok", { status: "completed" }), run("bad", { status: "completed", name: "Bad one" }), run("worse", { status: "completed" }), run("broken", { status: "completed" })];
  const refuses = { "bad cleanup_run": notRetained(lost("bad", NOT_MERGED)), "worse cleanup_run": notRetained(lost("bad", NOT_MERGED), lost("worse", { ...NOT_MERGED, reason: "uncommitted", commits: [], files: ["a.txt"] })), "broken cleanup_run": new Status(500, { error: "the disk is read-only" }) };
  await open({ runs, refuses });
  for (const { run_id } of runs) await check(run_id);
  await press("Cleanup");
  fireEvent.click(screen.getByTestId("bulk-confirm"));
  await refreshed();
  expect([dialog(), names()]).toEqual([
    [
      "<triangle-alert>",
      "1 archived, 2 refused, 1 failed",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "These runs hold work no other branch keeps (2 commits, 1 file). Archive anyway archives them and deletes that work; Close leaves them selected.",
      "[<chevron-down> Bad one bad]",
      "shop pdo/run-bad",
      "not merged, no other branch holds its head",
      "<git-commit-horizontal> 0abcdef Commit 0",
      "<git-commit-horizontal> 1abcdef Commit 1",
      "[<chevron-right> worse worse 1 file]",
      "broken — the disk is read-only",
      "[Close] [Archive anyway (2)]",
    ],
    ["Bad one", "worse", "broken"],
  ]);
  expect(part("bulk-count")).toEqual(["3 selected"]);
  // The next one unfolds on what it would lose.
  fireEvent.click(screen.getAllByTestId("unretained-toggle")[1]);
  expect(dialog().slice(9, -2)).toEqual(["[<chevron-down> worse worse]", "shop pdo/run-worse", "files not committed", "<file-diff> a.txt uncommitted"]);
  const slow = later(undefined);
  list.state.hold = slow.answer();
  await press("Archive anyway (2)");
  expect(dialog()).toEqual(["Archiving…", "[100%] [<maximize2> Expand] [off <x> Close]", "<loader-circle>", "Archiving… 0/2"]);
  slow.release();
  await refreshed();
  expect([dialog(), sent().slice(4), names(), part("bulk-count"), toasts()]).toEqual([
    ["<triangle-alert>", "2 archived, 1 failed", "[100%] [<maximize2> Expand] [<x> Close]", "broken — the disk is read-only", "[Close]"],
    ["POST /runs/bad {\"kind\":\"cleanup_run\",\"force\":true}", "POST /runs/worse {\"kind\":\"cleanup_run\",\"force\":true}"],
    ["broken"],
    ["1 selected"],
    ["<circle-alert> Archiving run failed: the disk is read-only [<x> Dismiss]"],
  ]);
  // One alone, all of it lifted: the window closes.
  await open({ runs: runs.slice(1, 2), refuses });
  await check("bad");
  await press("Cleanup");
  fireEvent.click(screen.getByTestId("bulk-confirm"));
  await refreshed();
  expect(dialog()).toEqual([
    "<triangle-alert>",
    "0 archived, 1 refused",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "This run holds work no other branch keeps (2 commits). Archive anyway archives it and deletes that work; Close leaves it selected.",
    "Bad one bad",
    "shop pdo/run-bad",
    "not merged, no other branch holds its head",
    "<git-commit-horizontal> 0abcdef Commit 0",
    "<git-commit-horizontal> 1abcdef Commit 1",
    "[Close] [Archive anyway (1)]",
  ]);
  // Gone from the list meanwhile, it keeps its name here.
  const gone = list.state.runs;
  list.state.runs = [];
  await list.emit({ type: "event", event: { run_id: "bad", kind: "run_deleted", payload: {} } });
  await refreshed();
  expect([names(), dialog()[4]]).toEqual([[], "Bad one bad"]);
  list.state.runs = gone;
  await press("Archive anyway (1)");
  await refreshed();
  expect([closed(), rows()]).toEqual([true, ["<chevron-right> Archived 1"]]);
});

it("greys a gesture none of the Runs selected allows, and adds those of the extensions", async () => {
  const called: unknown[] = [];
  await open({
    runs: [run("r1", { status: "completed" }), run("r2"), run("r3", { status: "completed" })],
    denied: { "r1 cleanup_run": "Reserved to the owners", "r1 retry_all": "Reserved to the owners", "r2 pause_run": "Not while it deploys", "r2 cleanup_run": "Not while it deploys" },
    ext: serve([["runs/bulk", "action", "label", "Label"]], { label: (context: unknown) => void called.push(context) }),
  });
  await check("r1");
  await check("r2");
  expect([part("bulk-action-bar"), await hint(screen.getByTestId("bulk-action-cleanup"))]).toEqual([
    ["2 selected <loader-circle>1 [off <trash2> Cleanup] [off <rotate-ccw> Retry] [off <pause> Pause] [L] [<x> Clear selection]"],
    ["CleanupReserved to the owners"],
  ]);
  // Each alone: why the gesture that would be its own is refused.
  await check("r1");
  const pause = await hint(screen.getByTestId("bulk-action-pause"));
  await check("r2");
  await check("r1");
  expect([pause, await hint(screen.getByTestId("bulk-action-retry"))]).toEqual([["PauseNot while it deploys"], ["RetryReserved to the owners"]]);
  await check("r2");
  await press("Cleanup");
  await key({ key: "Delete" }, row("r1"));
  expect(closed()).toEqual(true);
  await press("Label");
  expect(called).toEqual([
    {
      "run": null,
      "project": null,
      "location": "runs/bulk",
      "selection": { kind: "run", ids: ["r1", "r2"] },
      "extension": { id: "demo", name: "Demo" },
      "contribution": "label",
    },
  ]);
  await check("r3");
  await press("Cleanup");
  expect(dialog()[0]).toEqual("<triangle-alert>");
  fireEvent.click(screen.getByTestId("bulk-confirm"));
  await refreshed();
  expect([sent(), part("bulk-count")]).toEqual([["POST /runs/r3 {\"kind\":\"cleanup_run\"}"], ["2 selected <loader-circle>1"]]);
});

it("tries again an archive that left folders on the disk, from its row or from the Run open", async () => {
  const left = { cause: "a file is locked", left_on_disk: ["/runs/old", "/runs/old-clone"], bytes_left: 2_400_000, at: at("09:19") };
  await open({ runs: [archived("old", { archive_incomplete: left })], open: "old" });
  expect([part("run-archive-incomplete"), hover("old"), await hint(screen.getByTestId("run-archive-incomplete-retry"))]).toEqual([
    [
      "<circle-x> Archive incomplete 2.3 MB left on disk · Run folder /runs/old, /runs/old-clone [<rotate-ccw>Retry] a file is locked · last attempt 41 min ago",
    ],
    "[<rotate-ccw> Retry archive cleanup] [<ellipsis> More actions for old]",
    [],
  ]);
  expect(screen.getByRole("alert")).toHaveTextContent("Archive incomplete");
  await inRow("old", "Retry archive cleanup");
  expect([sent(), part("run-archive-incomplete"), hover("old"), screen.getByRole("progressbar").getAttribute("aria-label")]).toEqual([
    ["POST /runs/old {\"kind\":\"retry_teardown\"}"],
    [
      "<circle-x> Archive incomplete 2.3 MB left on disk · Run folder /runs/old, /runs/old-clone [off <loader-circle>Retrying…] a file is locked · last attempt 41 min ago",
    ],
    "[off <rotate-ccw> Retry archive cleanup] [<ellipsis> More actions for old]",
    "Retrying archive cleanup",
  ]);
  // Still incomplete: what is left now, and Retry again.
  list.change("old", { archive_incomplete: { ...left, cause: "still locked", bytes_left: 1_200_000 } }, "run_archive_incomplete");
  await refreshed();
  expect([part("run-archive-incomplete"), hover("old"), toasts(), screen.queryByRole("progressbar")]).toEqual([
    [
      "<circle-x> Archive incomplete 1.1 MB left on disk · Run folder /runs/old, /runs/old-clone [<rotate-ccw>Retry] still locked · last attempt 41 min ago",
    ],
    "[<rotate-ccw> Retry archive cleanup] [<ellipsis> More actions for old]",
    [],
    null,
  ]);
  list.state.refuses = { "old retry_teardown": refused("Reserved to the owners") };
  await press("Retry");
  expect([part("run-archive-incomplete"), toasts()]).toEqual([
    [
      "<circle-x> Archive incomplete 1.1 MB left on disk · Run folder /runs/old, /runs/old-clone [<rotate-ccw>Retry] still locked · last attempt 41 min ago",
    ],
    ["<circle-alert> Retrying archive cleanup failed: Reserved to the owners [<x> Dismiss]"],
  ]);
  list.state.refuses = {};
  await press("Retry");
  list.change("old", { archive_incomplete: undefined }, "run_teardown_done");
  await refreshed();
  expect([part("run-archive-incomplete"), hover("old"), rows(), toasts()]).toEqual([
    ["(no run-archive-incomplete)"],
    "[<trash2> Forget] [<ellipsis> More actions for old]",
    ["<chevron-down> Archived 1", "> <circle-check: Completed> old | ship 2m"],
    [
      "<circle-alert> Retrying archive cleanup failed: Reserved to the owners [<x> Dismiss]",
      "<circle-check> Archive completed · 1.1 MB reclaimed [<x> Dismiss]",
    ],
  ]);
  // Not asked from here: no word of it. Before its measure, no size.
  await open({ runs: [archived("old", { archive_incomplete: { ...left, bytes_left: undefined, left_on_disk: [] } })], open: "old", denied: { "old cleanup_run": "Reserved to the owners" } });
  expect([part("run-archive-incomplete"), hover("old"), await hint(screen.getByTestId("run-archive-incomplete-retry"))]).toEqual([
    ["<circle-x> Archive incomplete Folders left on disk [off <rotate-ccw>Retry] a file is locked · last attempt 41 min ago"],
    "[off <rotate-ccw> Retry archive cleanup] [<ellipsis> More actions for old]",
    ["Reserved to the owners"],
  ]);
  list.change("old", { archive_incomplete: undefined }, "run_teardown_done");
  await refreshed();
  expect([part("run-archive-incomplete"), toasts()]).toEqual([["(no run-archive-incomplete)"], []]);
});
