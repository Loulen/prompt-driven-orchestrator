/**
 * CORE-81: the tab bar of a node's lower pane always shows, I/O first and
 * Transcript next to it; the Transcript tab follows the iteration on screen.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../../shared/generated/NodeState";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

vi.mock("../../../shared/extensions/catalogue", () => ({
  useDetailTabs: () => ({ tabs: [], context: {} }),
}));
vi.mock("../../api/transcript", () => ({
  fetchTranscriptPage: vi.fn().mockResolvedValue({
    available: true,
    harness: "claude",
    entries: [{ kind: "message", index: 0, speaker: "prompt", text: "Hello agent" }],
    total: 1,
    messages: 1,
    tool_calls: 0,
  }),
  fetchToolCallDetail: vi.fn(),
}));

const { default: DetailsPane } = await import("./DetailsPane");
const { fetchTranscriptPage } = await import("../../api/transcript");

const node: NodeState = {
  frontmatter_retries: 0,
  node_id: "worker",
  status: "running",
  iter: 2,
  started_at: "2026-01-01T00:00:00Z",
  completed_at: null,
  failure_reason: null,
  iterations: [],
} as unknown as NodeState;

function Pane({ tab, onSelectTab }: { tab: string; onSelectTab: (t: string) => void }) {
  return (
    <DetailsPane
      node={node}
      runId="r1"
      showOrchestration={false}
      detailTab={tab}
      onSelectTab={onSelectTab}
      childCounts={{ total: 0, running: 0, awaiting: 0, failed: 0, done: 0 } as never}
      nodeChildren={[]}
      inputs={[]}
      outputs={[]}
      prompt={{ text: null, missing: false }}
      onOpenFile={() => {}}
      selectedIter={2}
      onSelectIter={() => {}}
      iterLive
    />
  );
}

describe("DetailsPane tabs", () => {
  it("shows I/O and Transcript for a plain node", () => {
    const onSelectTab = vi.fn();
    render(<Pane tab="io" onSelectTab={onSelectTab} />);
    expect(screen.getByTestId("detail-tabs")).toBeTruthy();
    expect(screen.getByTestId("detail-tab-io").dataset.active).toBe("true");
    expect(screen.getByTestId("detail-tab-transcript").textContent).toBe("Transcript");
    expect(screen.queryByTestId("detail-tab-orchestration")).toBeNull();
    fireEvent.click(screen.getByTestId("detail-tab-transcript"));
    expect(onSelectTab).toHaveBeenCalledWith("transcript");
  });

  it("mounts the Transcript of the iteration on screen", async () => {
    render(<Pane tab="transcript" onSelectTab={() => {}} />);
    expect(screen.getByTestId("detail-tab-transcript").dataset.active).toBe("true");
    expect(await screen.findByText("Hello agent")).toBeTruthy();
    expect(fetchTranscriptPage).toHaveBeenCalledWith("r1", "worker", 2, 0, 50);
    expect(screen.getByTestId("transcript-live")).toBeTruthy();
  });
});

describe("DetailsPane properties (CORE-378)", () => {
  function Props({ n, selectedIter }: { n: NodeState; selectedIter: number }) {
    return (
      <DetailsPane
        node={n}
        runId="r1"
        showOrchestration={false}
        detailTab="io"
        onSelectTab={() => {}}
        childCounts={{ total: 0, running: 0, awaiting: 0, failed: 0, done: 0 } as never}
        nodeChildren={[]}
        inputs={[]}
        outputs={[]}
        prompt={{ text: null, missing: false }}
        onOpenFile={() => {}}
        selectedIter={selectedIter}
        onSelectIter={() => {}}
        iterLive={false}
      />
    );
  }

  const done = {
    ...node,
    status: "completed",
    iter: 2,
    started_at: "2026-01-01T02:00:00Z",
    completed_at: "2026-01-01T02:30:00Z",
    iterations: [
      { iter: 1, status: "completed", started_at: "2026-01-01T01:00:00Z", completed_at: "2026-01-01T01:20:00Z" },
      { iter: 2, status: "completed", started_at: "2026-01-01T02:00:00Z", completed_at: "2026-01-01T02:30:00Z" },
    ],
  } as unknown as NodeState;

  it("dates the start and the end of the iteration on show, in Dates relatives", () => {
    render(<Props n={done} selectedIter={1} />);
    expect(screen.getByTestId("node-started")).toHaveAttribute("datetime", "2026-01-01T01:00:00Z");
    expect(screen.getByTestId("node-ended")).toHaveAttribute("datetime", "2026-01-01T01:20:00Z");
  });

  // CORE-684: the node's own dates are then the lap before's.
  it.each(["interrupted", "waiting"])("has no date for a lap that never started (%s)", (status) => {
    const n = { ...done, status, iter: 3 } as unknown as NodeState;
    render(<Props n={n} selectedIter={3} />);
    expect(screen.queryByTestId("node-started")).toBeNull();
    expect(screen.queryByTestId("node-ended")).toBeNull();
  });

  it("has no end for an iteration still at work", () => {
    render(<Props n={node} selectedIter={2} />);
    expect(screen.getByTestId("node-started")).toHaveAttribute("datetime", "2026-01-01T00:00:00Z");
    expect(screen.queryByTestId("node-ended")).toBeNull();
  });

  // CORE-527: a Restart throttled at the Cap leaves the row `running`.
  it("reads Waiting, with no session, for a node waiting after a throttled Restart", () => {
    const waiting = {
      ...node,
      status: "waiting",
      iter: 1,
      iterations: [{ iter: 1, status: "running", started_at: "2026-01-01T00:00:00Z", completed_at: null }],
    } as unknown as NodeState;
    render(<Props n={waiting} selectedIter={1} />);
    const props = screen.getByTestId("node-properties");
    expect(props).toHaveTextContent("Waiting");
    expect(props).not.toHaveTextContent("Running");
    expect(props).not.toHaveTextContent("pdo-r1-worker-iter-1");
  });
});

describe("DetailsPane, the pages the node mounted (CORE-628)", () => {
  const page = {
    name: "grilling",
    directory: "/srv/grilling",
    run_id: "r1",
    node_id: "worker",
    created_at: "2026-12-21T10:00:00Z",
    owner: null,
    project_id: null,
    guide: null,
  };
  const live = [
    {
      name: "progress",
      port_type: "markdown",
      declared: true,
      path: "worker/iter-2/live/progress.md",
      files: [],
      schema_warnings: [],
      updated_at: null,
    },
  ] as never;
  it("sit under the Live artifacts, above the Properties", () => {
    render(
      <DetailsPane
        node={node}
        runId="r1"
        showOrchestration={false}
        detailTab="io"
        onSelectTab={() => {}}
        childCounts={{ total: 0, running: 0, awaiting: 0, failed: 0, done: 0 } as never}
        nodeChildren={[]}
        inputs={[]}
        outputs={[]}
        live={live}
        pages={[page]}
        prompt={{ text: null, missing: false }}
        onOpenFile={() => {}}
        selectedIter={2}
        onSelectIter={() => {}}
        iterLive
      />,
    );
    const sections = [...document.querySelectorAll("[data-testid='live-section'], [data-testid='node-pages-section'], [data-testid='node-properties']")];
    expect(sections.map((s) => s.getAttribute("data-testid"))).toEqual(["live-section", "node-pages-section", "node-properties"]);
    expect(screen.getByTestId("node-page-row")).toHaveAttribute("data-page", "grilling");
  });

  it("show nothing more for a node without a page", () => {
    render(<Pane tab="io" onSelectTab={() => {}} />);
    expect(screen.queryByTestId("node-pages-section")).toBeNull();
  });
});
