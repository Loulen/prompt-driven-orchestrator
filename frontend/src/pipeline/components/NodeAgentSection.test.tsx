import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import NodeAgentSection from "./NodeAgentSection";
import type { NodeState } from "../../shared/generated/NodeState";
import type { AgentProfile } from "../../shared/generated/AgentProfile";

const cheap = { id: "p-cheap", name: "cheap", harness: "claude", created_at: "", updated_at: "" } as AgentProfile;
const node = (extra: Partial<NodeState>) => ({ node_id: "n", status: "running", iter: 1, ...extra }) as NodeState;

describe("Inspector › Config › Agent (CORE-381)", () => {
  it("names the profile, the tier that supplied it and the frozen combination", () => {
    render(
      <NodeAgentSection
        node={node({
          harness: "claude",
          agent: { tier: "actor", profile_id: "p-cheap", model: "claude-haiku-5-5", effort: "high" },
        })}
        profiles={[cheap]}
      />,
    );
    expect(screen.getByTestId("node-config-agent-profile")).toHaveTextContent("cheap");
    const tier = screen.getByTestId("node-config-agent-tier");
    expect(tier).toHaveTextContent("Actor");
    expect(tier.title).toContain("[Actor]");
    expect(screen.getByTestId("node-config-agent-resolved")).toHaveTextContent("claude · claude-haiku-5-5 · high");
  });

  it("says Custom for a custom combination, nothing for a legacy harness-only tier", () => {
    const { unmount } = render(
      <NodeAgentSection node={node({ harness: "opencode", agent: { tier: "run", custom: true } })} profiles={[]} />,
    );
    expect(screen.getByTestId("node-config-agent-profile")).toHaveTextContent("Custom");
    unmount();
    render(<NodeAgentSection node={node({ harness: "opencode", agent: { tier: "project" } })} profiles={[]} />);
    expect(screen.getByTestId("node-config-agent-profile")).toHaveTextContent("—");
    expect(screen.getByTestId("node-config-agent-tier")).toHaveTextContent("Project");
  });

  it("reads back a NodeRun started before the tier was frozen with its harness alone", () => {
    render(<NodeAgentSection node={node({ harness: "opencode" })} profiles={[]} />);
    expect(screen.queryByTestId("node-config-agent-tier")).toBeNull();
    expect(screen.getByTestId("node-config-agent-resolved")).toHaveTextContent("opencode");
  });
});
