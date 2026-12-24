import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { registerNewRunOpener } from "../shared/extensions/newRun";
import type { PreparationFailure } from "../shared/generated/PreparationFailure";
import type { RunState } from "../shared/generated/RunState";
import type { SetAside } from "../shared/generated/SetAside";
import Toaster from "../shared/ui/Toaster";
import { at } from "../test/clock";
import { later, Status } from "../test/daemon";
import { hint, press, settled } from "../test/hands";
import { aroundEachPart, daemon, denied, page, sent, toasts } from "../test/parts";
import { serve } from "../test/runsList";
import { seen } from "../test/seen";
import PreparationBanner, { PreparationLine } from "./components/PreparationBanner";
import RunFailureBanner from "./components/RunFailureBanner";
import { SetAsideLine } from "./components/SetAsideLine";
import WaitingForRunnerBanner, { WaitingForRunnerLine } from "./components/WaitingForRunnerBanner";
import WaitingForStartedNodesBanner, { WaitingForStartedNodesReason } from "./components/WaitingForStartedNodesBanner";
import { useSelectedRunGestures } from "./store/gestureRightsStore";

/** What a Run says when it does not simply run: a line above its canvas, a banner first in its Info tab. */
aroundEachPart({ "POST /runs/*/commands": { ok: true } });

let stopped: number;
function Shown({ run }: { run: RunState | null }) {
  useSelectedRunGestures(run);
  const onStopped = () => void (stopped += 1);
  return (
    <>
      <section>
        <WaitingForRunnerLine run={run} />
        <PreparationLine run={run} />
        <SetAsideLine run={run} />
        <WaitingForStartedNodesBanner run={run} />
      </section>
      <section>
        <WaitingForRunnerBanner run={run} onStopped={onStopped} />
        <PreparationBanner run={run} onStopped={onStopped} />
        {run && <RunFailureBanner run={run} />}
        <WaitingForStartedNodesReason run={run} />
      </section>
      <Toaster />
    </>
  );
}
const a = (over: Partial<RunState>) => ({ run_id: "r1", status: "running", nodes: {}, target_repo: "/src/acme/api.git", pipeline_id: "ship", ...over }) as RunState;
let rerender: (ui: React.ReactElement) => void;
/** The Run on screen; once shown, it changes. */
async function show(run: Partial<RunState> | null, again = false) {
  const ui = <Shown run={run && a(run)} />;
  if (again) rerender(ui);
  else [{ rerender }, stopped] = [render(ui), 0];
  await settled();
}
/** What each says and its tone: a line's, a banner's. */
const tones = () => [...document.querySelectorAll<HTMLElement>(".cv-line, .d-banner")].map((el) => `${el.getAttribute("role")} ${el.dataset.st ?? el.style.getPropertyValue("--st")}${el.querySelector(".d-spin") ? " spins" : ""}`);

const cloning = { runner: "8f1c", runner_name: "box-1", phase: "cloning" } as const;

it("from the queue to its first node: its place, then what its Runner prepares, then nothing", async () => {
  await show(null);
  expect(page()).toEqual([]);
  const steps: Record<string, Partial<RunState>> = {
    "in line": { status: "waiting_for_runner", queue_rank: 2 },
    "in line, the place unknown": { status: "waiting_for_runner" },
    "cloning": { status: "preparing", preparation: cloning },
    "provisioning": { status: "preparing", preparation: { ...cloning, phase: "provisioning" } },
    "cloning, from where unknown": { status: "preparing", preparation: cloning, target_repo: undefined },
    "prepared by whom unknown": { status: "preparing" },
  };
  const said: Record<string, unknown> = {};
  for (const [step, run] of Object.entries(steps)) {
    await show(run, true);
    said[step] = [...page(), ...tones(), ...screen.queryAllByRole("progressbar").map((bar) => `${bar.getAttribute("aria-label")} ${bar.dataset.indeterminate}`)];
  }
  expect(said).toEqual({
    "in line": [
      "<hourglass> Waiting for a Runner · 2nd in line‹Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place.›",
      "<hourglass> Waiting for a Runner · 2nd in line Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place. [<square>Stop]‹Ends the Run without starting anything›",
      "status skipped",
      "status var(--color-st-skipped)",
    ],
    "in line, the place unknown": [
      "<hourglass> Waiting for a Runner‹Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place.›",
      "<hourglass> Waiting for a Runner Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place. [<square>Stop]‹Ends the Run without starting anything›",
      "status skipped",
      "status var(--color-st-skipped)",
    ],
    "cloning": [
      "<loader-circle> Preparing on box-1 · cloning…‹Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing.›",
      "<loader-circle> Preparing on box-1 · cloning api… Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing. [<square>Stop]‹Ends the Run without starting anything›",
      "status skipped",
      "status var(--color-st-skipped)",
      "Preparing on box-1 · cloning… true",
    ],
    "provisioning": [
      "<loader-circle> Preparing on box-1 · provisioning…‹Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing.›",
      "<loader-circle> Preparing on box-1 · provisioning… Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing. [<square>Stop]‹Ends the Run without starting anything›",
      "status skipped",
      "status var(--color-st-skipped)",
      "Preparing on box-1 · provisioning… true",
    ],
    "cloning, from where unknown": [
      "<loader-circle> Preparing on box-1 · cloning…‹Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing.›",
      "<loader-circle> Preparing on box-1 · cloning… Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing. [<square>Stop]‹Ends the Run without starting anything›",
      "status skipped",
      "status var(--color-st-skipped)",
      "Preparing on box-1 · cloning… true",
    ],
    "prepared by whom unknown": [
      "<loader-circle> Preparing‹Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing.›",
      "<loader-circle> Preparing Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing. [<square>Stop]‹Ends the Run without starting anything›",
      "status skipped",
      "status var(--color-st-skipped)",
      "Preparing true",
    ],
  });
  await show({ status: "running", preparation: cloning, queue_rank: 1 }, true);
  expect(page()).toEqual([]);
  // The repository by its last name, however it is written.
  const names: Record<string, string> = {};
  for (const target_repo of ["https://git.example.com/acme/api.git", "C:\\src\\api", "/src/api/"]) {
    await show({ status: "preparing", preparation: cloning, target_repo }, true);
    names[target_repo] = screen.getByTestId("run-preparing").textContent.split("…")[0];
  }
  expect(names).toEqual({
    "https://git.example.com/acme/api.git": "Preparing on box-1 · cloning api",
    "C:\\src\\api": "Preparing on box-1 · cloning api",
    "/src/api/": "Preparing on box-1 · cloning api",
  });
});

it.each([
  ["in line", { status: "waiting_for_runner", queue_rank: 1 }],
  ["prepared", { status: "preparing", preparation: cloning }],
] as const)("a Run %s is stopped by Stop: once, said when it fails, greyed for who may not", async (_, run) => {
  const button = () => seen(document.querySelector(".d-banner__actions")!, { titles: true }).join();
  denied["r1 cancel_run"] = "You can't stop runs in Shop.";
  await show(run);
  expect([button(), await hint(screen.getByRole("button"))]).toEqual(["[off <square>Stop]‹Ends the Run without starting anything›", ["You can't stop runs in Shop."]]);
  fireEvent.click(screen.getByRole("button"));
  await settled();
  expect(sent()).toEqual([]);
  delete denied["r1 cancel_run"];
  fireEvent.focus(window);
  await settled();
  const no = later(new Status(500, { error: "tmux is gone" }));
  daemon.on("POST /runs/*/commands", no.answer);
  await press("Stop");
  expect(button()).toBe("[off <loader-circle>Stopping…]‹Ends the Run without starting anything›");
  await press(/Stopping/);
  no.release();
  await settled();
  expect([button(), toasts(), stopped]).toEqual(["[<square>Stop]‹Ends the Run without starting anything›", ["<circle-alert> Stopping run failed: tmux is gone [<x> Dismiss]"], 0]);
  const yes = later({ ok: true });
  daemon.on("POST /runs/*/commands", yes.answer);
  await press("Stop");
  expect(stopped).toBe(0);
  yes.release();
  await settled();
  expect([sent(), stopped]).toEqual([Array(2).fill('POST /runs/r1/commands {"kind":"cancel_run"}'), 1]);
});

it("set aside: since when and for how many nodes, where it resumes, its place in line", async () => {
  const aside: SetAside = { since: at("08:42"), runner_name: "aws-1", phase: "set_aside" } as SetAside;
  const nodes = (count: number) => Object.fromEntries([1, 2, 3].map((n) => [`n${n}`, { node_id: `n${n}`, status: "awaiting_user", set_aside: n <= count }])) as unknown as RunState["nodes"];
  const steps: Record<string, Partial<RunState>> = {
    "one node": { set_aside: aside, nodes: nodes(1) },
    "two nodes": { set_aside: aside, nodes: nodes(2) },
    "no node said": { set_aside: aside },
    "an instant nobody can read": { set_aside: { ...aside, since: "soon" }, nodes: nodes(1) },
    "resuming": { set_aside: { ...aside, phase: "resuming", resuming_on: "aws-2" } },
    "resuming, where unknown": { set_aside: { ...aside, phase: "resuming" } },
    "in line, an answer kept": { set_aside: { ...aside, phase: "waiting", queue_rank: 1, answers: [{ node_id: "n1", iter: 1, text: "ok" }] } as SetAside },
    "in line, the cause known": { set_aside: { ...aside, phase: "waiting", waits_because: "aws-1 is lost", answers: [] } },
  };
  const said: Record<string, unknown> = {};
  await show(null);
  for (const [step, run] of Object.entries(steps)) {
    await show({ status: "awaiting_user", ...run }, true);
    said[step] = [...page(), ...tones(), document.querySelector<HTMLElement>(".cv-line")!.dataset.phase];
  }
  expect(said).toEqual({
    "one node": [
      "<moon> Set aside since 08:42 · 1 node awaits you · it takes no place; an answer resumes it‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "status skipped",
      "set_aside",
    ],
    "two nodes": [
      "<moon> Set aside since 08:42 · 2 nodes await you · it takes no place; an answer resumes it‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "status skipped",
      "set_aside",
    ],
    "no node said": [
      "<moon> Set aside since 08:42 · 1 node awaits you · it takes no place; an answer resumes it‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "status skipped",
      "set_aside",
    ],
    "an instant nobody can read": [
      "<moon> Set aside since soon · 1 node awaits you · it takes no place; an answer resumes it‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "status skipped",
      "set_aside",
    ],
    "resuming": ["<loader-circle> Resuming on aws-2…‹Its conversation and its files come back, in about 20 s.›", "status running spins", "resuming"],
    "resuming, where unknown": ["<loader-circle> Resuming on a Runner…‹Its conversation and its files come back, in about 20 s.›", "status running spins", "resuming"],
    "in line, an answer kept": [
      "<hourglass> Waiting for a Runner to resume · 1st in line · your answer is kept‹Every Runner that carries it is full. It resumes first, ahead of the new Runs.›",
      "status skipped",
      "waiting",
    ],
    "in line, the cause known": ["<hourglass> Waiting for a Runner to resume‹Aws-1 is lost. It resumes first, ahead of the new Runs.›", "status skipped", "waiting"],
  });
  await show({ status: "awaiting_user", nodes: nodes(1) }, true);
  expect(page()).toEqual([]);
});

it("at End, says how many nodes it still waits for (ADR-0086)", async () => {
  await show({ waiting_for_started_nodes: 1 });
  expect([...page(), ...tones()]).toEqual([
    "<loader-circle> Reached End, waiting for 1 started node‹The run ends when they are done›",
    "Reached End, waiting for 1 started node",
    "The run ends by itself when they are done.",
    "status awaiting spins",
  ]);
  await show({ waiting_for_started_nodes: 2 }, true);
  expect(page()).toEqual(["<loader-circle> Reached End, waiting for 2 started nodes‹The run ends when they are done›", "Reached End, waiting for 2 started nodes", "The run ends by itself when they are done."]);
  await show({ waiting_for_started_nodes: 0 }, true);
  expect(page()).toEqual([]);
});

const refused: PreparationFailure = { ...cloning, cause: "no token for git.example.com", remedy: "Add a token.", code: "git_credentials_refused" };
const failed: Partial<RunState> = { status: "failed", failure_reason: "The Run is refused: no token for git.example.com. Add a token.", preparation_failure: refused };

it("over, but not green: how it ended and why, the cause and the remedy of a failed preparation apart (CORE-442)", async () => {
  const ends: Record<string, Partial<RunState>> = {
    "failed": { status: "failed", failure_reason: "node `build` exited 1" },
    "halted": { status: "halted", failure_reason: "stopped by its loop", preparation_failure: refused },
    "skipped": { status: "skipped", failure_reason: "nothing to review" },
    "not cloned": failed,
    "not provisioned": { ...failed, preparation_failure: { ...refused, phase: "provisioning", remedy: undefined } },
  };
  await show(null);
  const said: Record<string, unknown> = {};
  for (const [end, run] of Object.entries(ends)) {
    await show(run, true);
    said[end] = [...page(), ...tones(), screen.getByTestId("run-failure-reason-text").textContent];
  }
  expect(said).toEqual({
    "failed": ["<circle-x> Failed node `build` exited 1‹node `build` exited 1›", "alert var(--color-st-failed)", "node `build` exited 1"],
    "halted": ["<triangle-alert> Halted stopped by its loop‹stopped by its loop›", "status var(--color-st-blocked)", "stopped by its loop"],
    "skipped": ["<circle-arrow-right> Skipped nothing to review‹nothing to review›", "status var(--color-st-skipped)", "nothing to review"],
    "not cloned": [
      "<circle-x> Clone failed on box-1 [<rotate-ccw>Start again]‹Opens New Run with this Run's Projet, repositories, pipeline and prompt› Cause: no token for git.example.com",
      "Remedy: Add a token.",
      "alert var(--color-st-failed)",
      "Cause: no token for git.example.com\nRemedy: Add a token.",
    ],
    "not provisioned": [
      "<circle-x> Provisioning failed on box-1 [<rotate-ccw>Start again]‹Opens New Run with this Run's Projet, repositories, pipeline and prompt› Cause: no token for git.example.com",
      "alert var(--color-st-failed)",
      "Cause: no token for git.example.com",
    ],
  });
  await show({ status: "failed", preparation_failure: refused }, true);
  expect(page()).toEqual([]);
});

it("a Run not prepared starts again in New Run, on what it was launched with", async () => {
  const opened: unknown[] = [];
  const close = registerNewRunOpener((...asked) => (opened.push(asked), true));
  await show({ ...failed, project_id: "shop", input: "Fix the login", target_repos: [{ repo: "/src/web" }, { repo: " " }] as RunState["target_repos"] });
  await press("Start again");
  await show({ ...failed, target_repo: "", pipeline_id: undefined }, true);
  await press("Start again");
  close();
  await press("Start again");
  expect(opened).toEqual([[{ project: "shop", repositories: ["/src/acme/api.git", "/src/web"], input: "Fix the login" }, "ship"], [{}, undefined]]);
});

it("hands the failure to the extensions, whose gestures stand before Start again", async () => {
  const called: unknown[] = [];
  daemon.on("GET /ext", serve([["run/failure", "action", "fix", "Add a token"]], { fix: (context: object) => void called.push(context) }));
  await show(failed);
  expect(page()).toEqual([
    "<circle-x> Clone failed on box-1 [A Add a token] [<rotate-ccw>Start again]‹Opens New Run with this Run's Projet, repositories, pipeline and prompt› Cause: no token for git.example.com",
    "Remedy: Add a token.",
  ]);
  await press("Add a token");
  await show({ status: "failed", failure_reason: "node `build` exited 1" }, true);
  await press("Add a token");
  expect(called).toEqual([
    {
      "run": { id: "r1", name: null, status: "failed", attributes: {} },
      "project": null,
      "location": "run/failure",
      "failure": {
        "reason": "The Run is refused: no token for git.example.com. Add a token.",
        "phase": "cloning",
        "cause": "no token for git.example.com",
        "remedy": "Add a token.",
        "code": "git_credentials_refused",
      },
      "extension": { id: "demo", name: "Demo" },
      "contribution": "fix",
    },
    {
      "run": { id: "r1", name: null, status: "failed", attributes: {} },
      "project": null,
      "location": "run/failure",
      "failure": { reason: "node `build` exited 1", phase: null, cause: null, remedy: null, code: null },
      "extension": { id: "demo", name: "Demo" },
      "contribution": "fix",
    },
  ]);
  await show({ status: "halted", failure_reason: "stopped" }, true);
  expect(page()).toEqual(["<triangle-alert> Halted stopped‹stopped›"]);
});
