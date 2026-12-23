import { useCallback, useEffect, useState } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BranchList } from "../shared/generated/BranchList";
import { branch, held, refuse, Refusal, remoteBranch, tracking, workspaceDaemon, type WorkspaceDaemon } from "../test/workspaceDaemon";
import { seen } from "../test/seen";
import RepoCombobox from "./components/RepoCombobox";
import SourceBranchField from "./components/SourceBranchField";
import { pickDefaultBranch } from "./model/branchSelect";
import { useBranchList } from "./store/useBranchList";
import { useRepoValidation } from "./store/useRepoValidation";

/**
 * The target of a launch: a repository typed or picked, then the branch it starts from
 * (ADR-0033, ADR-0070, ADR-0117). The two fields are wired as the New Run form wires them,
 * over a daemon in memory.
 */

const NOW = Date.parse("2026-09-18T12:00:00Z");
const ago = (minutes: number) => new Date(NOW - minutes * 60_000).toISOString();
const SHOP = "/home/me/code/shop";

/** `pointed` is the repository the form writes by itself, as when it opens on a Trigger. */
function Launch({ purpose, fixed, refused, open = true, pointed }: { purpose?: "run" | "trigger"; fixed?: string; refused?: string; open?: boolean; pointed?: string }) {
  const [source, setSource] = useState("");
  const list = useBranchList();
  const { load } = list;
  const loadBranches = useCallback(
    async (repo: string) => {
      const answer = await load(repo, fixed);
      if (answer) setSource(pickDefaultBranch(answer.branches, answer.default_source) ?? "");
      return answer?.branches ?? null;
    },
    [load, fixed],
  );
  const repo = useRepoValidation({ open, loadBranches, clearBranches: list.clear });
  const { resetRepo } = repo;
  useEffect(() => {
    if (pointed !== undefined) resetRepo(pointed);
  }, [pointed, resetRepo]);
  return (
    <>
      <RepoCombobox
        value={repo.targetRepo}
        onChange={repo.handleRepoChange}
        recentRepos={[]}
        repoValid={repo.repoValid}
        repoValidating={repo.repoValidating}
        repoError={repo.repoError}
        home="/home/me"
      />
      <output data-testid="target">{`${repo.repoValid} ${repo.validatedRepo}`}</output>
      <SourceBranchField
        purpose={purpose}
        value={source}
        onChange={setSource}
        branches={list.branches}
        defaultSource={list.defaultSource}
        loading={list.loading}
        fetching={list.fetching}
        lastFetchAt={list.lastFetchAt}
        fetchError={list.fetchError}
        onFetch={list.refetch}
        onReread={list.reread}
        onFastForward={list.fastForward}
        fastForwardRefused={refused}
        testIdPrefix="branch"
        ariaLabel="Source branch"
      />
    </>
  );
}

const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));
const typeRepo = async (path: string, ms = 400) => {
  fireEvent.change(screen.getByTestId("target-repo-input"), { target: { value: path } });
  await settle(ms);
};
/** What the form may launch from: the verdict, and the repository it is about. */
const target = () => screen.getByTestId("target").textContent;
const trigger = () => screen.getByTestId("branch-trigger");
const sync = () => screen.getByTestId("branch-sync");
const popover = () => screen.queryByTestId("branch-sync-popover");
/** The source field at a glance: the trigger, then the freshness button and its tone. */
const field = () => [...seen(trigger()), `${sync().title} (${sync().dataset.syncState}, ${sync().dataset.tone})`];
/** The sync popover, whose last line promises the same in every state. */
const card = () => {
  const lines = seen(popover()!);
  expect(lines.pop()).toBe("fetch on open · on repo change · here never merges, rebases or pushes");
  return lines;
};
/** What hovering the field says, line by line. */
const hovered = async () => {
  fireEvent.pointerEnter(trigger());
  fireEvent.pointerMove(trigger());
  await settle(400);
  const lines = [...screen.getByTestId("tooltip-content").children].map((line) => line.textContent);
  fireEvent.pointerLeave(trigger());
  return lines;
};
const press = async (testId: string) => {
  fireEvent.click(screen.getByTestId(testId));
  await settle();
};
const pick = async (name: string) => {
  fireEvent.click(trigger());
  fireEvent.mouseDown(screen.getAllByTestId("branch-option").find((o) => o.dataset.branch === name)!);
  await settle();
};

let daemon: WorkspaceDaemon;
const lists = (list: Partial<BranchList>, fetched: Partial<BranchList> = list) => {
  const whole = (l: Partial<BranchList>) => ({ branches: [], last_fetch_at: ago(5), fetch_error: null, ...l });
  daemon.on("GET /repos/branches", whole(list));
  daemon.on("POST /repos/fetch", whole(fetched));
};
async function launch(props: Parameters<typeof Launch>[0] = {}) {
  render(<Launch {...props} />);
  await typeRepo(SHOP);
}

beforeEach(() => {
  vi.useFakeTimers({ now: NOW });
  daemon = workspaceDaemon();
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});


const TIP = { last_commit_at: ago(3 * 1440), last_commit_subject: "release 1.86" };
const BRANCHES = [
  tracking("main", 0, 3, { ...TIP, head: true }),
  tracking("develop", 0, 0, { last_commit_at: ago(300) }),
  branch("alone"),
  tracking("late", 0, 1),
  tracking("split", 2, 1),
  tracking("wip", 1, 0),
  remoteBranch("origin/topic"),
];

describe("the repository of a launch", () => {
  it("waits for the typing to stop, then reads the branches from the disk, then from the remotes", async () => {
    const fetched = held({ branches: [tracking("main", 0, 3)], last_fetch_at: ago(0), fetch_error: null });
    lists({ branches: [tracking("main", 0, 1)], last_fetch_at: null });
    daemon.on("POST /repos/fetch", fetched.answer);
    const { rerender } = render(<Launch />);
    expect(field()).toEqual(["[<git-branch> Select a branch <chevron-down>]", "No upstream branch (no-upstream, quiet)"]);
    await typeRepo("/home", 399);
    rerender(<Launch open={false} />); // the dialog closes before the question left
    await settle(1000);
    expect(daemon.sent(/./)).toEqual([]);
    rerender(<Launch />);

    await typeRepo("/home", 399);
    await typeRepo(` ${SHOP} `, 399);
    expect(daemon.sent(/./)).toEqual([]);
    await settle(1);
    const query = JSON.stringify({ path: SHOP });
    expect(daemon.sent(/./)).toEqual([`GET /repos/validate ${query}`, `POST /repos/fetch ${query}`, `GET /repos/branches ${query}`]);
    expect([target(), !!screen.queryByTestId("repo-valid")]).toEqual([`true ${SHOP}`, true]);
    expect(field()).toEqual(["[<laptop> main <chevron-down>]", "Fetching all remotes… (fetching, quiet)"]);

    await press("branch-sync");
    expect(card()).toEqual(["<refresh-cw> Fetching all remotes…", "[off <refresh-cw>Fetch again]"]);
    await act(async () => fetched.release());
    await settle();
    expect(field()[1]).toBe("3↓ vs origin/main (gap, gap)");

    // Emptying the field, or typing a URL, forgets everything the path had said.
    for (const nothing of ["", "   "]) {
      await typeRepo(SHOP);
      expect([nothing, target(), daemon.sent(/validate/).length]).toEqual([nothing, `true ${SHOP}`, 1]);
      await typeRepo(nothing);
      expect([nothing, target(), ...field()]).toEqual([nothing, "null null", "[<git-branch> main <chevron-down>]", "No upstream branch (no-upstream, quiet)"]);
      expect(daemon.sent(/validate/)).toEqual([]);
    }
    fireEvent.click(trigger());
    expect(seen(screen.getByTestId("branch-popover")).slice(1)).toEqual(["No branch matches “”.", "0 local · 0 remote · never fetched"]);
    daemon.sent(/./);
    await typeRepo("git@github.com:acme/shop.git", 1000);
    expect(daemon.sent(/./)).toEqual([]);
    expect(screen.queryByTestId("repo-valid")).toBeNull();
  });

  it("says why a repository cannot be launched from, and recovers on the next one", async () => {
    render(<Launch />);
    const marked = () => document.querySelector(".ln-repo [data-invalid]") !== null;
    const verdict = () => [screen.queryByTestId("repo-error")?.textContent ?? null, target()!.startsWith("true"), marked()];
    const answers: [unknown, unknown][] = [
      [{ valid: false, error: "not a git repository" }, ["not a git repository", false, true]],
      [{ valid: false }, ["Not a valid git repository", false, true]],
      [new Refusal(502, "down"), ["Not a valid git repository", false, true]],
      [{ valid: true }, [`${SHOP}4 has no commit yet`, false, true]],
      [() => Promise.reject(new Error("offline")), ["Failed to validate repository", false, true]],
    ];
    for (const [i, [answer, seenVerdict]] of answers.entries()) {
      // The branches of the repository before it do not stay under a refused one.
      daemon.on("GET /repos/validate", { valid: true });
      lists({ branches: BRANCHES });
      await typeRepo(SHOP);
      expect(field()[1]).toBe("3↓ vs origin/main (gap, gap)");
      daemon.on("GET /repos/validate", answer);
      lists({ branches: [] });
      await typeRepo(`${SHOP}${i + 1}`);
      expect([i, verdict(), field()[1]]).toEqual([i, seenVerdict, "No upstream branch (no-upstream, quiet)"]);
    }

    // A list that cannot be read is not an empty repository: the launch stays possible.
    daemon.on("GET /repos/validate", { valid: true });
    daemon.on("GET /repos/branches", refuse("no"));
    daemon.on("POST /repos/fetch", refuse("could not read the remotes"));
    await typeRepo(`${SHOP}6`);
    expect(verdict()).toEqual([null, true, false]);
    await press("branch-sync");
    expect(card()).toEqual([
      "<cloud-off> Gap unknown — fetch failed",
      "No successful fetch on record. Launching is still possible: the run will cut from main as it is on disk.",
      "could not read the remotes",
      "[<refresh-cw>Fetch again]",
    ]);
  });

  it("keeps to the repository in the field: what arrives late about another one is dropped", async () => {
    const slow = held({ valid: false, error: "late refusal" });
    const old = held({ branches: [], last_fetch_at: null, fetch_error: null });
    const answer = (late: () => Promise<unknown>, now: unknown) => (sent: { query: Record<string, string> }) =>
      sent.query.path === "/old" ? late() : now;
    const mine = { branches: [tracking("mine", 0, 0)], last_fetch_at: ago(1), fetch_error: null };
    daemon.on("GET /repos/branches", answer(old.answer, mine));
    daemon.on("POST /repos/fetch", answer(old.answer, mine));
    render(<Launch />);
    await typeRepo("/old");
    await typeRepo("/new", 0);
    await act(async () => old.release());
    await settle();
    expect(screen.queryByTestId("repo-error")).toBeNull(); // the empty list is the one of /old
    await settle(400);
    const settled = ["[<laptop> mine <chevron-down>]", "Up to date with origin/mine (level, ok)"];
    expect(field()).toEqual(settled);
    expect(screen.getByTestId("repo-valid")).toBeInTheDocument();

    daemon.on("GET /repos/validate", answer(slow.answer, { valid: true }));
    await typeRepo("/old");
    expect(screen.getByRole("img", { name: "Validating" })).toBeInTheDocument();
    await typeRepo("/new", 0);
    expect(screen.queryByRole("img", { name: "Validating" })).toBeNull();
    await settle(400);
    await act(async () => slow.release());
    await settle();
    expect(screen.queryByTestId("repo-error")).toBeNull();
    expect(field()).toEqual(settled);

    const emptied = held({ valid: true });
    daemon.on("GET /repos/validate", emptied.answer);
    await typeRepo("/old");
    await typeRepo("", 0);
    expect(screen.queryByRole("img", { name: "Validating" })).toBeNull();
    await act(async () => emptied.release());
    await settle();
    expect([target(), screen.queryByTestId("repo-valid")]).toEqual(["null null", null]);

    // The next repository does not offer these branches while its own load; leaving it, nothing loads.
    const next = held(mine);
    daemon.on("GET /repos/validate", { valid: true });
    daemon.on("GET /repos/branches", next.answer);
    daemon.on("POST /repos/fetch", next.answer);
    await typeRepo("/next");
    expect([target(), field()[0]]).toEqual(["true /next", "[off <git-branch> mine <chevron-down>]"]);
    await typeRepo("");
    expect(field()[0]).toBe("[<git-branch> mine <chevron-down>]");
  });

  it("forgets the verdict when the form itself writes another repository, until that one answers", async () => {
    const verdict = () => [target(), screen.queryByTestId("repo-valid") !== null, screen.queryByTestId("repo-error")?.textContent ?? null];
    const none = ["null null", false, null];
    lists({ branches: [tracking("main", 0, 0)] });
    const { rerender } = render(<Launch />);
    await typeRepo(SHOP);
    expect(verdict()).toEqual([`true ${SHOP}`, true, null]);
    await typeRepo("/next", 399); // typed, another path leaves the verdict on the last one until it is asked
    expect(verdict()).toEqual([`true ${SHOP}`, true, null]);
    await settle(1);
    expect(verdict()).toEqual(["true /next", true, null]);
    rerender(<Launch pointed="" />); // a Trigger that has no repository
    expect(verdict()).toEqual(none);

    daemon.on("GET /repos/validate", { valid: false, error: "not a git repository" });
    await typeRepo("/gone");
    expect(verdict()).toEqual(["false null", false, "not a git repository"]);
    daemon.on("GET /repos/validate", { valid: true });
    rerender(<Launch pointed={SHOP} />);
    expect(verdict()).toEqual(none);
    await settle(400);
    expect(verdict()).toEqual([`true ${SHOP}`, true, null]);

    // An answer still on its way is about the repository just left.
    const slow = held({ valid: true });
    daemon.on("GET /repos/validate", slow.answer);
    await typeRepo("/slow");
    rerender(<Launch pointed="" />);
    await act(async () => slow.release());
    await settle();
    expect(verdict()).toEqual(none);
  });

  it("shows the first of the two lists to land, then the one of the remotes, whatever fails", async () => {
    const list = (behind: number) => ({ branches: [tracking("main", 0, behind)], last_fetch_at: ago(1), fetch_error: null });
    const [disk, remotes, down] = [list(1), list(2), refuse("no network")];
    const waiting = "[off <git-branch> Loading branches… <chevron-down>]";
    const none = "[<git-branch> Select a branch <chevron-down>]";
    const main = "[<laptop> main <chevron-down>]";
    const fetching = "Fetching all remotes… (fetching, quiet)";
    const unknown = "Gap unknown — the last fetch failed (unknown, unknown)";
    // [disk, remotes, who answers first] -> the field after one answer, then after both.
    const cases: [unknown, unknown, "disk" | "remotes", string[], string[]][] = [
      [disk, remotes, "disk", [main, fetching], [main, "2↓ vs origin/main (gap, gap)"]],
      [disk, remotes, "remotes", [main, "2↓ vs origin/main (gap, gap)"], [main, "2↓ vs origin/main (gap, gap)"]],
      [down, remotes, "disk", [waiting, fetching], [main, "2↓ vs origin/main (gap, gap)"]],
      [down, remotes, "remotes", [main, "2↓ vs origin/main (gap, gap)"], [main, "2↓ vs origin/main (gap, gap)"]],
      [disk, down, "remotes", [waiting, unknown], [main, unknown]],
      [down, down, "disk", [waiting, fetching], [none, unknown]],
    ];
    const got: string[][][] = [];
    for (const [i, [onDisk, onRemotes, first]] of cases.entries()) {
      const answers = { disk: held(onDisk), remotes: held(onRemotes) };
      daemon.on("GET /repos/branches", answers.disk.answer);
      daemon.on("POST /repos/fetch", answers.remotes.answer);
      const { unmount } = render(<Launch />);
      await typeRepo(`/repo${i}`);
      expect(target()).toBe(`true /repo${i}`); // the launch waits for neither
      const steps: string[][] = [];
      for (const who of [first, first === "disk" ? "remotes" : "disk"] as const) {
        await act(async () => answers[who].release());
        await settle();
        steps.push(field());
      }
      got.push(steps);
      expect(target()).toBe(`true /repo${i}`);
      unmount();
    }
    expect(got).toEqual(cases.map(([, , , one, both]) => [one, both]));
  });
});

describe("the source branch", () => {
  it("offers the branches by group, dated, and picks one from the keyboard or the mouse", async () => {
    lists({ branches: BRANCHES });
    await launch();
    expect(fireEvent.keyDown(trigger(), { key: "ArrowDown" })).toBe(false); // the page does not scroll
    const list = () => seen(screen.getByTestId("branch-popover"));
    expect(list()).toEqual([
      "<search> {Filter branches: (Filter branches…)} ↑↓ · ⏎ · esc",
      "<laptop>Local6 · cut as they are",
      "[on <laptop> main release 1.86 3↓ Tue]",
      "[<laptop> develop <check: up to date> 5h]",
      "[<laptop> alone]",
      "[<laptop> late 1↓]",
      "[<laptop> split 2↑ 1↓]",
      "[<laptop> wip 1↑]",
      "<cloud>Remote1",
      "[<cloud> origin/topic]",
      "6 local · 1 remote · fetched 5 min ago",
    ]);
    const search = screen.getByTestId("branch-search");
    expect(search).toHaveFocus();
    const cursor = () => screen.getAllByTestId("branch-option").filter((o) => o.dataset.cursor).map((o) => o.dataset.branch);
    const keys = (...names: string[]) => names.forEach((key) => fireEvent.keyDown(search, { key }));
    const walk = [cursor()];
    for (const step of [["ArrowUp"], ["ArrowDown"], Array(9).fill("ArrowDown"), ["ArrowUp"]]) {
      keys(...step);
      walk.push(cursor());
    }
    expect(walk).toEqual([["main"], ["main"], ["develop"], ["origin/topic"], ["wip"]]);

    fireEvent.change(search, { target: { value: "L" } });
    expect(list().slice(1)).toEqual([
      "<laptop>Local4 · cut as they are",
      "[<laptop> deve l op <check: up to date> 5h]",
      "[<laptop> a l one]",
      "[<laptop> l ate 1↓]",
      "[<laptop> sp l it 2↑ 1↓]",
      "6 local · 1 remote · fetched 5 min ago",
    ]);
    expect(cursor()).toEqual(["develop"]);
    fireEvent.mouseEnter(screen.getAllByTestId("branch-option")[3]);
    expect(cursor()).toEqual(["split"]);
    fireEvent.change(search, { target: { value: "nope" } });
    expect(list()).toContain("No branch matches “nope”.");
    keys("Enter");
    expect(trigger()).toHaveTextContent("main");
    fireEvent.change(search, { target: { value: "topic" } });
    keys("Enter");
    expect(field()).toEqual(["[<cloud> origin/topic <chevron-down>]", "Remote ref — as of the last fetch (remote, ok)"]);
    expect(trigger()).toHaveFocus();

    // It opens again on the branch held, and lets go without choosing.
    fireEvent.click(trigger());
    expect([cursor(), trigger().getAttribute("aria-expanded")]).toEqual([["origin/topic"], "true"]);
    fireEvent.click(trigger());
    expect([screen.queryByTestId("branch-popover"), trigger().getAttribute("aria-expanded")]).toEqual([null, "false"]);
  });

  it("closes on Escape, on a click outside and when the window loses the focus, one popover at a time", async () => {
    lists({ branches: BRANCHES });
    const outside = vi.fn();
    document.addEventListener("keydown", outside);
    await launch();
    const open = () => [!!screen.queryByTestId("branch-popover"), !!popover()];
    fireEvent.click(trigger());
    await press("branch-sync");
    expect(open()).toEqual([false, true]);
    expect(sync().parentElement).not.toContainElement(popover()); // a layer of its own: no window clips it
    fireEvent.click(trigger());
    fireEvent.click(trigger());
    const ways: (() => unknown)[] = [
      () => fireEvent.keyDown(document.body, { key: "Escape" }),
      () => fireEvent.mouseDown(document.body),
      () => fireEvent.blur(window),
    ];
    for (const close of ways) {
      await press("branch-sync");
      fireEvent.mouseDown(popover()!);
      fireEvent.keyDown(document.body, { key: "a" });
      expect(open()).toEqual([false, true]);
      fireEvent.click(trigger());
      expect(open()).toEqual([true, false]);
      fireEvent.keyDown(screen.getByTestId("branch-search"), { key: "ArrowDown" });
      close();
      expect([...open(), seen(trigger()).join()]).toEqual([false, false, "[<laptop> main Tue <chevron-down>]"]); // the row under the cursor is not taken
      await press("branch-sync");
      close();
      expect(open()).toEqual([false, false]);
    }
    expect(outside.mock.calls.map(([e]) => (e as KeyboardEvent).key)).not.toContain("Escape");
    document.removeEventListener("keydown", outside);
  });

  it("states the gap of each branch in words, and what can be done about it", async () => {
    lists({ branches: BRANCHES });
    await launch();
    const cards: Record<string, string[]> = {};
    const buttons: string[] = [];
    for (const { name } of BRANCHES) {
      if (name !== "main") await pick(name);
      await press("branch-sync");
      cards[name] = [field()[1], ...card()];
      buttons.push(seen(sync()).join());
      await press("branch-sync");
      expect(popover()).toBeNull();
    }
    expect(screen.queryByTestId("branch-local-warning-slot")).toBeNull(); // only a Trigger keeps room for one
    expect(buttons).toEqual([
      "[<refresh-cw> 3↓]",
      "[<check> Up to date with origin/develop]",
      "[<laptop> No upstream branch]",
      "[<refresh-cw> 1↓]",
      "[<refresh-cw> 2↑ 1↓]",
      "[<refresh-cw> 1↑]",
      "[<cloud> Remote ref — as of the last fetch]",
    ]);
    const again = "[<refresh-cw>Fetch again]";
    const pulled = (name: string) =>
      `Fetched 5 min ago. Never pulled into your checkout: launch from the upstream ref to start from the fresh commits, or keep ${name} as is.`;
    const moves = (name: string) => `Fetched 5 min ago. Fast-forward moves ${name} onto origin/${name} — no merge, no rebase, no push.`;
    expect(cards).toEqual({
      main: [
        "3↓ vs origin/main (gap, gap)",
        "<triangle-alert> main is 3 commits behind origin/main",
        `${moves("main")} Or launch from the upstream ref and leave it alone.`,
        `[<chevrons-right>Fast-forward main] [<cloud>Launch from origin/main] ${again}`,
      ],
      develop: ["Up to date with origin/develop (level, ok)", "<check> Up to date with origin/develop", "Fetched 5 min ago.", again],
      wip: [
        "1↑ vs origin/wip (gap, gap)",
        "<triangle-alert> wip is 1 commit ahead of origin/wip",
        pulled("wip"),
        `[<cloud>Launch from origin/wip] ${again}`,
      ],
      split: [
        "2↑ 1↓ vs origin/split (gap, gap)",
        "<git-branch> split has diverged from origin/split — 2 ahead, 1 behind",
        "A fast-forward would drop your local commits, so none is offered. Launch from the upstream ref, or reconcile in your terminal and fetch again.",
        `[<cloud>Launch from origin/split] ${again}`,
      ],
      alone: [
        "No upstream branch (no-upstream, quiet)",
        "<laptop> No upstream branch",
        "alone tracks nothing, so there is no gap to measure. Fetched 5 min ago.",
        again,
      ],
      late: [
        "1↓ vs origin/late (gap, gap)",
        "<triangle-alert> late is 1 commit behind origin/late",
        `${moves("late")} late isn't checked out: only the ref moves, none of your files change.`,
        `[<chevrons-right>Fast-forward late] [<cloud>Launch from origin/late] ${again}`,
      ],
      "origin/topic": ["Remote ref — as of the last fetch (remote, ok)", "<cloud> Remote ref — as of last fetch", "Fetched 5 min ago.", again],
    });
  });

  it("fetches again on demand, and says when a fetch failed or has nothing to reach", async () => {
    lists({ branches: BRANCHES });
    await launch();
    daemon.sent(/./);
    // Opening reads the disk again; the button asks the remotes, and closing asks nothing.
    lists({ branches: [tracking("main", 0, 4)], last_fetch_at: ago(6) });
    const reread = [`GET /repos/branches {"path":"${SHOP}"}`];
    await press("branch-sync");
    expect([daemon.sent(/./), field()[1]]).toEqual([reread, "4↓ vs origin/main (gap, gap)"]);
    await press("branch-sync");
    expect(daemon.sent(/./)).toEqual([]);
    await press("branch-sync");
    expect(daemon.sent(/./)).toEqual(reread);
    lists({}, { branches: BRANCHES, fetch_error: { kind: "failed", message: "Permission denied (publickey)" } });
    await press("branch-sync-fetch");
    expect(daemon.sent(/./)).toEqual([`POST /repos/fetch {"path":"${SHOP}"}`]);
    expect([...field(), ...card()]).toEqual([
      "[<laptop> main Tue <chevron-down>]",
      "Gap unknown — the last fetch failed (unknown, unknown)",
      "<cloud-off> Gap unknown — fetch failed",
      "Last successful fetch 5 min ago. Launching is still possible: the run will cut from main as it is on disk.",
      "Permission denied (publickey)",
      "[<refresh-cw>Fetch again] [<cloud>Launch from origin/main]",
    ]);
    expect(seen(sync())).toEqual(["[<cloud-off> Gap unknown — the last fetch failed]"]);
    fireEvent.click(trigger());
    expect(seen(screen.getByTestId("branch-popover")).at(-1)).toBe("6 local · 1 remote · fetched — failed");

    lists({}, { branches: BRANCHES, last_fetch_at: null, fetch_error: { kind: "no_remote", message: "no remote" } });
    await press("branch-sync");
    await press("branch-sync-fetch");
    expect([field()[1], ...card()]).toEqual([
      "No remote: nothing to fetch (no-upstream, quiet)",
      "<laptop> No upstream branch",
      "This repository has no remote: nothing to fetch, no gap to measure.",
    ]);
  });

  it("launches from the upstream ref on the shortcut, which the field reads as a remote branch", async () => {
    lists({ branches: [tracking("main", 1, 1)] }); // the list may leave the upstream out
    await launch();
    await press("branch-sync");
    expect(card()[1]).toContain("A fast-forward would drop your local commit, so none is offered.");
    await press("branch-sync-switch");
    expect([...field(), popover()]).toEqual(["[<cloud> origin/main <chevron-down>]", "Remote ref — as of the last fetch (remote, ok)", null]);
  });

  it("warns a Trigger off a local branch, since the fetch before each fire does not move it", async () => {
    lists({ branches: BRANCHES });
    await launch({ purpose: "trigger" });
    const base = "Local branch — each fire cuts from its local state, which the pre-fire fetch does not move.";
    const warning = () => screen.queryByTestId("branch-local-warning")?.title;
    expect(warning()).toBe(`${base} Prefer origin/main.`);
    await pick("alone");
    expect(warning()).toBe(base);
    await pick("origin/topic");
    expect(warning()).toBeUndefined();
    expect(screen.getByTestId("branch-local-warning-slot")).toBeInTheDocument();
    await press("branch-sync");
    expect(card()[1]).toBe(
      "Fetched 5 min ago. Fetched before the cut on each fire. A failed fetch still fires: the Run cuts from the last known state and records the reason.",
    );
  });

  it("marks the default source: the remote's, the one the Project fixes, or the local HEAD", async () => {
    const source = { name: "origin/main", kind: "remote" as const, local: "main", ahead_of_local: 3, ...TIP };
    const fetched = held({ branches: BRANCHES, last_fetch_at: ago(5), fetch_error: null, default_source: source });
    lists({ branches: BRANCHES, default_source: source });
    daemon.on("POST /repos/fetch", fetched.answer);
    const { unmount } = render(<Launch />);
    await typeRepo(SHOP);
    expect(field()[0]).toBe("[<globe> origin/main <loader-circle>Fetching origin… <chevron-down>]");
    await act(async () => fetched.release());
    await settle();
    expect(field()).toEqual(["[<globe> origin/main default <chevron-down>]", "Remote ref — as of the last fetch (remote, ok)"]);
    expect(trigger().dataset.default).toBe("remote");
    expect(await hovered()).toEqual(["origin/main · default branch of the remote (origin/HEAD)", "Fetched 5 min ago · 3 commits ahead of your local main"]);
    fireEvent.click(trigger());
    const head = () => seen(screen.getByTestId("branch-popover")).slice(1, 4);
    expect(head()).toEqual(["<globe>Default1 · remote default", "[on <cloud> origin/main release 1.86 Tue]", "<laptop>Local6 · cut as they are"]);
    fireEvent.click(trigger());
    const picked: unknown[] = [];
    for (const name of ["develop", "origin/main"]) {
      await pick(name);
      picked.push([field()[0], trigger().dataset.default]);
    }
    expect(picked).toEqual([["[<laptop> develop 5h <chevron-down>]", undefined], ["[<globe> origin/main default <chevron-down>]", "remote"]]);
    unmount();

    lists({ branches: BRANCHES, default_source: { ...source, name: "origin/develop", kind: "fixed" } });
    daemon.sent(/./);
    const second = render(<Launch fixed="develop" />);
    await typeRepo(SHOP);
    expect(daemon.sent(/fetch|branches/)).toEqual([
      `POST /repos/fetch {"path":"${SHOP}","fixed":"develop"}`,
      `GET /repos/branches {"path":"${SHOP}","fixed":"develop"}`,
    ]);
    expect((await hovered())[0]).toBe("origin/develop · source branch fixed for this repository in the Project");
    fireEvent.click(trigger());
    expect(head()[0]).toBe("<globe>Default1 · fixed in the Project");
    second.unmount();

    lists({ branches: [branch("main", { ...TIP, head: true }), branch("dev")], default_source: { ...source, name: "main", kind: "local_head", local: null } });
    render(<Launch />);
    await typeRepo(SHOP);
    expect(field()).toEqual(["[<hard-drive> main local <chevron-down>]", "No upstream branch (no-upstream, quiet)"]);
    expect(await hovered()).toEqual(["main · no remote: the Run starts from the local HEAD of main"]);
    fireEvent.click(trigger());
    expect(seen(screen.getByTestId("branch-popover")).slice(1)).toEqual([
      "<hard-drive>Default1 · no remote: local HEAD",
      "[on <laptop> main release 1.86 Tue]",
      "<laptop>Local1 · cut as they are",
      "[<laptop> dev]",
      "1 local · 0 remote · fetched 5 min ago",
    ]);
  });
});

describe("the fast-forward of the source branch", () => {
  const moved = { branch: "main", upstream: "origin/main", from: "aaa1111", to: "bbb2222", commits: 3, subject: "release 1.87" };
  const after = { branches: [tracking("main", 0, 0), ...BRANCHES.slice(1)], last_fetch_at: ago(5), fetch_error: null };
  const start = async (props?: Parameters<typeof Launch>[0]) => {
    lists({ branches: BRANCHES });
    await launch(props);
    await press("branch-sync");
    daemon.sent(/./);
  };

  it("moves the branch when asked, once, and says what moved", async () => {
    await start();
    const done = held({ fast_forward: { ...moved, moved_checkout: SHOP }, ...after });
    daemon.on("POST /repos/fast-forward", done.answer);
    await press("branch-sync-ff");
    fireEvent.click(screen.getByTestId("branch-sync-ff"));
    expect([field()[1], ...card()]).toEqual([
      "Fast-forwarding main… (fast-forwarding, ok)",
      "<refresh-cw> Fast-forwarding main…",
      "Checking the checkout is clean, then moving the ref.",
      "[off <chevrons-right>Fast-forwarding…] [off <cloud>Launch from origin/main]",
    ]);
    await act(async () => done.release());
    await settle();
    expect(daemon.sent(/./)).toEqual([`POST /repos/fast-forward {"path":"${SHOP}"} {"branch":"main"}`]);
    expect([field()[1], ...card()]).toEqual([
      "Up to date with origin/main (level, ok)",
      "<check> main fast-forwarded to origin/main",
      "3 commits. Your checkout at …/code/shop now sits on the new tip.",
      "aaa1111 → bbb2222 · release 1.87",
      "[<refresh-cw>Fetch again]",
    ]);
    // Asking the question again, or closing the popover, retires the answer.
    lists(after);
    await press("branch-sync-fetch");
    expect(card()[0]).toBe("<check> Up to date with origin/main");

    await press("branch-sync");
    await pick("late");
    await press("branch-sync");
    daemon.on("POST /repos/fast-forward", { fast_forward: { ...moved, branch: "late", commits: 1, subject: undefined }, ...after });
    await press("branch-sync-ff");
    expect(card().slice(1, 3)).toEqual(["1 commit. No file changed: the branch was checked out nowhere, so only the ref moved.", "aaa1111 → bbb2222"]);
    await press("branch-sync");
    await press("branch-sync");
    expect(card()[0]).toBe("<triangle-alert> late is 1 commit behind origin/late");

    // Its answer comes after the field left the repository: it changes nothing there.
    const late = held({ fast_forward: { ...moved, branch: "late" }, ...after, branches: [branch("elsewhere")] });
    daemon.on("POST /repos/fast-forward", late.answer);
    await press("branch-sync-ff");
    lists({ branches: [tracking("mine", 0, 2)] });
    await typeRepo("/other");
    await act(async () => late.release());
    await settle();
    expect(field()).toEqual(["[<laptop> mine <chevron-down>]", "2↓ vs origin/mine (gap, gap)"]);

    // The form moves to another branch under the open popover: the answer was about the last one.
    daemon.on("POST /repos/fast-forward", { fast_forward: { ...moved, branch: "mine", upstream: "origin/mine" }, ...after, branches: [tracking("mine", 0, 0)] });
    await press("branch-sync-ff");
    expect(card()[0]).toBe("<check> mine fast-forwarded to origin/mine");
    lists({ branches: [tracking("main", 0, 3)] });
    await typeRepo(SHOP);
    expect(card()[0]).toBe("<triangle-alert> main is 3 commits behind origin/main");
  });

  it("says why nothing moved, for each refusal of the daemon", async () => {
    await start();
    const cards: Record<string, string[]> = {};
    const refusals = [
      { reason: "dirty_tree", message: "dirty", checkout: SHOP, dirty_files: [" M a.rs", " M b.rs"], dirty_count: 7 },
      { reason: "dirty_tree", message: "dirty", checkout: "/w", dirty_files: [" M c.rs"], dirty_count: 1 },
      { reason: "checked_out_elsewhere", message: "held", checkout: "/w/other/tree" },
      { reason: "diverged", message: "2 commits would be dropped" },
      { reason: "later_reason", message: "a word of git" },
      { reason: "up_to_date", message: "nothing to do" },
    ];
    for (const refusal of refusals) {
      // An older daemon refuses without the list: the one on screen stays.
      const list = refusal.reason === "later_reason" ? {} : { branches: BRANCHES, last_fetch_at: ago(4) };
      daemon.on("POST /repos/fast-forward", new Refusal(409, { refusal, ...list }));
      await press(screen.queryByTestId("branch-sync-ff") ? "branch-sync-ff" : "branch-sync-ff-retry");
      cards[refusal.checkout === "/w" ? "one_file" : refusal.reason] = card();
      if (refusal.reason !== "dirty_tree" || refusal.checkout === "/w") {
        await press("branch-sync");
        await press("branch-sync");
      }
    }
    const buttons = "[<cloud>Launch from origin/main] [<refresh-cw>Fetch again]";
    expect(cards).toEqual({
      dirty_tree: [
        "<octagon-x> Can't fast-forward — working tree not clean dirty_tree",
        "main is checked out at …/code/shop and 7 tracked files are modified, left untouched. Commit or stash, then try again — or launch from origin/main.",
        "M a.rs",
        "M b.rs",
        "[<cloud>Launch from origin/main] [<chevrons-right>Try again] [<refresh-cw>Fetch again]",
      ],
      one_file: [
      "<octagon-x> Can't fast-forward — working tree not clean dirty_tree",
      "main is checked out at /w and 1 tracked file is modified, left untouched. Commit or stash, then try again — or launch from origin/main.",
      "M c.rs",
      "[<cloud>Launch from origin/main] [<chevrons-right>Try again] [<refresh-cw>Fetch again]",
    ],
      checked_out_elsewhere: [
        "<octagon-x> Can't fast-forward — checked out in another worktree checked_out_elsewhere",
        "main is checked out at …/other/tree. Only a branch in the repository you launch from is fast-forwarded. Launch from origin/main instead.",
        buttons,
      ],
      diverged: [
        "<octagon-x> Can't fast-forward — the branch has diverged diverged",
        "main has commits origin/main does not, so a fast-forward would drop them, and the daemon never merges or rebases. Reconcile in your terminal, or launch from origin/main and leave main exactly as it is.",
        "2 commits would be dropped",
        buttons,
      ],
      later_reason: [
        "<octagon-x> Can't fast-forward — the daemon refused later_reason",
        "Nothing moved: main is exactly as it was. The daemon's reason is below.",
        "a word of git",
        buttons,
      ],
      // Benign: the list was a beat old, and the fresh one is the answer.
      up_to_date: [
        "<triangle-alert> main is 3 commits behind origin/main",
        "Fetched 4 min ago. Fast-forward moves main onto origin/main — no merge, no rebase, no push. Or launch from the upstream ref and leave it alone.",
        "[<chevrons-right>Fast-forward main] [<cloud>Launch from origin/main] [<refresh-cw>Fetch again]",
      ],
    });
  });

  it("tells a daemon that does not answer, or answers nonsense, from a refusal", async () => {
    await start();
    const reasons: (string | null)[] = [];
    for (const answer of [() => Promise.reject(new Error("offline")), refuse("the clone is locked", 423), new Refusal(500, {})]) {
      daemon.on("POST /repos/fast-forward", answer);
      await press("branch-sync-ff");
      reasons.push(screen.getByTestId("branch-sync-ff-error").textContent);
      expect(card().filter((l) => l !== reasons.at(-1))).toEqual([
        "<cloud-off> The fast-forward could not be sent",
        "Nothing moved: main is exactly as it was. Launching is unaffected.",
        "[<cloud>Launch from origin/main] [<refresh-cw>Fetch again]",
      ]);
      await press("branch-sync");
      await press("branch-sync");
    }
    expect(reasons).toEqual([
      "Fast-forwarding branch failed: could not reach localhost:3000 (offline).",
      "the clone is locked",
      "fast-forward refused: 500",
    ]);
  });

  it("greys the gesture for who may not write in the repository, and says why", async () => {
    await start({ refused: "You can't write in shop." });
    const button = screen.getByTestId("branch-sync-ff");
    expect(button).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(button);
    expect(daemon.sent(/./)).toEqual([]);
    fireEvent.pointerEnter(button);
    fireEvent.mouseEnter(button);
    fireEvent.focus(button);
    await settle(1000);
    expect(document.body).toHaveTextContent("You can't write in shop.");
  });
});
