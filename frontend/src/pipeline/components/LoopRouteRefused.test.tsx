/**
 * CORE-768: « Continue to » on an exit whose next node already ran. The daemon
 * refuses the route: the notification says why, whole, and the banner stays.
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { resetToasts } from "../../shared/ui/toast";
import Toaster from "../../shared/ui/Toaster";
import { loopDecision } from "../model/loopDecision";
import { loopPipeline, outOfLaps } from "../model/loopDecision.fixture";
import { LoopOutOfLapsBanner } from "./LoopOutOfLapsBanner";

const WHY =
  "The route to 'Ship' (id ship) is refused: 'Docs' (id docs) already ran without it. " +
  "To run 'Ship', use its ▶ (pdo node start run-1 ship).";

afterEach(() => {
  resetToasts();
  vi.unstubAllGlobals();
});

/** « Continue to Ship » clicked on a loop out of laps; the daemon answers `status` with `body`. */
function continueToShip(status: number, body: unknown) {
  const headers = { "Content-Type": "application/json" };
  vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(body), { status, headers })));
  const run = outOfLaps();
  render(
    <>
      <LoopOutOfLapsBanner run={run} loop={loopDecision(loopPipeline(), run, "review-loop")!} onShowSelection={vi.fn()} />
      <Toaster />
    </>,
  );
  fireEvent.click(screen.getByTestId("loop-continue"));
}

it("says why the route is refused, reason first and on several lines, and keeps the banner", async () => {
  continueToShip(409, { error: "next_node_already_ran", message: WHY, already_ran: ["docs"] });

  const toast = await screen.findByTestId("toast-error");
  expect(toast).toHaveTextContent(/^Docs already ran: the run cannot continue to Ship\. To run Ship, use its ▶\.$/);
  expect(toast).toHaveAttribute("data-wrap", "true");
  expect(screen.getAllByRole("alert")).toEqual([toast]);
  expect(screen.getByText("Loop out of laps · awaiting you")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByTestId("loop-continue")).toHaveTextContent("Continue to Ship"));
  expect(screen.getByTestId("loop-add-laps")).not.toHaveAttribute("aria-disabled");
});

it("leaves any other refusal to the request, said once", async () => {
  continueToShip(409, { error: "run_archived", message: "the run is archived" });

  const toast = await screen.findByTestId("toast-error");
  expect(toast).toHaveTextContent("Continuing the run failed: the run is archived");
  expect(toast).not.toHaveAttribute("data-wrap");
  expect(screen.getAllByTestId("toast-error")).toHaveLength(1);
});
