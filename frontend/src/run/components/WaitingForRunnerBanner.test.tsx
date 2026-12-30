import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import WaitingForRunnerBanner, { WaitingForRunnerLine } from "./WaitingForRunnerBanner";
import { ordinal, waitingLine } from "../model/runStatus";

const cancelRun = vi.fn<(runId: string) => Promise<void>>(async () => {});
vi.mock("../api/commands", () => ({ cancelRun: (runId: string) => cancelRun(runId) }));

const refusals: Record<string, string | undefined> = {};
vi.mock("../store/gestureRightsStore", () => ({
  useWhyNotOnRun: () => (gesture: string) => refusals[gesture],
}));

function run(status: RunState["status"], queue_rank?: number): RunState {
  return { run_id: "20261203-181200-ab12cd3", status, queue_rank } as RunState;
}

afterEach(() => {
  cancelRun.mockClear();
  delete refusals.cancel_run;
});

describe("a Run waiting for a Runner", () => {
  it("says its place in the queue and that nothing started yet", () => {
    render(<WaitingForRunnerBanner run={run("waiting_for_runner", 1)} />);
    const banner = screen.getByTestId("run-waiting-for-runner");
    expect(banner.textContent).toContain("Waiting for a Runner · 1st in line");
    expect(banner.textContent).toContain("Nothing has started yet.");
  });

  it("says why it waits in its provider's words, with a button toward its link", () => {
    const waiting = {
      reason: "No Runner is connected",
      remedy: "It starts by itself.",
      link: "#/ext/demo/settings/page",
      link_label: "Open Runners",
    };
    render(<WaitingForRunnerBanner run={{ ...run("waiting_for_runner", 1), waiting }} />);
    const banner = screen.getByTestId("run-waiting-for-runner");
    expect(banner.textContent).toContain("No Runner is connected. It starts by itself.");
    expect(banner.textContent).not.toContain("Nothing has started yet.");
    fireEvent.click(screen.getByRole("button", { name: "Open Runners" }));
    expect(window.location.hash).toBe("#/ext/demo/settings/page");
    window.location.hash = "";
  });

  it("has no button for a reason without link", () => {
    render(<WaitingForRunnerBanner run={{ ...run("waiting_for_runner"), waiting: { reason: "Every place is taken." } }} />);
    expect(screen.queryByTestId("run-waiting-link")).toBeNull();
    expect(screen.getByTestId("run-waiting-for-runner").textContent).toContain("Every place is taken.");
  });

  it("is stopped by Stop, which ends it", async () => {
    const onStopped = vi.fn();
    render(<WaitingForRunnerBanner run={run("waiting_for_runner", 2)} onStopped={onStopped} />);
    fireEvent.click(screen.getByTestId("run-waiting-stop"));
    await waitFor(() => expect(onStopped).toHaveBeenCalled());
    expect(cancelRun).toHaveBeenCalledWith("20261203-181200-ab12cd3");
  });

  it("greys Stop with why when the caller may not stop it", () => {
    refusals.cancel_run = "Refused by your role";
    render(<WaitingForRunnerBanner run={run("waiting_for_runner", 1)} />);
    fireEvent.click(screen.getByTestId("run-waiting-stop"));
    expect(cancelRun).not.toHaveBeenCalled();
  });

  it("is absent once the Run left the queue", () => {
    render(
      <>
        <WaitingForRunnerBanner run={run("running")} />
        <WaitingForRunnerLine run={run("running")} />
      </>,
    );
    expect(screen.queryByTestId("run-waiting-for-runner")).toBeNull();
    expect(screen.queryByTestId("run-waiting-for-runner-line")).toBeNull();
  });

  it("says the line above the canvas without a rank when none is known", () => {
    render(<WaitingForRunnerLine run={run("waiting_for_runner")} />);
    expect(screen.getByTestId("run-waiting-for-runner-line").textContent).toBe("Waiting for a Runner");
  });
});

describe("the place in the queue", () => {
  it("reads as an English ordinal", () => {
    expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 101].map(ordinal)).toEqual([
      "1st",
      "2nd",
      "3rd",
      "4th",
      "11th",
      "12th",
      "13th",
      "21st",
      "22nd",
      "101st",
    ]);
    expect(waitingLine(2)).toBe("waiting for a Runner · 2nd");
    expect(waitingLine(undefined)).toBe("waiting for a Runner");
  });
});
