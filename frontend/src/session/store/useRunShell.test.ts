import { act, renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ApiError } from "../../shared/http/client";
import { resetToasts, useToasts } from "../../shared/ui/toast";
import { openRunShell } from "../api/sessions";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../model/terminalFocusIntent";
import { useRunShell } from "./useRunShell";

vi.mock("../api/sessions", () => ({ openRunShell: vi.fn(async () => ({ session: "pdo-shell-r-1", place: "machine" })) }));

describe("useRunShell", () => {
  it("keeps the Run's name with the opened shell", async () => {
    const { result } = renderHook(() => useRunShell());
    await act(() => result.current.open("r-1", "US 5"));
    expect(result.current.shell).toEqual({ runId: "r-1", session: "pdo-shell-r-1", runName: "US 5", place: "machine" });
  });

  it("keeps no name when the Run has none, or only its id", async () => {
    const { result } = renderHook(() => useRunShell());
    await act(() => result.current.open("r-1", "r-1"));
    expect(result.current.shell?.runName).toBeNull();
  });

  it("gives the keyboard to the shell it opens, and to none when refused", async () => {
    resetTerminalFocusIntent();
    const { result } = renderHook(() => useRunShell());
    await act(() => result.current.open("r-1", "US 5"));
    expect(consumeTerminalFocus()).toBe(true);
    vi.mocked(openRunShell).mockRejectedValueOnce(new Error("409"));
    await act(() => result.current.open("r-1", "US 5"));
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("says a refusal, and stays silent on any other failure", async () => {
    resetToasts();
    const { result } = renderHook(() => useRunShell());
    vi.mocked(openRunShell).mockRejectedValueOnce(new Error("409"));
    await act(() => result.current.open("r-1", "US 5"));
    expect(useToasts.getState().toasts).toEqual([]);
    const refusal = { error: "operation_refused", reason: "r", sentence: "Not on the machine." };
    vi.mocked(openRunShell).mockRejectedValueOnce(new ApiError("refused", { status: 403, body: refusal }));
    await act(() => result.current.open("r-1", "US 5"));
    expect(useToasts.getState().toasts.map((t) => t.message)).toEqual(["Not on the machine."]);
    expect(result.current.shell).toBeNull();
  });
});
