import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import type { StructuredDiff } from "../../shared/generated/StructuredDiff";

vi.mock("../api/diff", () => ({ fetchRunStructuredDiff: vi.fn() }));
vi.mock("../api/comments", () => ({ fetchReviewComments: vi.fn() }));

import { fetchReviewComments } from "../api/comments";
import { fetchRunStructuredDiff } from "../api/diff";
import { useReviewDiff } from "./useReviewDiff";

const mockedDiff = vi.mocked(fetchRunStructuredDiff);
const mockedMap = vi.mocked(fetchReviewComments);

const FORK_TIP = { from: "fork", to: "tip" };
const RUN = { run_id: "r1", status: "running", nodes: {}, review_comments: [{ id: "rc-001" }] } as unknown as RunState;
const named = (to_sha: string) => ({ to_sha, files: [] }) as unknown as StructuredDiff;

/** Each diff request waits for the test to answer it, in the order they left. */
let answers: { ok: (sha: string) => Promise<void>; fail: (message: string) => Promise<void> }[] = [];

beforeEach(() => {
  vi.clearAllMocks();
  answers = [];
  mockedMap.mockResolvedValue({ comments: [] });
  mockedDiff.mockImplementation(
    () =>
      new Promise((resolve, reject) => {
        answers.push({
          ok: (sha) => act(async () => resolve(named(sha))),
          fail: (message) => act(async () => reject(new Error(message))),
        });
      }),
  );
});

async function mount() {
  const onReloadFailed = vi.fn();
  const refs = { runRef: { current: RUN }, sigAtLoad: { current: null } };
  const view = renderHook(
    (p: { pair: { from: string; to: string }; reloadTick: number }) =>
      useReviewDiff({ runId: "r1", run: RUN, ...refs, defaults: FORK_TIP, refsSettled: true, onReloadFailed, ...p }),
    { initialProps: { pair: FORK_TIP, reloadTick: 0 } },
  );
  await answers[0].ok("one");
  const sha = () => {
    const { shown } = view.result.current;
    return shown.kind === "ready" ? shown.diff.to_sha : shown.kind;
  };
  return { ...view, sha, onReloadFailed };
}

describe("useReviewDiff: a reload keeps the diff on screen", () => {
  it("shows the old diff until the new one is in; another pair shows none", async () => {
    const { result, rerender, sha } = await mount();
    expect([sha(), result.current.reloading]).toEqual(["one", false]);

    rerender({ pair: FORK_TIP, reloadTick: 1 });
    expect([sha(), result.current.reloading]).toEqual(["one", true]);
    await answers[1].ok("two");
    expect([sha(), result.current.reloading]).toEqual(["two", false]);

    rerender({ pair: { from: "fork", to: "live:x" }, reloadTick: 1 });
    expect([sha(), result.current.reloading]).toEqual(["none", false]);
  });

  it("keeps the old diff when the reload fails, says why, and still offers Reload", async () => {
    const { result, rerender, sha, onReloadFailed } = await mount();
    act(() => result.current.setTipMoved(true));
    rerender({ pair: FORK_TIP, reloadTick: 1 });
    await answers[1].fail("daemon is busy");
    expect([sha(), result.current.reloading, result.current.tipMoved]).toEqual(["one", false, true]);
    expect(onReloadFailed).toHaveBeenCalledExactlyOnceWith("daemon is busy");

    rerender({ pair: FORK_TIP, reloadTick: 2 });
    expect(result.current.reloading).toBe(true);
    await answers[2].ok("three");
    expect([sha(), result.current.reloading, result.current.tipMoved]).toEqual(["three", false, false]);
  });

  it("shows the error of a first load, not a toast", async () => {
    const { rerender, sha, onReloadFailed } = await mount();
    rerender({ pair: { from: "fork", to: "live:x" }, reloadTick: 0 });
    await answers[1].fail("no such ref");
    expect(sha()).toBe("error");
    expect(onReloadFailed).not.toHaveBeenCalled();
  });

  it("maps the comments onto the diff on screen, not onto the one still loading", async () => {
    const { rerender } = await mount();
    await waitFor(() => expect(mockedMap).toHaveBeenCalledTimes(1));
    rerender({ pair: FORK_TIP, reloadTick: 1 });
    await act(async () => {});
    expect(mockedMap).toHaveBeenCalledTimes(1);
    await answers[1].ok("two");
    expect(mockedMap).toHaveBeenCalledTimes(2);
  });
});

describe("useReviewDiff: the comments follow the diff on screen (CORE-695)", () => {
  type Mapped = { id: string; outdated?: boolean; mapped_line?: number };
  const runWith = (...comments: { id: string; replies?: unknown[] }[]) =>
    ({ ...RUN, review_comments: comments }) as unknown as RunState;
  const REPLY = { author: "manager", text: "Done.", at: "2026-09-09T00:40:00Z" };
  /** `rc-001` as written, on the line 5 of the pair. */
  const written = { id: "rc-001", path: "a.ts", side: "new", line: 5, from_ref: "fork", to_ref: "tip" };

  /** Each comments read waits for the test to answer it, in the order they left. */
  let reads: { ok: (to_sha: string, ...comments: Mapped[]) => Promise<void>; fail: () => Promise<void> }[] = [];
  beforeEach(() => {
    reads = [];
    mockedMap.mockImplementation(
      () =>
        new Promise((resolve, reject) => {
          reads.push({
            ok: (to_sha, ...comments) =>
              act(async () => resolve({ to_sha, comments: comments.map((c) => ({ ...written, ...c })) } as never)),
            fail: () => act(async () => reject(new Error("daemon is busy"))),
          });
        }),
    );
  });

  async function open(first: RunState) {
    const runRef = { current: first };
    const sigAtLoad = { current: null };
    const onReloadFailed = vi.fn();
    const view = renderHook(
      (p: { run: RunState; reloadTick: number; pair: { from: string; to: string } }) =>
        useReviewDiff({ runId: "r1", runRef, sigAtLoad, defaults: FORK_TIP, refsSettled: true, onReloadFailed, ...p }),
      { initialProps: { run: first, reloadTick: 0, pair: FORK_TIP } },
    );
    view.result.current.pathOrderRef.current = ["a.ts"];
    let props = { run: first, reloadTick: 0, pair: FORK_TIP };
    const set = (next: Partial<typeof props>) => {
      props = { ...props, ...next };
      runRef.current = props.run;
      view.rerender(props);
    };
    await answers[0].ok("one");
    /** Where the mapping places `rc-001`: a line, `outdated`, or `written` without one. */
    const place = (id = "rc-001") => {
      const m = view.result.current.activeMappings?.get(id);
      return m ? (m.outdated ? "outdated" : m.mapped_line) : "written";
    };
    return { result: view.result, set, place };
  }

  it("reads the comments again when a reply arrives, and keeps their place meanwhile", async () => {
    const { set, place } = await open(runWith({ id: "rc-001" }));
    await reads[0].ok("one", { id: "rc-001", outdated: false, mapped_line: 7 });
    expect([reads.length, place()]).toEqual([1, 7]);

    // The Run read again without a word more in the conversation: nothing to ask.
    set({ run: runWith({ id: "rc-001" }) });
    expect(reads).toHaveLength(1);

    set({ run: runWith({ id: "rc-001", replies: [REPLY] }) });
    expect([reads.length, place()]).toEqual([2, 7]);
    await reads[1].fail();
    expect(place()).toBe(7);
  });

  it("an answer ahead of the diff offers Reload and moves nothing; the reload applies it", async () => {
    const { result, set, place } = await open(runWith({ id: "rc-001" }));
    await reads[0].ok("one", { id: "rc-001", outdated: false, mapped_line: 5 });
    expect(result.current.tipMoved).toBe(false);

    set({ run: runWith({ id: "rc-001" }, { id: "rc-002" }) });
    await reads[1].ok("two", { id: "rc-001", outdated: true }, { id: "rc-002", outdated: false, mapped_line: 5 });
    expect([place(), place("rc-002"), result.current.tipMoved, result.current.remapNote]).toEqual([5, "written", true, null]);

    set({ reloadTick: 1 });
    await answers[1].ok("two");
    expect(result.current.tipMoved).toBe(false);
    await reads[2].ok("two", { id: "rc-001", outdated: true }, { id: "rc-002", outdated: false, mapped_line: 5 });
    expect([place(), place("rc-002"), result.current.tipMoved, result.current.remapNote]).toEqual(["outdated", 5, false, "1 outdated"]);
  });

  it("nothing held yet: a comment older than the diff takes the answer and stays there, one sent since keeps its line", async () => {
    const { result, set, place } = await open(runWith({ id: "rc-001" }));
    // Sent before the first answer: that read is dropped, the next one covers both.
    set({ run: runWith({ id: "rc-001" }, { id: "rc-002" }) });
    await reads[1].ok("two", { id: "rc-001", outdated: true }, { id: "rc-002", outdated: true });
    expect([place(), place("rc-002"), result.current.tipMoved]).toEqual(["outdated", "written", true]);

    set({ run: runWith({ id: "rc-001", replies: [REPLY] }, { id: "rc-002" }) });
    await reads[2].ok("three", { id: "rc-001", outdated: false, mapped_line: 3 }, { id: "rc-002", outdated: true });
    expect([place(), place("rc-002")]).toEqual(["outdated", "written"]);
  });

  it("the diff of a pair opened again does not take the mapping of the former one", async () => {
    const { set, place } = await open(runWith({ id: "rc-001" }));
    await reads[0].ok("one", { id: "rc-001", outdated: false, mapped_line: 7 });
    set({ pair: { from: "fork", to: "live:x" } });
    await answers[1].ok("x");
    set({ pair: FORK_TIP });
    await answers[2].ok("two");
    expect(place()).toBe("written");
    await reads.at(-1)!.ok("two", { id: "rc-001", outdated: true });
    expect(place()).toBe("outdated");
  });

  it("says what moved once per diff, not at every reply", async () => {
    vi.useFakeTimers();
    try {
      const { result, set } = await open(runWith({ id: "rc-001" }));
      const moved = { id: "rc-001", outdated: false, mapped_line: 7 };
      await reads[0].ok("one", moved);
      expect(result.current.remapNote).toBe("1 comment moved");
      act(() => vi.advanceTimersByTime(5000));
      expect(result.current.remapNote).toBeNull();

      set({ run: runWith({ id: "rc-001", replies: [REPLY] }) });
      await reads[1].ok("one", moved);
      expect(result.current.remapNote).toBeNull();

      set({ reloadTick: 1 });
      await answers[1].ok("two");
      await reads[2].ok("two", moved);
      expect(result.current.remapNote).toBe("1 comment moved");
    } finally {
      vi.useRealTimers();
    }
  });
});
