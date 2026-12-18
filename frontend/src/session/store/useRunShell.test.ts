import { act, renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useRunShell } from "./useRunShell";

vi.mock("../api/sessions", () => ({ openRunShell: vi.fn(async () => ({ session: "pdo-shell-r-1" })) }));

describe("useRunShell", () => {
  it("keeps the Run's name with the opened shell", async () => {
    const { result } = renderHook(() => useRunShell());
    await act(() => result.current.open("r-1", "US 5"));
    expect(result.current.shell).toEqual({ runId: "r-1", session: "pdo-shell-r-1", runName: "US 5" });
  });

  it("keeps no name when the Run has none, or only its id", async () => {
    const { result } = renderHook(() => useRunShell());
    await act(() => result.current.open("r-1", "r-1"));
    expect(result.current.shell?.runName).toBeNull();
  });
});
