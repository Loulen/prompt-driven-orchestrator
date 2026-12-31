import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { renderHook, act } from "@testing-library/react";
import { useRepoValidation } from "./useRepoValidation";
import * as api from "../api/repos";

vi.mock("../api/repos", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../api/repos")>()),
  validateRepo: vi.fn(),
}));

const REPO = "/home/user/project";
/** The debounce the field has always used. */
const DEBOUNCE_MS = 400;

beforeEach(() => {
  vi.mocked(api.validateRepo).mockReset().mockResolvedValue({ valid: true });
  // Fake timers WITHOUT `shouldAdvanceTime`: with it, real wall-clock time also
  // advances the fake clock, so "wait 399 ms of a 400 ms debounce" fires early on a
  // loaded machine and the test flakes only in the full suite. Every step here drives
  // the clock explicitly through `advanceTimersByTimeAsync`, which flushes the
  // microtasks too — nothing needs real time to pass.
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

function setup(
  open = true,
  loadBranches = vi.fn<(repoPath: string) => Promise<readonly unknown[] | null | void>>(async () => {}),
) {
  const clearBranches = vi.fn<() => void>();
  const rendered = renderHook(
    ({ open }: { open: boolean }) => useRepoValidation({ open, loadBranches, clearBranches }),
    { initialProps: { open } },
  );
  return { ...rendered, loadBranches, clearBranches };
}

/** Let the debounce fire and its whole async chain settle. */
async function settle(ms = DEBOUNCE_MS) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

describe("useRepoValidation — the debounced verdict", () => {
  it("does not validate anything while the dialog is closed", async () => {
    const { result } = setup(false);
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(api.validateRepo).not.toHaveBeenCalled();
  });

  it("does not validate a blank path", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange("   "));
    await settle();
    expect(api.validateRepo).not.toHaveBeenCalled();
  });

  it("waits out the debounce before asking the daemon", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle(DEBOUNCE_MS - 1);
    expect(api.validateRepo).not.toHaveBeenCalled();
    await settle(1);
    expect(api.validateRepo).toHaveBeenCalledTimes(1);
  });

  // Typing is a stream of values; only the one the user stopped on is worth a round-trip.
  it("collapses a burst of keystrokes into one request for the settled value", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange("/home"));
    await settle(100);
    act(() => result.current.handleRepoChange("/home/user"));
    await settle(100);
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(api.validateRepo).toHaveBeenCalledTimes(1);
    expect(api.validateRepo).toHaveBeenCalledWith(REPO);
  });

  it("refuses a repository without a commit, naming it, once its branches are read", async () => {
    const { result, clearBranches } = setup(true, vi.fn(async () => []));
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValid).toBe(false);
    expect(result.current.repoError).toBe(`${REPO} has no commit yet`);
    expect(result.current.validatedRepo).toBeNull();
    expect(clearBranches).toHaveBeenCalled();
  });

  it("names the path its verdict is about, and forgets it while a new one waits", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.validatedRepo).toBe(REPO);
    act(() => result.current.handleRepoChange("/home/user/other"));
    await settle(DEBOUNCE_MS - 1);
    expect(result.current.repoValid).toBe(true);
    expect(result.current.validatedRepo).toBe(REPO);
    await settle(1);
    expect(result.current.validatedRepo).toBe("/home/user/other");
  });

  it("keeps a repository whose branches did not land valid", async () => {
    const { result } = setup(true, vi.fn(async () => null));
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValid).toBe(true);
    expect(result.current.repoError).toBeNull();
  });

  it("validates the trimmed path", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange(`  ${REPO}  `));
    await settle();
    expect(api.validateRepo).toHaveBeenCalledWith(REPO);
  });

  it("drops a pending request when the dialog closes", async () => {
    const { result, rerender } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle(100);
    rerender({ open: false });
    await settle();
    expect(api.validateRepo).not.toHaveBeenCalled();
  });
});

describe("useRepoValidation — handing over to the branch loader", () => {
  it("hands a valid repo, trimmed, to the branch loader", async () => {
    const { result, loadBranches, clearBranches } = setup();
    act(() => result.current.handleRepoChange(`  ${REPO}  `));
    await settle();
    expect(result.current.repoValid).toBe(true);
    expect(result.current.repoError).toBeNull();
    expect(loadBranches).toHaveBeenCalledWith(REPO);
    expect(clearBranches).not.toHaveBeenCalled();
  });

  /**
   * CORE-515: the verdict no longer waits for the branch list. A Run launched while it
   * loads goes without `source_branch`, from the default branch the daemon resolves.
   */
  it("says valid as soon as the daemon does, while the branches still load", async () => {
    let release!: (list: readonly unknown[]) => void;
    const pending = new Promise<readonly unknown[]>((resolve) => {
      release = resolve;
    });
    const { result } = setup(true, vi.fn(() => pending));
    act(() => result.current.handleRepoChange(REPO));
    await settle();

    expect(result.current.repoValid).toBe(true);
    expect(result.current.validatedRepo).toBe(REPO);
    expect(result.current.repoValidating).toBe(false);

    await act(async () => {
      release(["main"]);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.repoValid).toBe(true);
  });

  it("turns the verdict to a refusal when the list lands empty after it", async () => {
    let release!: (list: readonly unknown[]) => void;
    const pending = new Promise<readonly unknown[]>((resolve) => {
      release = resolve;
    });
    const { result, clearBranches } = setup(true, vi.fn(() => pending));
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValid).toBe(true);

    await act(async () => {
      release([]);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.repoValid).toBe(false);
    expect(result.current.repoError).toBe(`${REPO} has no commit yet`);
    expect(result.current.validatedRepo).toBeNull();
    expect(clearBranches).toHaveBeenCalled();
  });

  it("drops a late empty list about a path the user has left", async () => {
    const releases: Array<(list: readonly unknown[]) => void> = [];
    const loadBranches = vi.fn(
      () => new Promise<readonly unknown[]>((resolve) => releases.push(resolve)),
    );
    const { result, clearBranches } = setup(true, loadBranches);
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    act(() => result.current.handleRepoChange("/home/user/other"));
    await settle();
    expect(result.current.validatedRepo).toBe("/home/user/other");

    await act(async () => {
      releases[0]([]);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.repoValid).toBe(true);
    expect(result.current.repoError).toBeNull();
    expect(result.current.validatedRepo).toBe("/home/user/other");
    expect(clearBranches).not.toHaveBeenCalled();
  });

  it("drops a late empty list about a path the user is retyping", async () => {
    let release!: (list: readonly unknown[]) => void;
    const pending = new Promise<readonly unknown[]>((resolve) => {
      release = resolve;
    });
    const { result, clearBranches } = setup(true, vi.fn(() => pending));
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    act(() => result.current.handleRepoChange("/home/user/other"));
    await act(async () => {
      release([]);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.repoError).toBeNull();
    expect(clearBranches).not.toHaveBeenCalled();
  });

  it("drops a late verdict about a path the user has emptied", async () => {
    let answer!: (v: { valid: boolean }) => void;
    vi.mocked(api.validateRepo).mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValidating).toBe(true);

    act(() => result.current.handleRepoChange(""));
    expect(result.current.repoValidating).toBe(false);
    await act(async () => {
      answer({ valid: true });
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.repoValid).toBeNull();
    expect(result.current.validatedRepo).toBeNull();
  });

  it("rejects an invalid repo with the daemon's reason and drops the branches", async () => {
    vi.mocked(api.validateRepo).mockResolvedValue({ valid: false, error: "not a git repository" });
    const { result, loadBranches, clearBranches } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValid).toBe(false);
    expect(result.current.repoError).toBe("not a git repository");
    expect(clearBranches).toHaveBeenCalled();
    expect(loadBranches).not.toHaveBeenCalled();
  });

  it("falls back to a generic reason when the daemon names none", async () => {
    vi.mocked(api.validateRepo).mockResolvedValue({ valid: false });
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoError).toBe("Not a valid git repository");
  });

  it("reads a failed request as an invalid repo rather than leaving the verdict open", async () => {
    vi.mocked(api.validateRepo).mockRejectedValue(new Error("daemon unreachable"));
    const { result, clearBranches } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValid).toBe(false);
    expect(result.current.repoError).toBe("Failed to validate repository");
    expect(result.current.repoValidating).toBe(false);
    expect(clearBranches).toHaveBeenCalled();
  });
});

describe("useRepoValidation — clearing the verdict", () => {
  it("clears the verdict and the branches when the field is emptied", async () => {
    const { result, clearBranches } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValid).toBe(true);

    act(() => result.current.handleRepoChange(""));
    expect(result.current.targetRepo).toBe("");
    expect(result.current.repoValid).toBeNull();
    expect(result.current.repoError).toBeNull();
    expect(clearBranches).toHaveBeenCalled();
  });

  // Retyping over a valid path keeps the old verdict until the new one resolves; only an
  // EMPTY field is an immediate "nothing chosen".
  it("keeps the standing verdict while a non-empty path is being retyped", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    act(() => result.current.handleRepoChange(`${REPO}-b`));
    expect(result.current.repoValid).toBe(true);
  });

  /**
   * #470: `resetRepo` points the field somewhere new AND throws the verdict away. The
   * modal is always-mounted (#386), so a `repoValid === true` surviving a close would
   * otherwise sit next to a repo nobody validated — and `canLaunch` would say yes to the
   * request the daemon answers 400 to.
   */
  it("resetRepo re-points the field and drops the verdict (#470)", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    expect(result.current.repoValid).toBe(true);

    act(() => result.current.resetRepo(""));
    expect(result.current.targetRepo).toBe("");
    expect(result.current.repoValid).toBeNull();
    expect(result.current.repoError).toBeNull();
  });

  it("resetRepo can seed a repo without claiming it is valid", () => {
    const { result } = setup();
    act(() => result.current.resetRepo("/from/a/trigger"));
    expect(result.current.targetRepo).toBe("/from/a/trigger");
    expect(result.current.repoValid).toBeNull();
  });
});

/**
 * The verdict asked for a path must land however often that path is set again: the field
 * reads the same, so nothing on screen would say that its answer was thrown away.
 */
describe("useRepoValidation: the same path set again", () => {
  /** `validateRepo` answers when the test says so, one release per request. */
  function holdAnswers() {
    const releases: Array<() => void> = [];
    vi.mocked(api.validateRepo).mockImplementation(
      () => new Promise((resolve) => releases.push(() => resolve({ valid: true }))),
    );
    return async () => {
      await act(async () => {
        releases.forEach((release) => release());
        await vi.advanceTimersByTimeAsync(0);
      });
    };
  }

  it("keeps the validation in flight when the same path is chosen again", async () => {
    const answer = holdAnswers();
    const { result, loadBranches } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();

    act(() => result.current.handleRepoChange(REPO));
    expect(result.current.repoValidating).toBe(true);
    await answer();

    expect(result.current.repoValid).toBe(true);
    expect(result.current.validatedRepo).toBe(REPO);
    expect(result.current.repoValidating).toBe(false);
    expect(loadBranches).toHaveBeenCalledWith(REPO);
    expect(api.validateRepo).toHaveBeenCalledTimes(1);
  });

  it("still refuses a repository without a commit chosen again while its branches load", async () => {
    let release!: (list: readonly unknown[]) => void;
    const pending = new Promise<readonly unknown[]>((resolve) => {
      release = resolve;
    });
    const { result } = setup(true, vi.fn(() => pending));
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    act(() => result.current.handleRepoChange(REPO));
    await act(async () => {
      release([]);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.repoError).toBe(`${REPO} has no commit yet`);
  });

  it("validates again a path left and taken back in one update", async () => {
    const answer = holdAnswers();
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    act(() => {
      result.current.handleRepoChange("/home/user/other");
      result.current.handleRepoChange(REPO);
    });
    await settle();
    await answer();
    expect(result.current.validatedRepo).toBe(REPO);
    expect(result.current.repoValidating).toBe(false);
  });

  it("validates again the path resetRepo seeds, even the one already there", async () => {
    const { result } = setup();
    act(() => result.current.handleRepoChange(REPO));
    await settle();
    act(() => result.current.resetRepo(REPO));
    expect(result.current.repoValid).toBeNull();
    await settle();
    expect(result.current.repoValid).toBe(true);
    expect(result.current.validatedRepo).toBe(REPO);
  });
});
