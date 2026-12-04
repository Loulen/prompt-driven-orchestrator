import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import PreparationBanner, { PreparationLine } from "./PreparationBanner";

const cancelRun = vi.fn<(runId: string) => Promise<void>>(async () => {});
vi.mock("../api/commands", () => ({ cancelRun: (runId: string) => cancelRun(runId) }));

const refusals: Record<string, string | undefined> = {};
vi.mock("../store/gestureRightsStore", () => ({
  useWhyNotOnRun: () => (gesture: string) => refusals[gesture],
}));

function run(status: RunState["status"], extra: Partial<RunState> = {}): RunState {
  return {
    run_id: "20261204-181200-ab12cd3",
    status,
    target_repo: "/src/acme/api",
    preparation: status === "preparing" ? { runner: "8f1c", runner_name: "box-1", phase: "cloning" } : undefined,
    ...extra,
  } as RunState;
}

afterEach(() => {
  cancelRun.mockClear();
  delete refusals.cancel_run;
});

describe("the Bandeau de préparation", () => {
  it("says where the Run is prepared, the repository it clones, that nothing started and that the page may be left", () => {
    render(<PreparationBanner run={run("preparing")} />);
    const banner = screen.getByTestId("run-preparing");
    expect(banner.textContent).toContain("Preparing on box-1 · cloning api…");
    expect(banner.textContent).toContain("Nothing has started yet.");
    expect(banner.textContent).toContain("You can leave this page");
    expect(screen.getByRole("progressbar", { name: "Preparing on box-1 · cloning…" })).toHaveAttribute(
      "data-indeterminate",
      "true",
    );
  });

  it("says the provisioning phase once cloned", () => {
    render(<PreparationBanner run={run("preparing", { preparation: { runner: "8f1c", runner_name: "box-1", phase: "provisioning" } })} />);
    expect(screen.getByTestId("run-preparing").textContent).toContain("Preparing on box-1 · provisioning…");
  });

  it("is stopped by Stop, which ends it", async () => {
    const onStopped = vi.fn();
    render(<PreparationBanner run={run("preparing")} onStopped={onStopped} />);
    fireEvent.click(screen.getByTestId("run-preparing-stop"));
    await waitFor(() => expect(onStopped).toHaveBeenCalled());
    expect(cancelRun).toHaveBeenCalledWith("20261204-181200-ab12cd3");
  });

  it("greys Stop with why when the caller may not stop it", () => {
    refusals.cancel_run = "Refused by your role";
    render(<PreparationBanner run={run("preparing")} />);
    fireEvent.click(screen.getByTestId("run-preparing-stop"));
    expect(cancelRun).not.toHaveBeenCalled();
  });

  it("is gone once the first node started, and never on a Run of the embedded Runner", () => {
    render(
      <>
        <PreparationBanner run={run("running")} />
        <PreparationLine run={run("running")} />
        <PreparationBanner run={run("waiting_for_runner")} />
      </>,
    );
    expect(screen.queryByTestId("run-preparing")).toBeNull();
    expect(screen.queryByTestId("run-preparing-line")).toBeNull();
  });

  it("says the line above the canvas", () => {
    render(<PreparationLine run={run("preparing")} />);
    expect(screen.getByTestId("run-preparing-line").textContent).toBe("Preparing on box-1 · cloning…");
  });
});
