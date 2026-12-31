/** CORE-757: the shell hands the Mode Chat the loop its Run waits a decision on. */
import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { loopPipeline, outOfLaps } from "../pipeline/model/loopDecision.fixture";
import type { RunState } from "../shared/generated/RunState";
import { useChatShell } from "./useChatShell";

vi.mock("../run/components/chat/ChatModePage", () => ({
  default: ({ loop }: { loop?: { regionId: string; exits: { name: string }[] } | null }) => (
    <p data-testid="page">{loop ? `${loop.regionId} to ${loop.exits.map((e) => e.name).join()}` : "no loop"}</p>
  ),
}));

function Shell({ run }: { run: RunState }) {
  const shell = useChatShell({ selected: { kind: "run", runId: run.run_id }, selectedRun: run, pageShown: false });
  return <>{shell.page(null)}</>;
}

beforeEach(() => {
  useEditStore.setState({
    openTabs: [{ id: "t1", runId: "run-1", pipeline: loopPipeline() }] as never,
    activeTabId: "t1",
    selection: { kind: "none", id: null },
  });
});
afterEach(() => useEditStore.setState({ openTabs: [], activeTabId: null }));

it("names the loop out of laps, and none on a Run that waits for something else", async () => {
  const { rerender } = render(<Shell run={outOfLaps()} />);
  expect(await screen.findByTestId("page")).toHaveTextContent("review-loop to Ship");
  rerender(<Shell run={outOfLaps({ awaiting_reason_code: "session_died" })} />);
  expect(screen.getByTestId("page")).toHaveTextContent("no loop");
});
