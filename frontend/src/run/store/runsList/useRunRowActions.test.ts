import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { useRunRowActions } from "./useRunRowActions";
import { cleanupRun } from "../../api/commands";
import { ApiError } from "../../../shared/http/client";
import { resetArchiving } from "./archivingRuns";

vi.mock("../../api/commands", () => ({
  cleanupRun: vi.fn(),
  pauseRun: vi.fn(),
  resumeRun: vi.fn(),
  retryAll: vi.fn(),
  renameRun: vi.fn(),
}));
const mockCleanup = vi.mocked(cleanupRun);

const runs = [{ run_id: "r1", repos: [{ repo: "/pdo", reason: "uncommitted", commits: [], files: ["a.txt"] }] }];
const notRetained = () =>
  new ApiError("refused", { status: 409, body: { error: "work_not_retained", message: "refused", runs } });

beforeEach(() => {
  mockCleanup.mockReset();
  resetArchiving();
});

describe("useRunRowActions archives a Run (CORE-584)", () => {
  it("reopens the dialog on what would be lost when the archive is refused at send", async () => {
    mockCleanup.mockRejectedValue(notRetained());
    const { result } = renderHook(() => useRunRowActions(() => {}));
    await act(async () => {
      await result.current.handleCleanup("r1", "completed");
    });
    expect(mockCleanup).toHaveBeenCalledWith("r1", { force: false });
    expect(result.current.confirmCleanup).toEqual({ runId: "r1", status: "completed", refused: runs });
  });

  it("archives anyway with force", async () => {
    mockCleanup.mockResolvedValue(undefined);
    const { result } = renderHook(() => useRunRowActions(() => {}));
    await act(async () => {
      await result.current.handleCleanup("r1", "completed", true);
    });
    expect(mockCleanup).toHaveBeenCalledWith("r1", { force: true });
    expect(result.current.confirmCleanup).toBeNull();
  });

  it("hands back any other failure, for its toast", async () => {
    const other = new ApiError("run has 1 live child run(s)", { status: 409, body: { error: "run has 1 live child run(s)" } });
    mockCleanup.mockRejectedValue(other);
    const { result } = renderHook(() => useRunRowActions(() => {}));
    await expect(result.current.handleCleanup("r1", "completed")).rejects.toBe(other);
    expect(result.current.confirmCleanup).toBeNull();
  });
});
