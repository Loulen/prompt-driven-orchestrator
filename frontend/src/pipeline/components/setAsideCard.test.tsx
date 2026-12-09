import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import type { SetAside } from "../../shared/generated/SetAside";
import type { EditorPipelineDef } from "../model/pipeline";
import { clockOf } from "../../run/model/setAside";
import { deriveEditNodes } from "./editNodeDerivation";
import type { EditNodeData } from "./EditNode";
import { WorkNodeCard } from "./WorkNodeCard";

const SINCE = "2026-12-08T16:42:00Z";

const pipeline = {
  name: "p",
  version: null,
  variables: {},
  nodes: [
    { id: "intake", name: "Intake", type: "agent", inputs: [], outputs: [], interactive: false },
    { id: "grill", name: "Grill", type: "agent", inputs: [], outputs: [], interactive: true },
  ],
  edges: [],
} as unknown as EditorPipelineDef;

function run(setAside?: Partial<SetAside>): RunState {
  const node = (id: string, status: string, set_aside?: boolean) => ({
    node_id: id,
    status,
    iter: 1,
    started_at: null,
    completed_at: null,
    ...(set_aside ? { set_aside } : {}),
  });
  return {
    run_id: "r1",
    status: "awaiting_user",
    nodes: { intake: node("intake", "completed"), grill: node("grill", "awaiting_user", true) },
    edges: [],
    node_defs: [],
    ...(setAside ? { set_aside: { since: SINCE, runner_name: "aws-1", phase: "set_aside", ...setAside } } : {}),
  } as unknown as RunState;
}

function dataOf(state: RunState, id: string): EditNodeData {
  return deriveEditNodes(pipeline, state).find((n) => n.id === id)!.data as EditNodeData;
}

describe("a node of a Run set aside, on the canvas", () => {
  it("carries the set-aside line, its tooltip saying when and where its place went", () => {
    const data = dataOf(run({}), "grill");
    expect(data.setAside?.tip).toBe(`Set aside at ${clockOf(SINCE)} · its place on aws-1 given back · an answer resumes it`);
    expect(dataOf(run({}), "intake").setAside).toBeUndefined();
  });

  it("still shows it while the Run waits for a Runner, and drops it once its Reprise is under way", () => {
    expect(dataOf(run({ phase: "waiting" }), "grill").setAside).toBeDefined();
    expect(dataOf(run({ phase: "resuming", resuming_on: "aws-1" }), "grill").setAside).toBeUndefined();
    expect(dataOf(run(), "grill").setAside).toBeUndefined();
  });

  it("reads « set aside · awaiting you » on the card", () => {
    render(<WorkNodeCard data={dataOf(run({}), "grill")} />);
    const line = screen.getByTestId("node-set-aside");
    expect(line.textContent).toBe("set aside · awaiting you");
    expect(line.className).toBe("cv-n__budget");
    expect(line.getAttribute("title")).toContain("an answer resumes it");
  });

  it("draws no line on a node of a Run on its Runner", () => {
    render(<WorkNodeCard data={dataOf(run(), "grill")} />);
    expect(screen.queryByTestId("node-set-aside")).toBeNull();
  });
});
