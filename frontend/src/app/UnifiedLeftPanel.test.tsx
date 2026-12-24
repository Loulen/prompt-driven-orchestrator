
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import UnifiedLeftPanel from "./UnifiedLeftPanel";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { TriggerListEntry } from "../shared/generated/TriggerListEntry";
import type { Project } from "../workspace/model/project";
import type { ProjectsEntry } from "../workspace/model/projectsSettings";
import type { DeletedProject } from "../shared/generated/DeletedProject";
import type { LibraryPipelineEntry } from "../pipeline/api/libraryPipelines";
import { ApiError } from "../shared/http/client";
import { createPipeline, deletePipeline, fetchPipelines, renamePipeline } from "../pipeline/api/pipelines";
import { importPipelineDocument } from "../pipeline/api/document";
import { importWorkflow } from "../pipeline/api/library";
import { useEditStore } from "../pipeline/store/editStore";
import { legacyScope } from "../test/legacy";

const mockCreatePipeline = vi.mocked(createPipeline);
const mockRenamePipeline = vi.mocked(renamePipeline);
const mockDeletePipeline = vi.mocked(deletePipeline);
const mockFetchPipelines = vi.mocked(fetchPipelines);
const mockImportWorkflow = vi.mocked(importWorkflow);
const mockImportPipelineDocument = vi.mocked(importPipelineDocument);
const originalOpenPipeline = useEditStore.getState().openPipeline;

vi.mock("../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));

vi.mock("../settings/api/settings", () => ({
  // The real error class: the component narrows on `instanceof` to tell a name
  // collision from anything else, so a stand-in `Error` would not be the test.
  ApiError: class ApiError extends Error {
    readonly status?: number;
    constructor(message: string, opts: { status?: number } = {}) {
      super(message);
      this.name = "ApiError";
      this.status = opts.status;
    }
  },
  forgetRun: vi.fn().mockResolvedValue(undefined),
  renamePipeline: vi.fn().mockResolvedValue({ ok: true }),
  createPipeline: vi.fn().mockResolvedValue({ id: "new-pipe", scope: "repo", path: "/tmp" }),
  duplicatePipeline: vi.fn().mockResolvedValue({ id: "copy", scope: "instance", path: "/tmp" }),
  importPipelineDocument: vi
    .fn()
    .mockResolvedValue({ id: "imported", scope: "instance", path: "/tmp", warnings: [] }),
  importWorkflow: vi.fn().mockResolvedValue({ id: "workflow", scope: "instance", warnings: [] }),
  deleteLibraryPipeline: vi.fn().mockResolvedValue(undefined),
  duplicateLibraryPipeline: vi
    .fn()
    .mockResolvedValue({ id: "x-copy", scope: "user", entry: null }),
  deletePipeline: vi.fn().mockResolvedValue(undefined),
  deleteTrigger: vi.fn().mockResolvedValue(undefined),
  fetchPipelines: vi.fn().mockResolvedValue([]),
  fetchPipeline: vi.fn().mockResolvedValue({
    scope: "library",
    pipeline: { name: "simple-bugfix", version: "1.0", variables: {}, nodes: [], edges: [] },
    prompts: {},
    diagnostics: [],
  }),
  fetchSettings: vi.fn().mockResolvedValue({}),
  fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
}));
// The agentic profiles' API answers with the mock of `../settings/api/settings` too.
vi.mock("../settings/api/agentProfiles", async () => await import("../settings/api/settings"));
// The run context's API answers with the mock of `../settings/api/settings`.
vi.mock("../run/api/runs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../settings/api/settings")),
  fetchArchivedRuns: vi.fn().mockResolvedValue({ runs: [], total: 0 }),
}));
// The trigger context's API answers with the mock of `../settings/api/settings` above.
vi.mock("../trigger/api/triggers", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../settings/api/settings")),
}));
// The pipeline context's API answers with the mock of `../settings/api/settings` above.
vi.mock("../pipeline/api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../settings/api/settings")),
}));
vi.mock("../pipeline/api/document", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../settings/api/settings")),
}));
vi.mock("../pipeline/api/library", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../settings/api/settings")),
}));
vi.mock("../pipeline/api/libraryPipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../settings/api/settings")),
}));

vi.mock("../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../workspace/api/projects")>()),
  fetchProjects: vi.fn().mockResolvedValue([]),
}));

describe("portable pipeline import", () => {
  it("opens in PDO mode with a paste surface by default", async () => {
    render(
      <UnifiedLeftPanel
        runs={[]}
        selectedRunId={null}
        onSelectRun={() => {}}
        onNewRun={() => {}}
        libraryPipelines={[]}
        onLibraryPipelinesChanged={() => {}}
      />,
    );
    await userEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await userEvent.click(screen.getByTestId("import-workflow-button"));

    expect(screen.getByText("Import a pipeline")).toBeInTheDocument();
    expect(screen.getByTestId("import-mode-pdo")).toHaveClass("font-medium");
    expect(screen.getByTestId("import-mode-pdo")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("import-mode-claude")).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByTestId("pipeline-document-input")).toBeInTheDocument();
  });

  it("offers to switch modes for a partial Claude workflow header", async () => {
    render(
      <UnifiedLeftPanel
        runs={[]}
        selectedRunId={null}
        onSelectRun={() => {}}
        onNewRun={() => {}}
      />,
    );
    await userEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await userEvent.click(screen.getByTestId("import-workflow-button"));
    fireEvent.change(screen.getByTestId("pipeline-document-input"), {
      target: { value: "export default {\n  meta: {\n    name: 'Review'" },
    });

    expect(screen.getByText(/looks like a Claude Code workflow/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Import" })).toBeDisabled();
  });

  it("opens a successful Claude import even when translation warnings remain", async () => {
    const openPipeline = vi.fn().mockResolvedValue(undefined);
    useEditStore.setState({ openPipeline });
    mockImportWorkflow.mockResolvedValue({
      id: "workflow-with-warnings",
      scope: "instance",
      warnings: ["parallel branch was flattened"],
    });

    render(
      <UnifiedLeftPanel
        runs={[]}
        selectedRunId={null}
        onSelectRun={() => {}}
        onNewRun={() => {}}
        libraryPipelines={[]}
        onLibraryPipelinesChanged={() => {}}
      />,
    );
    await userEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await userEvent.click(screen.getByTestId("import-workflow-button"));
    await userEvent.click(screen.getByTestId("import-mode-claude"));
    fireEvent.change(screen.getByTestId("workflow-file-input"), {
      target: {
        files: [new File(["pipeline('Review')"], "review.js", { type: "text/javascript" })],
      },
    });
    await userEvent.click(await screen.findByRole("button", { name: "Import" }));

    await waitFor(() => expect(openPipeline).toHaveBeenCalledWith("workflow-with-warnings"));
    expect(screen.getByText("parallel branch was flattened")).toBeInTheDocument();
  });

  // A PDO document carrying a prompt for a node it no longer defines is
  // a leftover, not a corruption: the import goes through and says what it
  // dropped, instead of the 400 that used to strand the user on the destination
  // machine with an opaque node id and a YAML textarea.
  it("opens a PDO import that dropped a stale prompt, and names what it dropped", async () => {
    const openPipeline = vi.fn().mockResolvedValue(undefined);
    useEditStore.setState({ openPipeline });
    mockImportPipelineDocument.mockResolvedValue({
      id: "document-with-warnings",
      scope: "instance",
      path: "/tmp/document-with-warnings.yaml",
      warnings: ["prompts.FBKE6BhH: no such node in the document — prompt ignored"],
    });

    render(
      <UnifiedLeftPanel
        runs={[]}
        selectedRunId={null}
        onSelectRun={() => {}}
        onNewRun={() => {}}
        libraryPipelines={[]}
        onLibraryPipelinesChanged={() => {}}
      />,
    );
    await userEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await userEvent.click(screen.getByTestId("import-workflow-button"));
    fireEvent.change(screen.getByTestId("pipeline-document-input"), {
      target: { value: "pdo_pipeline: 1\npipeline: {}\n" },
    });
    await userEvent.click(await screen.findByRole("button", { name: "Import" }));

    await waitFor(() => expect(openPipeline).toHaveBeenCalledWith("document-with-warnings"));
    expect(screen.getByTestId("import-workflow-warnings")).toHaveTextContent(
      "prompts.FBKE6BhH",
    );
    expect(screen.getByText(/Imported with 1 warning:/)).toBeInTheDocument();
  });

  // #673 / ADR-0062: the skills sidecar picked beside the YAML travels as base64
  // in the same import request, and the bank is told to refresh afterwards so
  // the missing-skill warnings disappear (FP step 3).
  it("sends the skills sidecar with the document and refreshes the bank", async () => {
    const openPipeline = vi.fn().mockResolvedValue(undefined);
    useEditStore.setState({ openPipeline });
    mockImportPipelineDocument.mockResolvedValue({
      id: "with-skills",
      scope: "instance",
      path: "/tmp/with-skills.yaml",
      warnings: [],
    });
    const skillsChanged = vi.fn();
    window.addEventListener("pdo:skills-changed", skillsChanged);

    render(
      <UnifiedLeftPanel
        runs={[]}
        selectedRunId={null}
        onSelectRun={() => {}}
        onNewRun={() => {}}
        libraryPipelines={[]}
        onLibraryPipelinesChanged={() => {}}
      />,
    );
    await userEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await userEvent.click(screen.getByTestId("import-workflow-button"));
    expect(screen.getByText("no skills sidecar")).toBeInTheDocument();

    const yaml = new File(["pdo_pipeline: 1\npipeline: {}\n"], "with-skills.pdo.yaml", {
      type: "application/yaml",
    });
    const zip = new File([new Uint8Array([0x50, 0x4b, 0x05, 0x06])], "with-skills.skills.zip", {
      type: "application/zip",
    });
    await userEvent.upload(screen.getByTestId("pipeline-document-files"), [yaml, zip]);

    expect(await screen.findByTestId("skills-sidecar-chip")).toHaveTextContent(
      "with-skills.skills.zip",
    );
    await waitFor(() =>
      expect(screen.getByTestId("pipeline-document-input")).toHaveValue(
        "pdo_pipeline: 1\npipeline: {}\n",
      ),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Import" }));

    await waitFor(() =>
      expect(mockImportPipelineDocument).toHaveBeenCalledWith(
        "pdo_pipeline: 1\npipeline: {}\n",
        btoa(String.fromCharCode(0x50, 0x4b, 0x05, 0x06)),
      ),
    );
    await waitFor(() => expect(openPipeline).toHaveBeenCalledWith("with-skills"));
    expect(skillsChanged).toHaveBeenCalled();
    window.removeEventListener("pdo:skills-changed", skillsChanged);
  });

  it("removes a picked sidecar and imports the document alone", async () => {
    useEditStore.setState({ openPipeline: vi.fn().mockResolvedValue(undefined) });
    mockImportPipelineDocument.mockResolvedValue({
      id: "alone",
      scope: "instance",
      path: "/tmp/alone.yaml",
      warnings: ["skills.1111: skill `tdd` is absent from the bank and from the sidecar"],
    });
    render(
      <UnifiedLeftPanel
        runs={[]}
        selectedRunId={null}
        onSelectRun={() => {}}
        onNewRun={() => {}}
        libraryPipelines={[]}
        onLibraryPipelinesChanged={() => {}}
      />,
    );
    await userEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await userEvent.click(screen.getByTestId("import-workflow-button"));
    const zip = new File([new Uint8Array([1, 2, 3])], "x.skills.zip", { type: "application/zip" });
    await userEvent.upload(screen.getByTestId("pipeline-document-files"), [zip]);
    await screen.findByTestId("skills-sidecar-chip");
    await userEvent.click(screen.getByRole("button", { name: "Remove the skills sidecar" }));
    expect(screen.getByText("no skills sidecar")).toBeInTheDocument();

    fireEvent.change(screen.getByTestId("pipeline-document-input"), {
      target: { value: "pdo_pipeline: 1\npipeline: {}\n" },
    });
    await userEvent.click(await screen.findByRole("button", { name: "Import" }));

    await waitFor(() =>
      expect(mockImportPipelineDocument).toHaveBeenCalledWith(
        "pdo_pipeline: 1\npipeline: {}\n",
        undefined,
      ),
    );
    expect(await screen.findByTestId("import-workflow-warnings")).toHaveTextContent("absent");
  });
});

const noop = () => {};

beforeEach(() => {
  vi.clearAllMocks();
  useEditStore.setState({
    openTabs: [],
    activeTabId: null,
    pipelines: [],
    openPipeline: originalOpenPipeline,
  });
});

function renderPanel({
  runs = [],
  libraryPipelines = [],
  selectedRunId = null,
  triggers,
  projects,
  deletedProjects,
  onOpenProjectSettings,
}: {
  runs?: RunListEntry[];
  libraryPipelines?: LibraryPipelineEntry[];
  selectedRunId?: string | null;
  triggers?: TriggerListEntry[];
  projects?: Project[];
  deletedProjects?: DeletedProject[];
  onOpenProjectSettings?: (entry?: ProjectsEntry) => void;
} = {}) {
  return render(
    <UnifiedLeftPanel
      runs={runs}
      selectedRunId={selectedRunId}
      onSelectRun={noop}
      onNewRun={noop}
      libraryPipelines={libraryPipelines}
      onLibraryPipelinesChanged={noop}
      triggers={triggers}
      projects={projects}
      deletedProjects={deletedProjects}
      onOpenProjectSettings={onOpenProjectSettings}
    />,
  );
}

describe("UnifiedLeftPanel three-tab strip", () => {
  it("renders Runs, Triggers and Library tabs", () => {
    renderPanel();
    expect(screen.getByRole("tab", { name: "Runs" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Triggers" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Pipelines" })).toBeInTheDocument();
  });

  it("defaults to the Runs tab", () => {
    renderPanel();
    expect(screen.getByText("No runs")).toBeInTheDocument();
    expect(within(screen.getByTestId("runs-empty")).getByRole("button", { name: "New run" })).toBeInTheDocument();
  });

  it("switches to the Triggers tab and shows its empty state", () => {
    renderPanel();
    fireEvent.click(screen.getByRole("tab", { name: "Triggers" }));
    expect(screen.getByText("No triggers")).toBeInTheDocument();
    expect(within(screen.getByTestId("triggers-empty")).getByRole("button", { name: "New trigger" })).toBeInTheDocument();
    // An icon, two words, one button: no sentence of explanation.
    expect(screen.queryByText(/on a schedule/i)).toBeNull();
  });

  it("renders trigger rows on the Triggers tab", () => {
    render(
      <UnifiedLeftPanel
        runs={[]}
        selectedRunId={null}
        onSelectRun={noop}
        onNewRun={noop}
        libraryPipelines={[]}
        onLibraryPipelinesChanged={noop}
        triggers={[
          { effective_repo: "",
            id: "trg-1",
            name: "Nightly audit",
            pipeline_id: "auditor",
            pipeline_name: "Auditor",
            input_template: "",
            variables: {},
            cron: "0 9 * * *",
            overlap_policy: "skip",
            auto_name: true,
            enabled: true,
          },
        ]}
      />,
    );
    fireEvent.click(screen.getByRole("tab", { name: "Triggers" }));
    expect(screen.getByText("Nightly audit")).toBeInTheDocument();
  });
});

/**
 * #822: the three left-panel targets a guided tour aims at. They are the contract
 * the tour tickets (#823-#825) build on — a rename must break a test here rather
 * than a tour step nobody runs until the day it matters. Behaviour is unchanged:
 * each assertion goes through the control and checks what it already did.
 */
describe("UnifiedLeftPanel — stable tour targets (#822)", () => {

  it("names the new-pipeline button and the name field of the modal it opens", async () => {
    renderPanel();
    fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));

    fireEvent.click(screen.getByTestId("new-pipeline-button"));

    const name = await screen.findByTestId("new-pipeline-name");
    fireEvent.change(name, { target: { value: "tutorial-interactive" } });
    expect(name).toHaveValue("tutorial-interactive");
    // Unchanged behaviour: the name gates Create.
    expect(screen.getByRole("button", { name: "Create" })).toBeEnabled();
  });
});

/**
 * #825 (FP iteration 2). A refused Create used to be swallowed whole: no message,
 * no error state, the Create button simply doing nothing. The ordinary way to
 * meet it is to replay the *First pipeline* tour on an instance where you kept
 * the pipeline it builds — the tour hard-codes the name, and every click is a
 * silent 409.
 */
describe("UnifiedLeftPanel — a refused pipeline creation", () => {
  async function createNamed(name: string) {
    renderPanel();
    fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    fireEvent.click(screen.getByTestId("new-pipeline-button"));
    fireEvent.change(await screen.findByTestId("new-pipeline-name"), { target: { value: name } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
  }

  it("says the name is taken, and keeps the dialog open to fix it", async () => {
    mockCreatePipeline.mockRejectedValueOnce(
      new ApiError("pipeline already exists", { status: 409 }),
    );

    await createNamed("tutorial-implement-test");

    const error = await screen.findByTestId("new-pipeline-error");
    expect(error).toHaveTextContent(/tutorial-implement-test already exists/i);
    expect(screen.getByTestId("new-pipeline-dialog")).toBeInTheDocument();
  });

  /** Anything else is quoted as the daemon phrased it, rather than paraphrased. */
  it("quotes any other refusal verbatim", async () => {
    mockCreatePipeline.mockRejectedValueOnce(
      new ApiError("the pipelines directory is read-only", { status: 500 }),
    );

    await createNamed("whatever");

    expect(await screen.findByTestId("new-pipeline-error")).toHaveTextContent(
      "the pipelines directory is read-only",
    );
  });

  /** Editing the name is the user answering the sentence, so it stops applying. */
  it("clears the message as soon as the name changes", async () => {
    mockCreatePipeline.mockRejectedValueOnce(
      new ApiError("pipeline already exists", { status: 409 }),
    );

    await createNamed("tutorial-implement-test");
    await screen.findByTestId("new-pipeline-error");

    fireEvent.change(screen.getByTestId("new-pipeline-name"), { target: { value: "other-name" } });
    expect(screen.queryByTestId("new-pipeline-error")).not.toBeInTheDocument();
  });
});

describe("UnifiedLeftPanel pipeline delete", () => {
  const libEntry: PipelineListEntry = {
    id: "simple-bugfix",
    name: "simple-bugfix",
    scope: legacyScope("library"),
    path: "/home/u/.pdo/library/pipelines/simple-bugfix.yaml",
    node_count: 3,
    modified: null,
    variables: {}, prompt_required: true, validation: { kind: "all" },
  };

  it("deletes the selected instance pipeline by id", async () => {
    mockFetchPipelines.mockResolvedValueOnce([libEntry]);

    renderPanel();
    fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));

    // Row renders once loadPipelines() resolves.
    await screen.findByText("simple-bugfix");

    fireEvent.click(screen.getByRole("button", { name: "Delete pipeline" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));

    await waitFor(() =>
      expect(mockDeletePipeline).toHaveBeenCalledWith("simple-bugfix", undefined),
    );
  });
});

// CONTEXT.md « Pipeline validé »: each row says who the launch forms offer it to.
describe("UnifiedLeftPanel pipeline validation indicator", () => {
  const row = (id: string, validation: PipelineListEntry["validation"]): PipelineListEntry => ({
    id,
    name: id,
    scope: "instance",
    path: `/home/u/.pdo/pipelines/${id}.yaml`,
    node_count: 2,
    modified: null,
    variables: {},
    prompt_required: true,
    validation,
  });

  it("shows « All », the Projet count, or the flask of a test pipeline", async () => {
    mockFetchPipelines.mockResolvedValueOnce([
      row("common", { kind: "all" }),
      row("team", { kind: "projects", project_ids: ["prj-a"] }),
      row("draft", { kind: "none" }),
    ]);

    renderPanel({ projects: [{ id: "prj-a", name: "Alpha", members: [] }] });
    fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await screen.findByText("draft");

    expect(screen.getByTestId("validation-indicator-common")).toHaveTextContent("All");
    expect(screen.getByTestId("validation-indicator-team")).toHaveAccessibleName(
      "Validated for: Alpha",
    );
    expect(screen.getByTestId("validation-indicator-draft")).toHaveAttribute(
      "data-validation",
      "none",
    );
  });
});

// #774 — a hover pencil on Pipelines-tab rows flips the name into an inline
// input; Enter commits through the store's renamePipeline action.
describe("UnifiedLeftPanel pipeline rename", () => {
  const entry: PipelineListEntry = { prompt_required: true, validation: { kind: "all" },
    id: "simple-bugfix",
    name: "simple-bugfix",
    scope: "instance",
    path: "/home/u/.pdo/pipelines/simple-bugfix.yaml",
    node_count: 3,
    modified: null,
    variables: {},
  };

  it("renders a rename pencil on a pipeline row", async () => {
    mockFetchPipelines.mockResolvedValueOnce([entry]);

    renderPanel();
    fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await screen.findByText("simple-bugfix");

    expect(screen.getByTestId("library-rename-button")).toBeInTheDocument();
  });

  it("commits the typed name through renamePipeline on Enter", async () => {
    mockFetchPipelines.mockResolvedValueOnce([entry]);

    renderPanel();
    fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await screen.findByText("simple-bugfix");

    fireEvent.click(screen.getByTestId("library-rename-button"));
    const input = screen.getByTestId("library-rename-input");
    expect(input).toHaveValue("simple-bugfix");

    fireEvent.change(input, { target: { value: "Renamed Pipeline" } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() =>
      expect(mockRenamePipeline).toHaveBeenCalledWith("simple-bugfix", "Renamed Pipeline"),
    );
  });

  it("swallows a refusal: the row stays under its current name", async () => {
    mockFetchPipelines.mockResolvedValueOnce([entry]);
    mockRenamePipeline.mockRejectedValueOnce(new Error("Cannot rename: collision"));

    renderPanel();
    fireEvent.click(screen.getByRole("tab", { name: "Pipelines" }));
    await screen.findByText("simple-bugfix");

    fireEvent.click(screen.getByTestId("library-rename-button"));
    const input = screen.getByTestId("library-rename-input");
    fireEvent.change(input, { target: { value: "Renamed Pipeline" } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => expect(mockRenamePipeline).toHaveBeenCalled());
    expect(screen.getByText("simple-bugfix")).toBeInTheDocument();
  });
});
