import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import ArchiveIncompleteBanner from "./ArchiveIncompleteBanner";
import { resetRetrying, teardownSettled } from "../store/runsList/retryingTeardowns";

const retryTeardown = vi.fn<(runId: string) => Promise<void>>(async () => {});
vi.mock("../api/commands", () => ({ retryTeardown: (runId: string) => retryTeardown(runId) }));

const toast = vi.fn();
vi.mock("../../shared/ui/kit", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/ui/kit")>()),
  toast: (...args: unknown[]) => toast(...args),
}));

const refusals: Record<string, string | undefined> = {};
vi.mock("../store/gestureRightsStore", () => ({
  useWhyNotOnRun: () => (gesture: string) => refusals[gesture],
}));

const GB = 1024 ** 3;
const CAUSE = "Removing the run folder failed: Permission denied (os error 13) on /r/.pdo/runs/r1/worktree/target";

function run(extra: Partial<RunState> = {}): RunState {
  return {
    run_id: "r1",
    status: "archived",
    archive_incomplete: {
      cause: CAUSE,
      left_on_disk: ["/r/.pdo/runs/r1"],
      bytes_left: 1.4 * GB,
      at: new Date(Date.now() - 5 * 60_000).toISOString(),
    },
    ...extra,
  } as RunState;
}

afterEach(() => {
  retryTeardown.mockClear();
  toast.mockClear();
  resetRetrying();
  delete refusals.cleanup_run;
});

describe("the banner of an incomplete archive", () => {
  it("says what is left, its size, the cause and the last attempt", () => {
    render(<ArchiveIncompleteBanner run={run()} />);
    const banner = screen.getByTestId("run-archive-incomplete");
    expect(banner.textContent).toContain("Archive incomplete");
    expect(banner.textContent).toContain("1.4 GB left on disk · Run folder /r/.pdo/runs/r1");
    expect(screen.getByTestId("run-archive-incomplete-detail").textContent).toBe(`${CAUSE} · last attempt 5 min ago`);
    expect(screen.getByRole("alert")).toBeTruthy();
  });

  it("is absent on an archive that is complete, or a Run not archived", () => {
    const { container, rerender } = render(<ArchiveIncompleteBanner run={run({ archive_incomplete: undefined })} />);
    expect(container.textContent).toBe("");
    rerender(<ArchiveIncompleteBanner run={run({ status: "completed" })} />);
    expect(container.textContent).toBe("");
  });

  it("retries, says it is retrying, then goes with a toast of what was reclaimed", async () => {
    const { rerender } = render(<ArchiveIncompleteBanner run={run()} />);
    fireEvent.click(screen.getByTestId("run-archive-incomplete-retry"));
    await waitFor(() => expect(retryTeardown).toHaveBeenCalledWith("r1"));
    expect(screen.getByTestId("run-archive-incomplete-retry").textContent).toBe("Retrying…");
    expect(screen.getByRole("progressbar", { name: "Retrying archive cleanup" })).toHaveAttribute("data-indeterminate", "true");

    act(() => teardownSettled("r1", true));
    rerender(<ArchiveIncompleteBanner run={run({ archive_incomplete: undefined })} />);
    expect(screen.queryByTestId("run-archive-incomplete")).toBeNull();
    expect(toast).toHaveBeenCalledWith("Archive completed · 1.4 GB reclaimed", "success");
  });

  it("is updated by a new failure, the Retry offered again", async () => {
    const { rerender } = render(<ArchiveIncompleteBanner run={run()} />);
    fireEvent.click(screen.getByTestId("run-archive-incomplete-retry"));
    await waitFor(() => expect(retryTeardown).toHaveBeenCalled());
    act(() => teardownSettled("r1", false));
    rerender(<ArchiveIncompleteBanner run={run({ archive_incomplete: { ...run().archive_incomplete!, cause: "disk full" } })} />);
    expect(screen.getByTestId("run-archive-incomplete-detail").textContent).toContain("disk full");
    expect(screen.getByTestId("run-archive-incomplete-retry").textContent).toBe("Retry");
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(toast).not.toHaveBeenCalled();
  });

  it("gives Retry back when the daemon refuses it", async () => {
    retryTeardown.mockRejectedValueOnce(new Error("refused"));
    render(<ArchiveIncompleteBanner run={run()} />);
    fireEvent.click(screen.getByTestId("run-archive-incomplete-retry"));
    await waitFor(() => expect(screen.getByTestId("run-archive-incomplete-retry").textContent).toBe("Retry"));
  });

  it("greys Retry with why when the caller may not archive", () => {
    refusals.cleanup_run = "Refused by your role";
    render(<ArchiveIncompleteBanner run={run()} />);
    fireEvent.click(screen.getByTestId("run-archive-incomplete-retry"));
    expect(retryTeardown).not.toHaveBeenCalled();
  });
});
