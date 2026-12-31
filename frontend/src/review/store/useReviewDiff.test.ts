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
