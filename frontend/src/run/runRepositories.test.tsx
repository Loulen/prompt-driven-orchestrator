import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { SourceDriftChip } from "../pipeline/components/InspectorPrimitives";
import type { BranchFetchError } from "../shared/generated/BranchFetchError";
import type { RunState } from "../shared/generated/RunState";
import type { RunStatus } from "../shared/generated/RunStatus";
import type { SourceDrift } from "../shared/generated/SourceDrift";
import Toaster from "../shared/ui/Toaster";
import { at } from "../test/clock";
import { type Asked, later, settle, Status } from "../test/daemon";
import { hint, press, settled } from "../test/hands";
import { aroundEachPart, daemon, denied, toasts } from "../test/parts";
import { seen } from "../test/seen";
import RepositoriesSection from "./components/RepositoriesSection";
import { useSourceDrift } from "./store/useSourceDrift";

/** The repositories of a Run: where it was cut from and how far that has moved since, the others it reads or writes. */
const branches = { branches: [{ name: "main", kind: "local" }], last_fetch_at: null, fetch_error: null };
aroundEachPart({
  "GET /runs/*/source-drift": () => drift,
  "GET /repos/validate": ({ query }: Asked) => (query.path === "/src/web" ? { valid: true } : { valid: false, error: "not a repository" }),
  "GET /repos/branches": branches,
  "POST /repos/fetch": branches,
  "PATCH /runs/*/repos": { run_id: "r1" },
});
const measured = (over: Partial<Extract<SourceDrift, { state: "available" }>> = {}): SourceDrift => ({
  state: "available", source_branch: "main", fork: "a1b2c3d", ahead: 1, behind: 3, local_behind: 1, upstream: "origin/main", upstream_behind: 3, last_fetch_at: at("08:00"), ...over,
});
let drift: SourceDrift | Status = measured();

const a = (over: Partial<RunState> = {}) => ({ run_id: "20261201-100000-abc1234", status: "running", nodes: {}, target_repo: "/src/api", source_branch: "main", fork_sha: "a1b2c3d4e5f6", ...over }) as unknown as RunState;
let edited: number;
let rerender: (ui: React.ReactElement) => void;
const ui = (run: RunState) => (
  <>
    <RepositoriesSection key={run.run_id} run={run} onEdited={() => void (edited += 1)} />
    <Toaster />
  </>
);
async function show(run = a()) {
  [{ rerender }, edited] = [render(ui(run)), 0];
  await settled();
}
const update = async (run: RunState) => (rerender(ui(run)), settled());
const section = () => seen(screen.getByTestId("run-repositories"), { titles: true });
const patches = () => daemon.asked(/^PATCH/).map((line) => line.replace("/runs/20261201-100000-abc1234", ""));

const LIB = { repo: "/src/lib", alias: "lib", sha: "cafebabe1234", base_branch: "dev" };
const DOCS = { repo: "/src/docs", alias: "docs", sha: "bbbb22223333", read_only: true };

it("lists the primary, with its cut and its drift, then the others with what the Run may do in them; frozen once over", async () => {
  await show(a({ target_repos: [LIB, DOCS] }));
  expect(section()).toEqual([
    "[<chevron-down> Primary]",
    "<folder-git2> /src/api‹/src/api› 1↑ 3↓‹1↑ commit on pdo/run-…234 since the fork⏎3↓ arrived on the source: main +1 · origin/main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.› PRIMARY",
    "<git-branch>main · a1b2c3d4",
    "[<chevron-down> Secondary 2] [<plus> Add repository]",
    "<folder-git2> /src/lib‹/src/lib› <git-branch>dev · cafebabe WRITABLE [<x> Remove secondary repository lib]",
    "<folder-git2> /src/docs‹/src/docs› <git-branch>HEAD · bbbb2222 READ-ONLY [<x> Remove secondary repository docs]",
    "Applies to nodes launched after this change; running nodes keep their current context.",
  ]);
  const editable: Record<string, unknown> = {};
  for (const status of ["running", "awaiting_user", "paused", "completed", "failed", "halted", "skipped", "archived"] as RunStatus[]) {
    await update(a({ status, target_repos: [LIB] }));
    editable[status] = [screen.queryAllByRole("button").length, screen.queryByTestId("spawn-visibility-note")?.textContent];
  }
  expect(editable).toEqual({
    "running": [4, "Applies to nodes launched after this change; running nodes keep their current context."],
    "awaiting_user": [4, "Applies to nodes launched after this change; running nodes keep their current context."],
    "paused": [4, "Applies to nodes launched after this change; running nodes keep their current context."],
    "completed": [2, undefined],
    "failed": [2, undefined],
    "halted": [2, undefined],
    "skipped": [2, undefined],
    "archived": [2, undefined],
  });
  await update(a({ status: "completed" }));
  expect(section()).toEqual([
    "[<chevron-down> Primary]",
    "<folder-git2> /src/api‹/src/api› 1↑ 3↓‹1↑ commit on pdo/run-…234 since the fork⏎3↓ arrived on the source: main +1 · origin/main +3⏎Fork a1b2c3d · local refs, remote as of fetch 2 h ago⏎Merging back will need a merge or rebase.› PRIMARY",
    "<git-branch>main · a1b2c3d4",
    "[<chevron-down> Secondary 0]",
    "<folder-git2> None",
  ]);
});

it("says where the primary was cut, and when what it was cut from could not be refreshed (#804)", async () => {
  await show();
  const cuts: Record<string, Partial<RunState>> = {
    "a branch": { source_branch: "origin/main" },
    "no branch": { source_branch: undefined },
    "no commit known": { fork_sha: undefined },
    "a failed fetch": { source_fetch_error: { kind: "network", message: "could not resolve host" } },
    "no remote": { source_fetch_error: { kind: "no_remote", message: "" } as RunState["source_fetch_error"] },
  };
  const said: Record<string, unknown> = {};
  for (const [name, over] of Object.entries(cuts)) {
    await update(a(over));
    said[name] = [seen(screen.getByTestId("primary-repo-cut"), { titles: true }).join(), screen.queryByRole("img", { name: /cut from/ })?.getAttribute("aria-label")];
  }
  expect(said).toEqual({
    "a branch": ["<git-branch>origin/main · a1b2c3d4", undefined],
    "no branch": ["<git-branch>HEAD · a1b2c3d4", undefined],
    "no commit known": ["<git-branch>main", undefined],
    "a failed fetch": [
      "<git-branch>main · a1b2c3d4<cloud-off>‹Fetch failed before the cut — cut from local state. could not resolve host›",
      "Fetch failed before the cut — cut from local state. could not resolve host",
    ],
    "no remote": ["<git-branch>main · a1b2c3d4<cloud-off>‹No remote — cut from the local HEAD.›", "No remote — cut from the local HEAD."],
  });
});

it("removes another repository, one gesture at a time, and says why when the daemon refuses", async () => {
  await show(a({ target_repos: [LIB, DOCS] }));
  const slow = later(new Status(409, { error: "run_not_editable", message: "the run is over" }));
  daemon.on("PATCH /runs/*/repos", slow.answer);
  await press("Remove secondary repository lib");
  const buttons = () => screen.getAllByRole("button").map((b) => seen(b).join());
  expect([buttons(), edited]).toEqual([
    ["[<chevron-down> Primary]", "[<chevron-down> Secondary 2]", "[off <plus> Add repository]", "[off <x> Remove secondary repository lib]", "[off <x> Remove secondary repository docs]"],
    0,
  ]);
  slow.release();
  await settled();
  expect([buttons(), screen.getByTestId("run-repos-error").textContent, screen.getByRole("alert").style.getPropertyValue("--st"), edited, toasts()]).toEqual([
    ["[<chevron-down> Primary]", "[<chevron-down> Secondary 2]", "[<plus> Add repository]", "[<x> Remove secondary repository lib]", "[<x> Remove secondary repository docs]"],
    "Not changedthe run is over",
    "var(--color-st-failed)",
    0,
    [],
  ]);
  daemon.down = true;
  await press("Remove secondary repository docs");
  expect([screen.getByTestId("run-repos-error").textContent, edited]).toEqual(["Not changedThe edit could not be sent — the daemon may be unreachable.", 0]);
  daemon.down = false;
  daemon.on("PATCH /runs/*/repos", { run_id: "r1" });
  await press("Remove secondary repository docs");
  expect([screen.queryByTestId("run-repos-error"), edited]).toEqual([null, 1]);
  expect(patches()).toEqual(["PATCH /repos {\"remove\":[\"lib\"]}", "PATCH /repos {\"remove\":[\"docs\"]}", "PATCH /repos {\"remove\":[\"docs\"]}"]);
});

it("adds a repository once it is known to be one, written or only read (ADR-0047)", async () => {
  await show();
  await press("Add repository");
  expect(screen.queryByTestId("add-secondary-repo")).toBeNull();
  const draft = () => screen.getByTestId("secondary-repo-draft");
  const add = () => within(draft()).getByTestId<HTMLButtonElement>("confirm-add-secondary-repo");
  const path = async (value: string) => {
    fireEvent.change(within(draft()).getByTestId("target-repo-input"), { target: { value } });
    await settle(1_000);
  };
  expect([seen(draft()), add().disabled]).toEqual([
    [
      "<folder-git2>",
      "{Secondary repository 1: (Path or URL)}",
      "[<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "[<trash2> Remove secondary repository]",
      "[off Add repository]",
    ],
    true,
  ]);
  // One changes one's mind, and starts again.
  await press("Remove secondary repository");
  expect(screen.queryByTestId("secondary-repo-draft")).toBeNull();
  await press("Add repository");
  await path("/src/nothing");
  expect(add().disabled).toBe(true);
  await path("/src/web");
  expect([seen(draft()), add().disabled]).toEqual([
    [
      "<folder-git2>",
      "{Secondary repository 1: /src/web} /src /web",
      "<circle-check> [<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "[read-only] [on writable]",
      "[<trash2> Remove secondary repository]",
      "[<laptop> main <chevron-down>]",
      "[<laptop> No upstream branch]",
      "[Add repository]",
    ],
    false,
  ]);
  const slow = later(new Status(400, { error: "bad_secondary_repo", message: "already the primary" }));
  daemon.on("PATCH /runs/*/repos", slow.answer);
  fireEvent.click(add());
  await settled();
  expect(add().disabled).toBe(true);
  slow.release();
  await settled();
  expect([screen.getByTestId("run-repos-error").textContent, add().disabled, edited]).toEqual(["Not changedalready the primary", false, 0]);
  daemon.on("PATCH /runs/*/repos", { run_id: "r1" });
  fireEvent.click(within(draft()).getByRole("radio", { name: "read-only" }));
  await settled();
  fireEvent.click(add());
  await settled();
  expect([screen.queryByTestId("secondary-repo-draft"), screen.queryByTestId("run-repos-error"), edited]).toEqual([null, null, 1]);
  expect(patches()).toEqual([
    "PATCH /repos {\"add\":[{\"repo\":\"/src/web\",\"base_branch\":\"main\",\"read_only\":false}]}",
    "PATCH /repos {\"add\":[{\"repo\":\"/src/web\",\"base_branch\":\"main\",\"read_only\":true}]}",
  ]);
});

it("greys the gestures for who may not edit the repositories, with the reason", async () => {
  denied["20261201-100000-abc1234 edit_repos"] = "You can't edit runs in Shop.";
  await show(a({ target_repos: [LIB] }));
  const buttons = screen.getAllByTestId(/^(add|remove)-secondary/);
  const said = [];
  for (const button of buttons) {
    said.push([seen(button).join(), await hint(button)]);
    fireEvent.click(button);
  }
  await settled();
  expect(said).toEqual([
    ["[off <plus> Add repository]", ["Add repositoryYou can't edit runs in Shop."]],
    ["[off <x> Remove secondary repository lib]", ["Remove secondary repository libYou can't edit runs in Shop."]],
  ]);
  expect([patches(), screen.queryByTestId("secondary-repo-draft")]).toEqual([[], null]);
});

/** The other place that shows the drift, Run info, holds its one gesture: fetch. */
function Source({ run }: { run: RunState }) {
  const source = useSourceDrift(run);
  return (
    <>
      <SourceDriftChip drift={source.drift} runId={run.run_id} fetchError={source.fetchError} />
      <button type="button" onClick={() => void source.refresh()}>
        {source.fetching ? "Fetching" : "Fetch"}
      </button>
    </>
  );
}
const chip = () => {
  const el = screen.queryByTestId("source-drift-chip");
  return el && [el.dataset.drift, ...[...el.querySelectorAll("span")].map((axis) => `${axis.textContent} ${axis.className}`), el.textContent, ...el.title.split("\n")];
};

it("says how far the source of the Run has moved: what each number counts and what it means for the merge (#803)", async () => {
  const drifts: Record<string, [SourceDrift, string?]> = {
    "both sides": [measured()],
    "nothing new on the source": [measured({ ahead: 2, behind: 0, local_behind: 0, upstream_behind: 0 })],
    "a source that is a remote branch": [measured({ source_branch: "origin/main", behind: 2, local_behind: undefined, upstream: undefined, upstream_behind: undefined })],
    "never fetched, a short id": [measured({ last_fetch_at: undefined, upstream_behind: undefined }), "r1"],
    "the branch is gone": [{ state: "unavailable", reason: "branch deleted" }],
  };
  const said: Record<string, unknown> = {};
  for (const [name, [value, id]] of Object.entries(drifts)) {
    drift = value;
    const { unmount } = render(<Source run={a(id ? { run_id: id } : {})} />);
    await settled();
    said[name] = chip();
    unmount();
  }
  expect(said).toEqual({
    "both sides": [
      "drift",
      "1↑ text-st-running",
      "3↓ text-st-await",
      "1↑3↓",
      "1↑ commit on pdo/run-…234 since the fork",
      "3↓ arrived on the source: main +1 · origin/main +3",
      "Fork a1b2c3d · local refs, remote as of fetch 2 h ago",
      "Merging back will need a merge or rebase.",
    ],
    "nothing new on the source": [
      "drift",
      "2↑ text-st-running",
      "0↓ text-st-await",
      "2↑0↓",
      "2↑ commits on pdo/run-…234 since the fork",
      "0↓ arrived on the source: main +0 · origin/main +0",
      "Fork a1b2c3d · local refs, remote as of fetch 2 h ago",
    ],
    "a source that is a remote branch": [
      "drift",
      "1↑ text-st-running",
      "2↓ text-st-await",
      "1↑2↓",
      "1↑ commit on pdo/run-…234 since the fork",
      "2↓ arrived on the source: origin/main +2",
      "Fork a1b2c3d · local refs, remote as of fetch 2 h ago",
      "Merging back will need a merge or rebase.",
    ],
    "never fetched, a short id": [
      "drift",
      "1↑ text-st-running",
      "3↓ text-st-await",
      "1↑3↓",
      "1↑ commit on pdo/run-r1 since the fork",
      "3↓ arrived on the source: main +1",
      "Fork a1b2c3d · local refs, remote as of no fetch on record",
      "Merging back will need a merge or rebase.",
    ],
    "the branch is gone": ["unavailable", "unavailable", "branch deleted"],
  });
  drift = new Status(500);
  render(<Source run={a()} />);
  await settled();
  expect(chip()).toBeNull();
  expect(daemon.asked(/POST/)).toEqual([]);
});

it("fetches the source on demand only; a failed fetch leaves the Run's own count, and says why", async () => {
  drift = measured({ behind: 0, local_behind: 0, upstream_behind: 0 });
  const { rerender } = render(<Source run={a()} />);
  expect(chip()).toBeNull();
  await settled();
  expect(chip()![2]).toBe("0↓ text-st-await");
  const slow = later(branches);
  daemon.on("POST /repos/fetch", slow.answer);
  drift = measured();
  await press("Fetch");
  expect([chip()![2], screen.getByRole("button").textContent]).toEqual(["0↓ text-st-await", "Fetching"]);
  await press("Fetching");
  slow.release();
  await settled();
  expect([chip()![2], screen.getByRole("button").textContent]).toEqual(["3↓ text-st-await", "Fetch"]);
  expect(daemon.asked(/fetch/)).toEqual(["POST /repos/fetch?path=/src/api"]);
  daemon.on("POST /repos/fetch", { ...branches, fetch_error: { kind: "network", message: "could not resolve host" } as BranchFetchError });
  await press("Fetch");
  expect(chip()).toEqual([
    "unknown",
    "1↑ text-st-running",
    "? text-text-3",
    "1↑?",
    "1↑ commit on pdo/run-…234 since the fork",
    "↓ unknown — the last fetch failed: could not resolve host",
    "Local main has 1 since the fork.",
    "Fork a1b2c3d · local refs, remote as of fetch 2 h ago",
  ]);
  drift = measured({ local_behind: undefined });
  daemon.on("POST /repos/fetch", new Status(500, { error: "git is gone" }));
  await press("Fetch");
  expect(chip()).toEqual([
    "unknown",
    "1↑ text-st-running",
    "? text-text-3",
    "1↑?",
    "1↑ commit on pdo/run-…234 since the fork",
    "↓ unknown — the last fetch failed: git is gone",
    "Fork a1b2c3d · local refs, remote as of fetch 2 h ago",
  ]);
  drift = new Status(500);
  await press("Fetch");
  expect([chip(), screen.getByRole("button").textContent]).toEqual([null, "Fetch"]);
  // Another Run: nothing of the first shows meanwhile, nor of a fetch that ends late.
  drift = measured({ ahead: 7 });
  const late = later(branches);
  daemon.on("POST /repos/fetch", late.answer);
  await press("Fetch");
  const next = later(measured({ ahead: 9 }));
  daemon.on("GET /runs/r2/source-drift", next.answer);
  rerender(<Source run={a({ run_id: "r2" })} />);
  await settled();
  expect([chip(), screen.getByRole("button").textContent]).toEqual([null, "Fetch"]);
  next.release();
  await settled();
  expect(chip()![1]).toBe("9↑ text-st-running");
  // A Run without repository has no source: never asked.
  const before = daemon.asked(/source-drift/).length;
  rerender(<Source run={a({ run_id: "r3", no_repo: true, target_repo: "" })} />);
  await press("Fetch");
  expect([chip(), daemon.asked(/source-drift/).length - before, daemon.asked(/fetch/).length]).toEqual([null, 0, 5]);
  late.release();
  await settled();
  expect(chip()).toBeNull();
});
