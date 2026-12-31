/**
 * CORE-768: « Continue to » on an exit whose next node already ran. The daemon
 * refuses the route: the notification says why, and the banner stays.
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { resetToasts, useToasts } from "../../shared/ui/toast";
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

it("says why the route is refused, and keeps the banner and its buttons", async () => {
  const body = JSON.stringify({ error: "next_node_already_ran", message: WHY, already_ran: ["docs"] });
  const answer = new Response(body, { status: 409, headers: { "Content-Type": "application/json" } });
  vi.stubGlobal("fetch", vi.fn(async () => answer));
  const run = outOfLaps();
  render(<LoopOutOfLapsBanner run={run} loop={loopDecision(loopPipeline(), run, "review-loop")!} onShowSelection={vi.fn()} />);

  fireEvent.click(screen.getByTestId("loop-continue"));

  await waitFor(() => expect(useToasts.getState().toasts).toHaveLength(1));
  const [toast] = useToasts.getState().toasts;
  expect(toast.kind).toBe("error");
  expect(toast.message).toContain(WHY);
  expect(screen.getByText("Loop out of laps · awaiting you")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByTestId("loop-continue")).toHaveTextContent("Continue to Ship"));
  expect(screen.getByTestId("loop-add-laps")).not.toHaveAttribute("aria-disabled");
});
