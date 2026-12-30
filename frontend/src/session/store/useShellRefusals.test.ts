import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { OperationQuestion } from "../../shared/authorization/api";
import { useShellRefusals } from "./useShellRefusals";

vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(),
}));
const { askAuthorization } = await import("../../shared/authorization/api");
const asked = vi.mocked(askAuthorization);

describe("useShellRefusals", () => {
  beforeEach(() => {
    asked.mockReset();
    asked.mockImplementation(async (questions: OperationQuestion[]) =>
      questions.map((q) =>
        q.place === "machine" ? { decision: "deny", reason: "r", sentence: "Not on the machine." } : { decision: "allow" },
      ),
    );
  });

  it("refuses the shell of a Run on the machine, and allows a sandboxed one", async () => {
    const onMachine = { project_id: "p1" };
    const sandboxed = { project_id: "p1", sandboxed: true };
    const { result } = renderHook(() => useShellRefusals([onMachine, sandboxed, { ...onMachine }]));
    await waitFor(() => expect(result.current(onMachine)).toBe("Not on the machine."));
    expect(result.current(sandboxed)).toBeUndefined();
    // Once per Projet and place, not per Run.
    expect(asked).toHaveBeenCalledTimes(1);
    expect(asked.mock.calls[0][0]).toEqual([
      { resource: "session", verb: "create", projects: ["p1"], place: "machine" },
      { resource: "session", verb: "create", projects: ["p1"], place: "container" },
    ]);
  });

  it("asks nothing without a Run", () => {
    const { result } = renderHook(() => useShellRefusals([]));
    expect(result.current({})).toBeUndefined();
    expect(asked).not.toHaveBeenCalled();
  });
});
