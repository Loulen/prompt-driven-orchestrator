import { describe, expect, it } from "vitest";
import type { NodeProgress } from "../../shared/generated/NodeProgress";
import { cancelRunText, progressOf } from "./cancelRun";
import { outOfLaps } from "../../pipeline/model/loopDecision.fixture";

const node = (id: string, status: NodeProgress["status"], name?: string): NodeProgress => ({ id, status, name });

describe("what cancelling a Run stops", () => {
  it("names the agents at work, a node that waits for a person included", () => {
    const nodes = [node("a", "running", "Docs"), node("b", "awaiting_user"), node("c", "completed", "Ship"), node("d", "waiting", "Later")];
    expect(cancelRunText("running", nodes)).toEqual({
      stops: "Stops 2 agents at work: Docs and b.",
      keeps: "The working folder and the finished nodes are kept. Reopen starts again from there.",
    });
    expect(cancelRunText("running", nodes.slice(0, 1)).stops).toBe("Stops 1 agent at work: Docs.");
  });

  it("says when none is", () => {
    expect(cancelRunText("paused", [node("a", "completed")]).stops).toBe("No agent is at work.");
  });

  it("promises no Reopen on a Run that started nothing", () => {
    for (const status of ["waiting_for_runner", "preparing"] as const) {
      expect(cancelRunText(status, []).keeps).toContain("cannot be reopened");
    }
  });

  it("reads the nodes of a Run in its pipeline's order", () => {
    expect(progressOf(outOfLaps()).map((n) => n.name)).toEqual(["Implementer", "Tester", "Docs"]);
  });
});
