/**
 * CORE-522: the « Set up starter pipelines » window. Its seams: the projects,
 * branches, authorization and setup routes (mocked at their api modules), and
 * the Project modal (a stub that creates a Projet on a click).
 */
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../../../shared/http/client";
import type { Project } from "../../../workspace/model/project";
import type { PipelineListEntry } from "../../../shared/generated/PipelineListEntry";

const SHOP: Project = { id: "p-shop", name: "Acme shop", members: ["/code/acme-shop"], primary_repo: "/code/acme-shop" } as Project;
const BARE: Project = { id: "p-bare", name: "Bare", members: [] as string[] } as Project;
const BARE_FILLED: Project = { ...BARE, members: ["/home/me/code/picked"] } as Project;
const BILLING: Project = { id: "p-bill", name: "Billing", members: ["/code/billing-api", "/code/billing-web"] } as Project;

vi.mock("../../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchProjects: vi.fn(),
  addProjectMember: vi.fn(),
}));
vi.mock("../../../workspace/api/repos", async (importOriginal) => {
  const list = {
    branches: [{ name: "main", kind: "local", upstream: "origin/main", ahead: 0, behind: 0, last_commit_at: null, last_commit_subject: null, head: true }],
    last_fetch_at: null,
    fetch_error: null,
    default_source: { name: "origin/main", kind: "remote", local: "main", ahead_of_local: 0, last_commit_at: null, last_commit_subject: null },
  };
  return {
    ...(await importOriginal<object>()),
    listBranches: vi.fn(async () => list),
    fetchRemotes: vi.fn(async () => list),
    validateRepo: vi.fn(),
  };
});
// The explorer is a modal of its own (tested apart): here it picks at once.
vi.mock("../../../workspace/components/FsExplorerModal", () => ({
  default: ({ onPick, onClose }: { onPick: (path: string) => void; onClose: () => void }) => (
    <button
      type="button"
      data-testid="explorer-pick"
      onClick={() => {
        onPick("/home/me/code/picked");
        onClose();
      }}
    >
      pick
    </button>
  ),
}));
vi.mock("../../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  askAuthorization: vi.fn(),
}));
vi.mock("../../api/starterSetup", () => ({ setUpStarterPipelines: vi.fn() }));
// The Projet the Project modal stub saves.
let saved: Project = SHOP;
vi.mock("../../../workspace/components/ProjectEditModal", () => ({
  default: ({ onSaved, onClose }: { onSaved: (p: Project) => void; onClose: () => void }) => (
    <button
      type="button"
      data-testid="project-modal-save"
      onClick={() => {
        onSaved(saved);
        onClose();
      }}
    >
      save
    </button>
  ),
}));

const { fetchProjects, addProjectMember } = await import("../../../workspace/api/projects");
const { listBranches, validateRepo } = await import("../../../workspace/api/repos");
const { askAuthorization } = await import("../../../shared/authorization/api");
const { setUpStarterPipelines } = await import("../../api/starterSetup");
const { useEditStore } = await import("../../store/editStore");
const { useRunCreationRightsStore } = await import("../../../run/store/runCreationRightsStore");
const { UNKNOWN_RIGHTS } = await import("../../../run/model/runCreationRights");
const { default: StarterSetupModal } = await import("./StarterSetupModal");
const { default: StarterSetupHost } = await import("./StarterSetupHost");
const { openStarterSetup, useStarterSetup } = await import("../../store/starterSetup");

/** Every Operation allowed, but those whose resource and verb `deny` names. */
function rights(deny: string[] = []) {
  vi.mocked(askAuthorization).mockImplementation(async (questions) =>
    questions.map((q) =>
      deny.includes(`${q.resource}:${typeof q.verb === "string" ? q.verb : q.verb.action}`)
        ? { decision: "deny" as const, reason: "no", sentence: "Ask an administrator to create projects" }
        : { decision: "allow" as const },
    ),
  );
}

const submit = () => screen.getByTestId("starter-setup-submit");

/** Why « Set up » is held: greyed, its tooltip saying why. */
async function holdOf(): Promise<string> {
  const button = submit();
  expect(button).toHaveAttribute("aria-disabled", "true");
  fireEvent.pointerEnter(button);
  fireEvent.pointerMove(button);
  const text = (await screen.findByTestId("tooltip-content")).textContent ?? "";
  fireEvent.pointerLeave(button);
  return text;
}

beforeEach(() => {
  saved = SHOP;
  vi.mocked(fetchProjects).mockReset();
  vi.mocked(setUpStarterPipelines).mockReset();
  vi.mocked(addProjectMember).mockReset();
  vi.mocked(validateRepo).mockReset();
  vi.mocked(listBranches).mockClear();
  rights();
  useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [] });
  useEditStore.setState({ pipelines: [] });
  useStarterSetup.setState({ open: false });
});

describe("the Set up starter pipelines window", () => {
  it("says what the agent does and lists the five starters with their role", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([SHOP]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    expect(screen.getByText(/An agent reads your repository/)).toBeInTheDocument();
    const starters = screen.getByTestId("starter-setup-starters");
    for (const name of ["simple-conversation", "simple-bugfix", "pr-review", "implement-loop", "grill-orchestrate"]) {
      expect(starters).toHaveTextContent(name);
    }
    expect(starters).toHaveTextContent("Implement a ticket: TDD, review, agentic tests");
    await screen.findByTestId("starter-setup-repo");
  });

  it("preselects a single Project, shows its primary repository and launches on its default branch", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([SHOP]);
    vi.mocked(setUpStarterPipelines).mockResolvedValue({ run_id: "run-1" });
    const onCreated = vi.fn();
    render(<StarterSetupModal onClose={vi.fn()} onCreated={onCreated} />);
    expect(await screen.findByTestId("starter-setup-repo")).toHaveTextContent("acme-shop");
    expect(screen.getByTestId("project-combobox")).toHaveTextContent("Acme shop");
    await waitFor(() => expect(submit()).not.toHaveAttribute("aria-disabled"));
    expect(listBranches).toHaveBeenCalledWith("/code/acme-shop");
    fireEvent.click(submit());
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith("run-1"));
    expect(setUpStarterPipelines).toHaveBeenCalledWith({ project_id: "p-shop", source_branch: "origin/main" });
  });

  it("asks to pick a Project among several, then reads the first member without a chosen primary", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([SHOP, BILLING]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    await screen.findByTestId("project-combobox");
    expect(await holdOf()).toBe("Pick a project");
    fireEvent.click(screen.getByTestId("project-combobox"));
    const billing = (await screen.findAllByTestId("project-option")).find((o) => o.dataset.projectId === "p-bill")!;
    fireEvent.mouseDown(billing);
    expect(await screen.findByTestId("starter-setup-repo")).toHaveTextContent("billing-api");
  });

  it("with no Project, offers New project; the Projet created is chosen and the focus lands on Set up", async () => {
    vi.mocked(fetchProjects).mockResolvedValueOnce([]).mockResolvedValue([SHOP]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    expect(await screen.findByText("No project yet")).toBeInTheDocument();
    expect(await holdOf()).toBe("Create a project first: the agent reads its repository");
    fireEvent.click(screen.getByTestId("starter-setup-new-project"));
    fireEvent.click(screen.getByTestId("project-modal-save"));
    expect(await screen.findByTestId("starter-setup-repo")).toHaveTextContent("acme-shop");
    await waitFor(() => expect(document.activeElement).toBe(submit()));
    expect(screen.getByTestId("project-combobox")).toHaveTextContent("Acme shop");
  });

  it("gives the focus to New project once no Project is listed", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    await screen.findByText("No project yet");
    await waitFor(() => expect(document.activeElement).toBe(screen.getByTestId("starter-setup-new-project")));
  });

  it("adds a local folder to a Project without repository, then Set up takes the focus", async () => {
    vi.mocked(fetchProjects).mockResolvedValueOnce([BARE]).mockResolvedValue([BARE_FILLED]);
    vi.mocked(validateRepo).mockResolvedValue({ valid: true });
    vi.mocked(addProjectMember).mockResolvedValue(BARE_FILLED);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    expect(await screen.findByText("No repository yet")).toBeInTheDocument();
    expect(await holdOf()).toBe("This project has no repository: add a local folder");
    fireEvent.click(screen.getByTestId("starter-setup-add-local-folder"));
    fireEvent.click(screen.getByTestId("explorer-pick"));
    await waitFor(() => expect(addProjectMember).toHaveBeenCalledWith("p-bare", "/home/me/code/picked"));
    expect(validateRepo).toHaveBeenCalledWith("/home/me/code/picked");
    expect(await screen.findByTestId("starter-setup-repo")).toHaveTextContent("picked");
    await waitFor(() => expect(document.activeElement).toBe(submit()));
  });

  it("gives the focus to Add a local folder when the Projet created has no repository", async () => {
    saved = BARE;
    vi.mocked(fetchProjects).mockResolvedValueOnce([]).mockResolvedValue([BARE]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    fireEvent.click(await screen.findByTestId("starter-setup-new-project"));
    fireEvent.click(screen.getByTestId("project-modal-save"));
    await waitFor(() => expect(document.activeElement).toBe(screen.getByTestId("starter-setup-add-local-folder")));
  });

  it("names no gesture the caller may not make for a Projet without repository", async () => {
    rights(["repository:read"]);
    vi.mocked(fetchProjects).mockResolvedValue([BARE]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    await waitFor(() => expect(screen.getByTestId("starter-setup-add-local-folder")).toHaveAttribute("aria-disabled", "true"));
    expect(await holdOf()).toBe("This project has no repository: Ask an administrator to create projects");
  });

  it("says why a local folder was not added, and adds nothing", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([BARE]);
    vi.mocked(validateRepo).mockResolvedValue({ valid: false, error: "/home/me/code/picked is not a git repository" });
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    fireEvent.click(await screen.findByTestId("starter-setup-add-local-folder"));
    fireEvent.click(screen.getByTestId("explorer-pick"));
    expect(await screen.findByText("The repository was not added")).toBeInTheDocument();
    expect(screen.getByText("/home/me/code/picked is not a git repository")).toBeInTheDocument();
    expect(addProjectMember).not.toHaveBeenCalled();
  });

  it("reads the projects again when the browser window comes back (a repository added elsewhere)", async () => {
    vi.mocked(fetchProjects).mockResolvedValueOnce([BARE]).mockResolvedValue([BARE_FILLED]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    await screen.findByText("No repository yet");
    act(() => void window.dispatchEvent(new Event("focus")));
    expect(await screen.findByTestId("starter-setup-repo")).toHaveTextContent("picked");
  });

  it("greys New project, with why, when the caller may not create a Project", async () => {
    rights(["project:create"]);
    vi.mocked(fetchProjects).mockResolvedValue([]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    await screen.findByText("No project yet");
    await waitFor(() => expect(screen.getByTestId("starter-setup-new-project")).toHaveAttribute("aria-disabled", "true"));
  });

  it("says the projects could not be read, instead of offering to create one", async () => {
    vi.mocked(fetchProjects).mockRejectedValue(new Error("daemon down"));
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    expect(await screen.findByText("The projects could not be read")).toBeInTheDocument();
    expect(screen.queryByText("No project yet")).not.toBeInTheDocument();
    expect(await holdOf()).toBe("Reading the projects…");
  });

  it("leaves Ctrl+Enter to the Project window while it is open", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([SHOP]);
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    await waitFor(() => expect(submit()).not.toHaveAttribute("aria-disabled"));
    fireEvent.click(screen.getByTestId("starter-setup-new-project"));
    fireEvent.keyDown(screen.getByTestId("project-modal-save"), { key: "Enter", ctrlKey: true });
    expect(setUpStarterPipelines).not.toHaveBeenCalled();
  });

  it("shows a refused setup in the window, which stays open", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([SHOP]);
    vi.mocked(setUpStarterPipelines).mockRejectedValue(
      new ApiError("You may not create a pipeline in Acme shop", { status: 403 }),
    );
    const onCreated = vi.fn();
    render(<StarterSetupModal onClose={vi.fn()} onCreated={onCreated} />);
    await waitFor(() => expect(submit()).not.toHaveAttribute("aria-disabled"));
    fireEvent.click(submit());
    expect(await screen.findByText("Setup refused")).toBeInTheDocument();
    expect(screen.getByText("You may not create a pipeline in Acme shop")).toBeInTheDocument();
    expect(onCreated).not.toHaveBeenCalled();
    expect(screen.getByTestId("starter-setup")).toBeInTheDocument();
  });

  it("warns when starter pipelines were already imported", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([SHOP]);
    useEditStore.setState({
      pipelines: [{ id: "a", name: "pr-review" }, { id: "b", name: "implement-loop" }] as PipelineListEntry[],
    });
    render(<StarterSetupModal onClose={vi.fn()} onCreated={vi.fn()} />);
    expect(await screen.findByText("Already set up once")).toBeInTheDocument();
    expect(screen.getByText(/2 starter pipelines exist \(pr-review, implement-loop\)/)).toBeInTheDocument();
  });

  it("opens from the store and closes on the Run created, handing its id over", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([SHOP]);
    vi.mocked(setUpStarterPipelines).mockResolvedValue({ run_id: "run-9" });
    const onCreated = vi.fn();
    render(<StarterSetupHost onCreated={onCreated} />);
    expect(screen.queryByTestId("starter-setup")).not.toBeInTheDocument();
    act(() => openStarterSetup());
    await waitFor(() => expect(submit()).not.toHaveAttribute("aria-disabled"));
    fireEvent.click(submit());
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith("run-9"));
    expect(screen.queryByTestId("starter-setup")).not.toBeInTheDocument();
  });
});
