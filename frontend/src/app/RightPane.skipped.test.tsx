import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import type { ComponentProps } from "react";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { NodeState } from "../shared/generated/NodeState";
import type { RunBranches } from "../shared/generated/RunBranches";
import type { RunState } from "../shared/generated/RunState";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";

const BRANCHES = {
  edges: [
    {
      source_node: "pick", source_ports: ["spec"], target_node: "build", target_port: "spec", waits_for: [],
      laps: [{ lap: null, outcome: "not_taken", forced: false, read: [{ field: "kind", value: "chore" }], reason: null }],
    },
  ],
} as RunBranches;

vi.mock("../run/store/useRunBranches", () => ({ useRunBranches: () => ({ branches: BRANCHES, failed: false, retry: () => {} }) }));
vi.mock("../run/components/NodeDetailPanel", () => ({ default: ({ skipReason }: { skipReason?: string }) => <p data-testid="why">{skipReason}</p> }));
vi.mock("../pipeline/components/NodeConfigView", () => ({ default: () => null }));

const { default: RightPane } = await import("./RightPane");

const build = {
  node_id: "build", status: "skipped", iter: 1,
  skip_reason: "required input 'spec' of 'build' is unreachable: every edge feeding it is dead (its producing branch was not taken)",
} as unknown as NodeState;
const run = {
  run_id: "r1", status: "completed", nodes: { build }, edges: [{ source_node: "pick", source_port: "spec", target_node: "build", target_port: "spec" }],
  node_defs: [{ id: "pick", name: "Pick", node_type: "script" }, { id: "build", name: "Build", node_type: "script" }],
} as unknown as RunState;
const edges = [{ source: { node: "pick", port: "spec" }, target: { node: "build", port: "spec" } }] as EdgeDef[];
const tab = {
  id: "__run__r1", scope: "run", runId: "r1", prompts: {}, diagnostics: [], dirty: false, externalDirty: false,
  pipeline: { name: "p", version: "", variables: {}, edges, nodes: [{ id: "build", name: "Build", type: "script", inputs: [], outputs: [] }] },
} as unknown as OpenPipeline;

function pane(props: Partial<ComponentProps<typeof RightPane>>) {
  const given = { selectedRun: run, runNode: build, editTab: null, selectedNodeId: null, libraryEntries: [], ...props };
  return render(<RightPane {...(given as unknown as ComponentProps<typeof RightPane>)} />);
}

const WHY = 'Required input "spec" never comes: the branch from Pick was not taken (kind = chore).';

describe("the panel of a node skipped for want of a required input", () => {
  afterEach(() => useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null } }));

  it("names the input and the branch not taken, on the canvas of the Run", () => {
    useEditStore.setState({ openTabs: [tab], activeTabId: tab.id, selection: { kind: "node", id: "build" } });
    pane({ paneOwner: "editTab", editTab: tab });
    expect(screen.getByTestId("why")).toHaveTextContent(WHY);
  });

  it("says the same without the pipeline of the Run on screen", () => {
    pane({ paneOwner: "none" as never, selectedNodeId: "build" });
    expect(screen.getByTestId("why")).toHaveTextContent(WHY);
  });
});
