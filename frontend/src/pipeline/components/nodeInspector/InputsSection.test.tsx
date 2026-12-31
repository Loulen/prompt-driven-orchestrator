import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { PortDef } from "../../../shared/generated/PortDef";
import { serializePipeline } from "../../../lib/serializePipeline";
import type { EditorNodeDef, EditorPipelineDef } from "../../model/pipeline";
import { useEditStore } from "../../store/editStore";
import NodeConfigView from "../NodeConfigView";
import NodeInspector from "../NodeInspector";

vi.mock("../../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));
vi.mock("../../../settings/api/settings", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchSettings: vi.fn().mockResolvedValue({ skills: [] }),
  fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
  fetchLibrary: vi.fn().mockResolvedValue([]),
}));
vi.mock("../../../settings/api/agentProfiles", async () => await import("../../../settings/api/settings"));
vi.mock("../../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../workspace/api/projects")>()),
  fetchProjects: vi.fn().mockResolvedValue([]),
}));

const node = (id: string, output: string, inputs: PortDef[] = []) =>
  ({ id, name: id[0].toUpperCase() + id.slice(1), type: "script", inputs, outputs: [{ name: output }], interactive: false }) as EditorNodeDef;

/** `Build` reads `spec`, behind a condition, and `notes`, which always comes. */
function pickAndBuild(inputs: PortDef[] = []): EditorPipelineDef {
  return {
    name: "pick-and-build",
    version: "",
    variables: {},
    nodes: [node("pick", "spec"), node("notes", "notes"), node("build", "code", inputs)],
    edges: [
      { source: { node: "pick", port: "spec" }, target: { node: "build", port: "spec" }, when: { kind: { eq: "feature" } } },
      { source: { node: "notes", port: "notes" }, target: { node: "build", port: "notes" } },
    ],
  };
}

function open(pipeline: EditorPipelineDef, scope: "repo" | "run" = "repo") {
  useEditStore.setState({
    openTabs: [{ id: "p", scope, pipeline, prompts: {}, diagnostics: [], dirty: false, externalDirty: false }],
    activeTabId: "p",
    history: {},
    selection: { kind: "node", id: "build" },
  });
}

const store = () => useEditStore.getState();
const shown = () => store().openTabs[0].pipeline;
const question = (input: string) => screen.queryByRole("radiogroup", { name: `If it never comes: ${input}` });
const answer = (input: string) => within(question(input)!).getByRole("radio", { checked: true }).textContent;
const inspect = (readOnly = false) => render(<NodeInspector libraryEntries={[]} onLibraryChanged={() => {}} readOnly={readOnly} />);

beforeEach(() => open(pickAndBuild()));

describe("the question « If it never comes »", () => {
  it("shows on the input that may never come only, « Start without it » by default", () => {
    inspect();
    expect(answer("spec")).toBe("Start without it");
    expect(question("notes")).toBeNull();
  });

  it("writes `required: true`, then removes the field, the edges left alone", async () => {
    const before = shown();
    const user = userEvent.setup();
    inspect();

    await user.click(screen.getByRole("radio", { name: "Skip this node" }));
    expect(answer("spec")).toBe("Skip this node");
    expect(shown().nodes[2].inputs).toMatchObject([{ name: "spec", required: true }]);
    expect(shown().edges).toEqual(before.edges);
    expect(store().openTabs[0].dirty).toBe(true);

    await user.click(screen.getByRole("radio", { name: "Start without it" }));
    expect(answer("spec")).toBe("Start without it");
    expect(serializePipeline(shown())).toBe(serializePipeline(before));
  });

  it("gives back the declarations it found once each answer is back to the saved one", async () => {
    const served = (name: string): PortDef => ({ name, port_type: "markdown", frontmatter: null, required: true });
    const saved = pickAndBuild([served("spec"), served("notes")]);
    open(saved);
    const user = userEvent.setup();
    inspect();
    for (const choice of ["Start without it", "Skip this node"]) {
      await user.click(within(question("spec")!).getByRole("radio", { name: choice }));
    }
    expect(shown()).toEqual(saved);
  });

  it("goes back with Undo and comes again with Redo", async () => {
    inspect();
    await userEvent.click(screen.getByRole("radio", { name: "Skip this node" }));
    store().undo();
    expect(shown()).toEqual(pickAndBuild());
    store().redo();
    expect(shown().nodes[2].inputs).toMatchObject([{ name: "spec", required: true }]);
  });

  it("is answered from the keyboard", async () => {
    const user = userEvent.setup();
    inspect();
    within(question("spec")!).getByRole("radio", { checked: true }).focus();
    await user.keyboard("{ArrowRight}");
    expect(answer("spec")).toBe("Skip this node");
    expect(screen.getByRole("radio", { name: "Skip this node" })).toHaveFocus();
    await user.keyboard("{ArrowLeft}");
    expect(answer("spec")).toBe("Start without it");
  });

  it("always shows on an input the pipeline says is required", () => {
    open(pickAndBuild([{ name: "notes", required: true }]));
    inspect();
    expect(answer("notes")).toBe("Skip this node");
  });

  it("is read, not changed, on an archived Run", async () => {
    open(pickAndBuild([{ name: "spec", required: true }]), "run");
    inspect(true);
    expect(answer("spec")).toBe("Skip this node");
    for (const radio of within(question("spec")!).getAllByRole("radio")) expect(radio).toBeDisabled();
    expect(question("spec")).toHaveAttribute("aria-disabled", "true");
  });

  it("is read, not changed, in the Config of a followed Run, beside the inputs", () => {
    open(pickAndBuild([{ name: "spec", required: true }]), "run");
    render(<NodeConfigView />);
    expect(screen.getByTestId("pooled-input-spec")).toHaveTextContent("Pick");
    expect(screen.getByTestId("pooled-input-notes")).toHaveTextContent("Notes");
    expect(screen.queryByRole("button", { name: /Delete input source/ })).toBeNull();
    expect(answer("spec")).toBe("Skip this node");
    for (const radio of within(question("spec")!).getAllByRole("radio")) expect(radio).toBeDisabled();
  });

  it("is changed in « Edit for this run »", async () => {
    open(pickAndBuild(), "run");
    inspect();
    await userEvent.click(screen.getByRole("radio", { name: "Skip this node" }));
    expect(serializePipeline(shown())).toContain("{ name: spec, required: true }");
  });
});
