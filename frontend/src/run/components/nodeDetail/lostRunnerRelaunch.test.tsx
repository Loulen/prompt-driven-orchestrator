import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../../shared/generated/NodeState";
import NodeBanners from "./NodeBanners";
import NodeControls from "./NodeControls";

const LOST =
  "runner_lost: the Runner test-runner was declared lost by its provider (its process exited); relaunch the node to resume it from its last turn end, on the Runner its provider gives the Run";

const interrupted = (failure_reason: string) =>
  ({ node_id: "w", status: "interrupted", iter: 1, failure_reason, iterations: [] }) as unknown as NodeState;

function renderBoth(node: NodeState) {
  render(
    <>
      <NodeBanners
        node={node}
        selectedIter={1}
        selectedIterStatus="interrupted"
        completionReleased={false}
        nodeAwaitsOnLatestIter={false}
        terminalLive={null}
        terminalSpectating={false}
        killStale={vi.fn()}
        restartIteration={vi.fn()}
        retry={vi.fn()}
        reopen={vi.fn()}
        refused={{}}
        runId="r1"
      />
      <NodeControls node={node} stop={vi.fn()} restartIteration={vi.fn()} start={vi.fn()} retry={vi.fn()} refused={{}} />
    </>,
  );
}

// FP of CORE-492: the banner said « Reopen », its detail « relaunch the node »
// and the node bar « Retry » for the one gesture; its line was cut at
// « Reopen resume… ». One verb, Relaunch, and a line short enough to stay whole.
describe("the node of a lost Runner", () => {
  it("is relaunched, on the banner and the node bar", () => {
    renderBoth(interrupted(LOST));
    expect(screen.getByTestId("interrupted-reopen-btn")).toHaveTextContent("Relaunch");
    expect(screen.getByTestId("play-retry-btn")).toHaveAccessibleName("Relaunch");
    const message = screen.getByTestId("interrupted-banner-message");
    expect(message).not.toHaveTextContent(/reopen|retry/i);
    expect(message.textContent!.length).toBeLessThanOrEqual(34);
    expect(message).toHaveAttribute("title", expect.stringMatching(/Relaunch resumes the node from there, on the Runner its provider gives the Run/));
  });

  it("leaves Reopen and Retry to an interruption that is not a lost Runner", () => {
    renderBoth(interrupted("tmux gone"));
    expect(screen.getByTestId("interrupted-reopen-btn")).toHaveTextContent("Reopen");
    expect(screen.getByTestId("play-retry-btn")).toHaveAccessibleName("Retry");
  });
});
