import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { fetchArchivedRuns } from "../../api/runs";
import { resetArchivedRunRows, showArchivedRow, useArchivedRunRows, useEndedOn } from "./archivedRunRows";
import { announceArchivedRunsChanged } from "./useArchivedRuns";

vi.mock("../../api/runs", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/runs")>()),
  fetchArchivedRuns: vi.fn(),
}));

const fetched = vi.mocked(fetchArchivedRuns);
const row = (run_id: string, over: Partial<RunListEntry> = {}) =>
  ({ run_id, name: `Run ${run_id}`, status: "archived", stalled: false, ...over }) as RunListEntry;
const page = (...runs: RunListEntry[]) => ({ runs, total: runs.length });

beforeEach(() => {
  resetArchivedRunRows();
  fetched.mockReset();
  fetched.mockResolvedValue(page());
});

describe("useArchivedRunRows", () => {
  it("keeps the Run of that exact id among those the fuzzy search finds", async () => {
    fetched.mockResolvedValue(page(row("r10"), row("r1")));
    const { result } = renderHook(() => useArchivedRunRows(["r1"]));
    await waitFor(() => expect(result.current.get("r1")?.name).toBe("Run r1"));
    expect(result.current.has("r10")).toBe(false);
    const query = new URLSearchParams(fetched.mock.calls[0][0]);
    expect(Object.fromEntries(query)).toEqual({ archived: "only", q: "r1" });
  });

  it("reads a Run once for two readers, again when the archived Runs change", async () => {
    fetched.mockResolvedValue(page(row("r1", { name: "Before" })));
    const first = renderHook(() => useArchivedRunRows(["r1"]));
    const second = renderHook(() => useArchivedRunRows(["r1"]));
    await waitFor(() => expect(second.result.current.get("r1")?.name).toBe("Before"));
    expect(fetched).toHaveBeenCalledTimes(1);

    fetched.mockResolvedValue(page(row("r1", { name: "After" })));
    act(() => announceArchivedRunsChanged());
    await waitFor(() => expect(first.result.current.get("r1")?.name).toBe("After"));
    expect(fetched).toHaveBeenCalledTimes(2);
  });

  it("reads again, once, after a read the change overtook", async () => {
    let answer!: (found: ReturnType<typeof page>) => void;
    fetched.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const { result } = renderHook(() => useArchivedRunRows(["r1"]));
    act(() => announceArchivedRunsChanged());
    act(() => announceArchivedRunsChanged());
    expect(fetched).toHaveBeenCalledTimes(1);

    fetched.mockResolvedValue(page(row("r1")));
    await act(async () => answer(page()));
    await waitFor(() => expect(result.current.has("r1")).toBe(true));
    expect(fetched).toHaveBeenCalledTimes(2);
  });

  it("keeps the row it has when a later read fails", async () => {
    fetched.mockResolvedValue(page(row("r1")));
    const { result } = renderHook(() => useArchivedRunRows(["r1"]));
    await waitFor(() => expect(result.current.has("r1")).toBe(true));
    fetched.mockRejectedValue(new Error("unreachable"));
    await act(async () => announceArchivedRunsChanged());
    expect(result.current.has("r1")).toBe(true);
  });

  it("no longer reads a Run nobody shows", async () => {
    const { unmount } = renderHook(() => useArchivedRunRows(["r1"]));
    await waitFor(() => expect(fetched).toHaveBeenCalledTimes(1));
    await act(async () => unmount());
    await act(async () => announceArchivedRunsChanged());
    expect(fetched).toHaveBeenCalledTimes(1);
  });

  it("reads again a Run shown again, its row held meanwhile", async () => {
    fetched.mockResolvedValue(page(row("r1", { name: "Before" })));
    const before = renderHook(() => useArchivedRunRows(["r1"]));
    await waitFor(() => expect(before.result.current.has("r1")).toBe(true));
    await act(async () => before.unmount());

    fetched.mockResolvedValue(page(row("r1", { name: "Renamed" })));
    const after = renderHook(() => useArchivedRunRows(["r1"]));
    expect(after.result.current.get("r1")?.name).toBe("Before");
    await waitFor(() => expect(after.result.current.get("r1")?.name).toBe("Renamed"));
  });

  it("does not trust a read started before the Run was shown again", async () => {
    let answer!: (found: ReturnType<typeof page>) => void;
    fetched.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const { result, rerender } = renderHook((ids: string[]) => useArchivedRunRows(ids), { initialProps: ["r1"] });
    await act(async () => rerender([]));
    await act(async () => rerender(["r1"]));
    fetched.mockResolvedValue(page(row("r1")));
    await act(async () => answer(page()));
    await waitFor(() => expect(result.current.has("r1")).toBe(true));
  });

  it("reads only the new Run when another joins it, and keeps an equal row", async () => {
    fetched.mockImplementation(async (query) => page(row(new URLSearchParams(query).get("q")!)));
    const { result, rerender } = renderHook((ids: string[]) => useArchivedRunRows(ids), { initialProps: ["r1"] });
    await waitFor(() => expect(result.current.has("r1")).toBe(true));
    rerender(["r1", "r2"]);
    await waitFor(() => expect(result.current.has("r2")).toBe(true));
    expect(fetched).toHaveBeenCalledTimes(2);

    const held = result.current;
    await act(async () => announceArchivedRunsChanged());
    expect(fetched).toHaveBeenCalledTimes(4);
    expect(result.current).toBe(held);
  });
});

describe("showArchivedRow", () => {
  it("is known once the row is read, which its readers then find without a request", async () => {
    let answer!: (found: ReturnType<typeof page>) => void;
    fetched.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    let known = false;
    const shown = showArchivedRow("r1");
    void shown.known.then(() => (known = true));
    await act(async () => {});
    expect(known).toBe(false);

    await act(async () => answer(page(row("r1"))));
    expect(known).toBe(true);
    const { result } = renderHook(() => useArchivedRunRows(["r1"]));
    shown.release();
    expect(result.current.has("r1")).toBe(true);
    expect(fetched).toHaveBeenCalledTimes(1);
  });

  it("is known at once when the row is held, and read again all the same", async () => {
    fetched.mockResolvedValue(page(row("r1")));
    const first = showArchivedRow("r1");
    await first.known;
    await act(async () => first.release());
    fetched.mockReturnValue(new Promise(() => {}));
    await showArchivedRow("r1").known;
    expect(fetched).toHaveBeenCalledTimes(2);
  });

  it("is known with the row a change overtook, without waiting for the next read", async () => {
    let answer!: (found: ReturnType<typeof page>) => void;
    fetched.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const { known } = showArchivedRow("r1");
    announceArchivedRunsChanged();
    fetched.mockReturnValue(new Promise(() => {}));
    answer(page(row("r1")));
    await known;
    expect(fetched).toHaveBeenCalledTimes(2);
  });

  it("is known when the read finds nothing, or fails", async () => {
    await showArchivedRow("r1").known;
    fetched.mockRejectedValue(new Error("unreachable"));
    await showArchivedRow("r2").known;
  });
});

describe("useEndedOn", () => {
  const endedOn = (status?: RunStatus) =>
    renderHook((run: { run_id: string; status: RunStatus | undefined }) => useEndedOn(run.run_id, run.status), {
      initialProps: { run_id: "r1", status },
    });

  it("is a live Run's own status, without a request", () => {
    expect(endedOn("completed").result.current).toBe("completed");
    expect(fetched).not.toHaveBeenCalled();
  });

  it("is the status an archived Run ended on, once its row is read", async () => {
    fetched.mockResolvedValue(page(row("r1", { archived_from: "completed" })));
    const { result } = endedOn("archived");
    expect(result.current).toBeUndefined();
    await waitFor(() => expect(result.current).toBe("completed"));
  });

  it("is unknown for a Run archived live, whatever it was last seen on", async () => {
    let answer!: (found: ReturnType<typeof page>) => void;
    fetched.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const { result, rerender } = endedOn("completed");
    rerender({ run_id: "r1", status: "archived" });
    await act(async () => answer(page(row("r1"))));
    expect(result.current).toBeUndefined();
  });

  it("holds the last status seen until the row arrives, for that Run alone", () => {
    fetched.mockReturnValue(new Promise(() => {}));
    const { result, rerender } = endedOn("completed");
    rerender({ run_id: "r1", status: "archived" });
    expect(result.current).toBe("completed");
    rerender({ run_id: "r2", status: "archived" });
    expect(result.current).toBeUndefined();
  });

  it("is what the row held says while the Run's own state is on its way", async () => {
    expect(endedOn().result.current).toBeUndefined();
    expect(fetched).not.toHaveBeenCalled();
    fetched.mockResolvedValue(page(row("r1", { archived_from: "completed" })));
    await showArchivedRow("r1").known;
    expect(endedOn().result.current).toBe("completed");
  });

  it("is undefined without a Run", () => {
    expect(renderHook(() => useEndedOn(undefined, undefined)).result.current).toBeUndefined();
    expect(fetched).not.toHaveBeenCalled();
  });
});
