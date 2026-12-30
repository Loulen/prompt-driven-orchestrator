/** CORE-628: the wait banner of a node leads to its newest page, on its latest iteration only. */
import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { ListedPageMount } from "../../../platform/api/pages";

vi.mock("../../../platform/api/pages", () => ({ fetchPageMounts: vi.fn().mockResolvedValue([]) }));

const { default: NodeBanners } = await import("./NodeBanners");

const node = {
  node_id: "ask",
  status: "awaiting_user",
  iter: 2,
  started_at: "2026-12-21T10:00:00Z",
  completed_at: null,
  failure_reason: null,
  frontmatter_retries: 0,
  iterations: [],
  awaiting: { cause: "declared", message: "Which one?", since: "2026-12-21T10:00:00Z" },
} as unknown as NodeState;

const grilling: ListedPageMount = {
  name: "grilling",
  directory: "/srv/grilling",
  run_id: "r1",
  node_id: "ask",
  created_at: "2026-12-21T10:00:00Z",
  owner: null,
  project_id: null,
  guide: null,
};

function banners(selectedIter: number) {
  return (
    <NodeBanners
      node={node}
      selectedIter={selectedIter}
      selectedIterStatus="awaiting_user"
      completionReleased={false}
      nodeAwaitsOnLatestIter={selectedIter === node.iter}
      terminalLive
      terminalSpectating={false}
      killStale={() => {}}
      restartIteration={() => {}}
      retry={() => {}}
      reopen={() => {}}
      refused={{} as never}
      runId="r1"
      latestPage={grilling}
    />
  );
}

describe("the wait banner and the node's pages", () => {
  it("opens the newest page on the latest iteration's wait", () => {
    render(banners(2));
    expect(screen.getByTestId("awaiting-open-page")).toHaveTextContent("Open grilling");
  });

  it("does not on an older iteration's wait", () => {
    render(banners(1));
    expect(screen.getByTestId("awaiting-banner")).toBeInTheDocument();
    expect(screen.queryByTestId("awaiting-open-page")).toBeNull();
  });
});
