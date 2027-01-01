/**
 * CORE-753: the banner of a loop out of laps, and its three buttons, that the
 * canvas and the loop panel share.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import { bumpRegion, cancelRun, forceRoute } from "../../run/api/commands";
import { NOTHING_REFUSED } from "../../run/model/runGestures";
import { useGestureRightsStore } from "../../run/store/gestureRightsStore";
import { resetToasts, useToasts } from "../../shared/ui/toast";
import { closed, loopPipeline, outOfLaps } from "../model/loopDecision.fixture";
import { loopDecision } from "../model/loopDecision";
import { useEditStore } from "../store/editStore";
import { LoopOutOfLapsBanner } from "./LoopOutOfLapsBanner";

vi.mock("../../run/api/commands", () => ({ bumpRegion: vi.fn(), forceRoute: vi.fn(), cancelRun: vi.fn() }));

function show(run: RunState = outOfLaps(), exits?: string[]) {
  const onShowSelection = vi.fn();
  render(<LoopOutOfLapsBanner run={run} loop={loopDecision(loopPipeline(exits), run, "review-loop")!} onShowSelection={onShowSelection} />);
  return { onShowSelection };
}

const said = () => screen.getByTestId("run-out-of-laps-reason").textContent;
const toasts = () => useToasts.getState().toasts.map((t) => t.message);
const click = (testId: string) => fireEvent.click(screen.getByTestId(testId));

beforeEach(() => {
  vi.mocked(bumpRegion).mockReset().mockResolvedValue({ run_status: "running", spawned: [{ node_id: "coder", iter: 6 }] });
  vi.mocked(forceRoute).mockReset().mockResolvedValue({ run_status: "running", spawned: [{ node_id: "ship", iter: 1 }] });
  vi.mocked(cancelRun).mockReset().mockResolvedValue(undefined);
  useEditStore.setState({ selection: { kind: "none", id: null } });
});
afterEach(() => {
  resetToasts();
  useGestureRightsStore.setState({ rights: NOTHING_REFUSED });
});

describe("what the banner says", () => {
  it("the loop, its laps, its last verdict and the exit not followed", () => {
    show();
    expect(screen.getByText("Loop out of laps · awaiting you")).toBeInTheDocument();
    expect(said()).toBe("Loop Implementer and Tester used its 5 laps. The last review says verdict = FAIL, so its exit to Ship was not followed.");
  });

  it("every exit not followed", () => {
    show(outOfLaps(), ["ship", "docs", "ask"]);
    expect(said()).toContain("so its exits to Ship, Docs and Ask a person were not followed.");
  });

  it("no verdict it does not know, and no exit the loop does not have", () => {
    show(outOfLaps({ awaiting_verdict: undefined }));
    expect(said()).toContain("used its 5 laps. It asked for one more lap, so its exit to Ship was not followed.");
  });

  it("offers no way on when the loop has no exit", () => {
    show(outOfLaps(), []);
    expect(said()).toContain("verdict = FAIL, and no exit leads out of the loop.");
    expect(screen.queryByTestId("loop-continue")).toBeNull();
  });

  it("keeps the diagnostic behind « Details »", () => {
    show();
    const details = screen.getByTestId("run-out-of-laps-details").closest("details")!;
    expect(details.open).toBe(false);
    expect(within(details).getByTestId("run-awaiting-reason-text")).toHaveTextContent("exhausted — unrouted");
  });

  it("opens the loop's panel from its name, and the edge from the exit's", () => {
    const { onShowSelection } = show();
    click("run-loop-region");
    expect(useEditStore.getState().selection).toMatchObject({ kind: "region", regionId: "review-loop" });
    click("run-loop-exit");
    expect(useEditStore.getState().selection).toMatchObject({ kind: "edge", edgeIndex: 2 });
    expect(onShowSelection).toHaveBeenCalledTimes(2);
  });
});

it("draws its buttons with words alone, so that they fit the loop's frame", () => {
  show();
  expect(screen.getByTestId("loop-decision").querySelector("svg")).toBeNull();
  // Cut short in a narrow frame, the exit's name stays readable on hover.
  expect(screen.getByTestId("loop-continue")).toHaveAttribute("title", "Continue to Ship");
});

describe("« Add laps… »", () => {
  const input = () => screen.getByTestId<HTMLInputElement>("add-laps-input");
  const reach = () => screen.getByTestId("add-laps-reach").textContent;

  it("opens on 1, selected, and Enter starts the next lap", async () => {
    show();
    click("loop-add-laps");
    expect(input()).toHaveValue(1);
    expect(input()).toHaveFocus();
    expect(reach()).toBe("5 done, up to lap 6");
    fireEvent.keyDown(input(), { key: "Enter" });
    await waitFor(() => expect(toasts()).toEqual(["Implementer started, lap 6"]));
    expect(bumpRegion).toHaveBeenCalledWith("run-1", "review-loop", 1);
    expect(screen.queryByTestId("add-laps-dialog")).toBeNull();
  });

  it("says the lap the number typed leads to", () => {
    show();
    click("loop-add-laps");
    fireEvent.change(input(), { target: { value: "3" } });
    expect(reach()).toBe("5 done, up to lap 8");
    expect(screen.getByTestId("add-laps-confirm")).toHaveTextContent("Add 3 laps");
  });

  it.each(["0", "-1", "", "1.5"])("refuses « %s »", (typed) => {
    show();
    click("loop-add-laps");
    fireEvent.change(input(), { target: { value: typed } });
    expect(screen.getByRole("alert")).toHaveTextContent("A whole number, 1 or more");
    expect(screen.getByTestId("add-laps-confirm")).toBeDisabled();
    fireEvent.keyDown(input(), { key: "Enter" });
    expect(bumpRegion).not.toHaveBeenCalled();
  });

  it("is greyed on a loop closed by hand, the two others stay", () => {
    show(closed(outOfLaps()));
    expect(screen.getByText("Loop closed · awaiting you")).toBeInTheDocument();
    expect(said()).toContain("was closed by hand. The last review says verdict = FAIL");
    expect(screen.getByTestId("loop-add-laps")).toHaveAttribute("aria-disabled", "true");
    click("loop-add-laps");
    expect(screen.queryByTestId("add-laps-dialog")).toBeNull();
    expect(screen.getByTestId("loop-continue")).not.toHaveAttribute("aria-disabled");
    expect(screen.getByTestId("loop-cancel-run")).not.toHaveAttribute("aria-disabled");
  });
});

describe("« Continue to »", () => {
  it("follows the one exit, by its name", async () => {
    show();
    expect(screen.getByTestId("loop-continue")).toHaveTextContent("Continue to Ship");
    click("loop-continue");
    await waitFor(() => expect(toasts()).toEqual(["Ship started"]));
    expect(forceRoute).toHaveBeenCalledWith("run-1", "review-loop", "ship");
  });

  it("offers a menu when the loop has several", async () => {
    show(outOfLaps(), ["ship", "ask"]);
    click("loop-continue");
    expect(forceRoute).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Ask a person" }));
    await waitFor(() => expect(forceRoute).toHaveBeenCalledWith("run-1", "review-loop", "ask"));
  });

  it("names the nodes the exit waits for", async () => {
    vi.mocked(forceRoute).mockResolvedValue({ run_status: "running", reason: "x", waits_for: ["docs"] });
    show();
    click("loop-continue");
    await waitFor(() => expect(toasts()).toEqual(["Ship waits for Docs"]));
  });
});

describe("« Cancel run »", () => {
  it("asks first, naming what stops and what is kept", async () => {
    show();
    click("loop-cancel-run");
    const dialog = screen.getByTestId("cancel-run-dialog");
    expect(dialog).toHaveTextContent("Stops 1 agent at work: Docs.");
    expect(dialog).toHaveTextContent("The working folder and the finished nodes are kept. Reopen starts again from there.");
    click("cancel-run-keep");
    expect(screen.queryByTestId("cancel-run-dialog")).toBeNull();
    expect(cancelRun).not.toHaveBeenCalled();
    click("loop-cancel-run");
    click("cancel-run-confirm");
    await waitFor(() => expect(toasts()).toEqual(["Run cancelled"]));
    expect(cancelRun).toHaveBeenCalledWith("run-1");
  });
});

it("greys what the caller may not do", () => {
  const why = "You can't change Runs in Project P.";
  act(() =>
    useGestureRightsStore.setState({
      rights: { refused: new Map(["bump_region", "force_route", "cancel_run"].map((g) => [`run-1 ${g}`, why])) },
    }),
  );
  show();
  for (const testId of ["loop-add-laps", "loop-continue", "loop-cancel-run"]) {
    expect(screen.getByTestId(testId)).toHaveAttribute("aria-disabled", "true");
    click(testId);
  }
  expect(forceRoute).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
});
