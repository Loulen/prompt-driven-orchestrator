/**
 * The context of the `node/config` sections (API 0.41): the skills of the
 * node's Node tier, on a template as edited and on a node of a Run, frozen at
 * spawn once it spawned, read-only.
 */

import { act, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ExtensionEntry } from "../../shared/generated/ExtensionEntry";
import type { NodeState } from "../../shared/generated/NodeState";
import type { NodeConfigContext, SectionProps } from "../../shared/extensions/contract";
import { hostReactMajor } from "../../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../../shared/extensions/store";
import { useEditStore } from "../store/editStore";
import type { EditorNodeDef } from "../model/pipeline";
import NodeInspector from "./NodeInspector";
import NodeConfigView from "./NodeConfigView";

vi.mock("../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));
vi.mock("../../settings/api/settings", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchSettings: vi.fn().mockResolvedValue({ skills: [] }),
  fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
  fetchLibrary: vi.fn().mockResolvedValue([]),
}));
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
vi.mock("../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/projects")>()),
  fetchProjects: vi.fn().mockResolvedValue([]),
}));

const EXTENSION: ExtensionEntry = {
  id: "trust",
  name: "Extension trust",
  version: "1.0.0",
  ui: {
    bundle_url: "/ext/trust/ui.js",
    react_major: hostReactMajor(),
    ui_module_major: null,
    contributions: [{ location: "node/config", id: "skills", label: "Skills seen", type: "section", component: "Skills" }],
    commands: [],
    locations: [],
  },
} as ExtensionEntry;

const contexts: NodeConfigContext[] = [];

function Skills({ context }: SectionProps<NodeConfigContext>) {
  contexts.push(context);
  return (
    <p data-testid="seen">
      {context.skills.length === 0 ? "no skill" : context.skills.map((s) => `${s.id}=${s.name}`).join(", ")}
      {context.readOnly ? " · read only" : " · editable"}
    </p>
  );
}

function seed(scope: "repo" | "run", skills: EditorNodeDef["skills"]) {
  const id = scope === "run" ? "__run__r1" : "p1";
  useEditStore.setState({
    openTabs: [
      {
        id,
        scope,
        ...(scope === "run" ? { runId: "r1" } : {}),
        pipeline: {
          name: "p1",
          version: "1.0",
          variables: {},
          nodes: [
            {
              id: "ship",
              name: "shipper",
              type: "agent",
              interactive: false,
              inputs: [],
              outputs: [{ name: "out" }],
              view: { x: 0, y: 0 },
              ...(skills ? { skills } : {}),
            },
          ],
          edges: [],
        },
        prompts: { ship: "Ship it." },
        diagnostics: [],
        dirty: false,
        externalDirty: false,
      },
    ],
    activeTabId: id,
    selection: { kind: "node", id: "ship" },
  });
}

function runNode(skills: NodeState["skills"]): NodeState {
  return {
    node_id: "ship",
    status: "running",
    iter: 1,
    started_at: null,
    completed_at: null,
    failure_reason: null,
    ...(skills ? { skills } : {}),
  } as NodeState;
}

beforeEach(() => {
  contexts.length = 0;
  resetExtensions();
  setBundleLoader(async () => ({ Skills }));
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) =>
      url === "/ext"
        ? new Response(JSON.stringify([EXTENSION]), { status: 200, headers: { "Content-Type": "application/json" } })
        : new Response("not found", { status: 404 }),
    ),
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
  resetExtensions();
});

const SHIPPER = { id: "trust/shipper", name: "shipper" };

describe("node/config on a template", () => {
  it("hands an empty list for a node without skill, editable", async () => {
    seed("repo", undefined);
    render(<NodeInspector libraryEntries={[]} onLibraryChanged={() => {}} />);
    await waitFor(() => expect(screen.getByTestId("seen")).toHaveTextContent("no skill · editable"));
    expect(contexts.at(-1)?.skills).toEqual([]);
  });

  it("follows the skills added to and removed from the node, without a reload", async () => {
    seed("repo", undefined);
    render(<NodeInspector libraryEntries={[]} onLibraryChanged={() => {}} />);
    await waitFor(() => expect(screen.getByTestId("seen")).toHaveTextContent("no skill"));

    act(() => useEditStore.getState().updateNode("ship", { skills: [SHIPPER] }));
    expect(screen.getByTestId("seen")).toHaveTextContent("trust/shipper=shipper · editable");
    expect(contexts.at(-1)?.skills).toEqual([SHIPPER]);

    act(() => useEditStore.getState().updateNode("ship", { skills: undefined }));
    expect(screen.getByTestId("seen")).toHaveTextContent("no skill");
  });
});

describe("node/config on a node of a Run", () => {
  it("hands the node's skills, read-only, before its NodeRun spawned (Edit for this run)", async () => {
    seed("run", [SHIPPER]);
    render(<NodeInspector libraryEntries={[]} onLibraryChanged={() => {}} runNode={runNode(undefined)} />);
    await waitFor(() => expect(screen.getByTestId("seen")).toHaveTextContent("trust/shipper=shipper · read only"));
  });

  it("hands the Node tier frozen at spawn in the read-only Config, never the coarser tiers", async () => {
    seed("run", [{ id: "other", name: "other" }]);
    render(
      <NodeConfigView
        runNode={runNode([
          { id: "pdo-interactive", name: "pdo-interactive", tiers: ["instance"] },
          { id: "trust/shipper", name: "shipper", tiers: ["run", "node"] },
        ])}
      />,
    );
    await waitFor(() => expect(screen.getByTestId("seen")).toHaveTextContent("trust/shipper=shipper · read only"));
    expect(contexts.at(-1)).toMatchObject({
      location: "node/config",
      entity: { kind: "node", id: "ship", name: "shipper" },
      readOnly: true,
      skills: [SHIPPER],
    });
  });

  it("hands the node's own skills in the Config of a node that has not spawned", async () => {
    seed("run", undefined);
    render(<NodeConfigView runNode={null} />);
    await waitFor(() => expect(screen.getByTestId("seen")).toHaveTextContent("no skill · read only"));
  });
});
