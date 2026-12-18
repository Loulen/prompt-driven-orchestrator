/**
 * CORE-383: « No repository », last in the Repo field. Chosen, the Run works in `work/`
 * under its folder: the rows of a repository go, the form says so in a dashed box, and
 * the launch sends `no_repo` with the Projet, never a repository nor a branch. A Run
 * without repository stays in a Projet: without one, Run is refused, with why.
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import NewRunModal from "./NewRunModal";
import { useRunCreationRightsStore } from "../store/runCreationRightsStore";
import { UNKNOWN_RIGHTS } from "../model/runCreationRights";
import { useRecentReposStore } from "../../stores/recentReposStore";
import { legacyScope } from "../../test/legacy";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import type { Project } from "../../workspace/model/project";

const PIPELINE: PipelineListEntry = {
  id: "solo",
  name: "Solo",
  scope: legacyScope("instance"),
  path: "/home/bob/.pdo/pipelines/solo.yaml",
  node_count: 1,
  modified: null,
  variables: {},
  prompt_required: false,
  validation: { kind: "all" },
};

const api = vi.hoisted(() => ({
  createRun: vi.fn(),
  fetchProjects: vi.fn(),
  validateRepo: vi.fn(),
  fetchCloneTarget: vi.fn(),
  startClone: vi.fn(),
  fetchClone: vi.fn(),
  cancelClone: vi.fn(),
}));

vi.mock("../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));
vi.mock("../../settings/api/settings", () => ({
  fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
  fetchPipelines: vi.fn().mockImplementation(async () => [PIPELINE]),
  fetchSettings: vi.fn().mockResolvedValue({
    session_cap: { effective: 20, source: "default", stored: null, env: null, default: 20 },
    reaper_ttl_secs: { effective: 3600, source: "default", stored: null, env: null, default: 3600 },
    guard_timeout_secs: { effective: 60, source: "default", stored: null, env: null, default: 60 },
    max_attachments_mb: { effective: 50, source: "default", stored: null, env: null, default: 50 },
    public_url: { effective: "http://localhost:5272", source: "default", stored: null, env: null, default: "http://localhost:5272" },
    default_model: { effective: null, source: "default", stored: null, env: null, default: null },
    default_harness: { effective: null, source: "default", stored: null, env: null, default: null },
    default_harness_model: { effective: {}, stored: {} },
    default_sandbox: { effective: "off", source: "default", stored: null, env: null, default: "off", reason: null },
    sandbox_docker: { available: true, reason: null, checked_at: "2026-07-01T10:00:00.000Z" },
    sandbox_profiles: [
      { name: "full", virtual: true },
      { name: "minimal", virtual: true },
    ],
    home: "/home/bob",
    autocomplete_turn_end: { effective: false, source: "default", stored: null, env: null, default: false },
    default_auto_name: { effective: true, source: "default", stored: null, env: null, default: true },
    update_check: { effective: true, source: "default", stored: null, env: null, default: true },
    price_table: { manual_path: "/p/models.yaml", fetched_path: "/p/fetched.json", source: null, fetched_at: null, fetched_rows: 0, manual_keys: [], reason: null },
    updated_at: "2026-07-01T10:00:00.000Z",
  }),
}));
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
vi.mock("../../pipeline/api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../api/createRun", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  createRun: api.createRun,
}));
vi.mock("../api/runs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRun: vi.fn().mockResolvedValue({ attributes: {} }),
}));
vi.mock("../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/projects")>()),
  fetchProjects: api.fetchProjects,
}));
vi.mock("../../workspace/api/provisioning", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/provisioning")>()),
  previewProvisioning: vi.fn().mockResolvedValue({ entries: [], rules: [], conflicts: [] }),
}));
vi.mock("../../workspace/api/repos", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/repos")>()),
  validateRepo: api.validateRepo,
  listBranches: vi.fn().mockResolvedValue({
    branches: [{ name: "main", kind: "local", upstream: null, ahead: null, behind: null, last_commit_at: null, last_commit_subject: null, head: true }],
    last_fetch_at: null,
    fetch_error: null,
  }),
  // The daemon's fetch answers the same list as the plain GET, refreshed.
  fetchRemotes: vi.fn().mockResolvedValue({
    branches: [{ name: "main", kind: "local", upstream: null, ahead: null, behind: null, last_commit_at: null, last_commit_subject: null, head: true }],
    last_fetch_at: null,
    fetch_error: null,
  }),
  fetchRecentRepos: vi.fn().mockResolvedValue([]),
  fetchCloneTarget: api.fetchCloneTarget,
  startClone: api.startClone,
  fetchClone: api.fetchClone,
  cancelClone: api.cancelClone,
}));
vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(async (q: unknown[]) => q.map(() => ({ decision: "allow" }))),
}));

const REPO = "/home/bob/code/demo-app";
const PROJECT: Project = { id: "p1", name: "Demo App", members: [REPO], primary_repo: REPO };

beforeEach(() => {
  vi.clearAllMocks();
  window.localStorage.clear();
  useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [] });
  useRecentReposStore.setState({ recentRepos: [REPO] });
  api.fetchProjects.mockResolvedValue([PROJECT]);
  api.validateRepo.mockResolvedValue({ valid: true });
  api.createRun.mockResolvedValue({ run_id: "run-1" });
});

function renderModal(onCreated = vi.fn()) {
  render(<NewRunModal open={true} onClose={() => {}} onCreated={onCreated} />);
  return onCreated;
}

/** Open the Repo field's list and choose « No repository », its last option. */
async function chooseNoRepo() {
  fireEvent.click(screen.getByLabelText("Show the repositories"));
  const option = await screen.findByTestId("repo-no-repo-option");
  expect(option).toHaveTextContent("No repository");
  expect(option).toHaveTextContent("work/ folder, no git");
  const options = screen.getAllByRole("option");
  expect(options[options.length - 1]).toBe(option);
  fireEvent.mouseDown(option);
}

describe("New Run without repository (CORE-383)", () => {
  it("drops the repository rows, says what it means and launches with no_repo in the Projet", async () => {
    const onCreated = renderModal();
    // The Projet's primary is preselected, its branch row shown.
    await screen.findByLabelText("Source branch", {}, { timeout: 3000 });
    await chooseNoRepo();
    // Out of focus, the field names the choice.
    fireEvent.blur(screen.getByTestId("target-repo-input"));
    expect(screen.getByTestId("repo-no-repo-icon")).toBeInTheDocument();
    expect(screen.getByTestId("target-repo-none")).toHaveTextContent("No repository");
    // Only the label shows: no placeholder under it.
    expect(screen.getByTestId("target-repo-input")).not.toHaveAttribute("placeholder");
    expect(screen.queryByLabelText("Source branch")).toBeNull();
    expect(screen.queryByTestId("add-secondary-repo")).toBeNull();
    expect(screen.queryByTestId("project-repos")).toBeNull();
    const note = screen.getByTestId("no-repo-note");
    expect(note).toHaveTextContent("No repository. The nodes work in work/ under the Run's folder");
    expect(note).toHaveTextContent("No branch, commit, merge-back, Diff nor Review: only the artifacts remain.");
    expect(note).toHaveTextContent("The Run stays in Demo App.");
    expect(screen.getByTestId("new-run-summary")).toHaveTextContent("no repository");

    const launch = screen.getByTestId("launch-button");
    await waitFor(() => expect(launch).not.toBeDisabled());
    fireEvent.click(launch);
    await waitFor(() => expect(api.createRun).toHaveBeenCalled());
    const body = api.createRun.mock.calls[0][0];
    expect(body).toMatchObject({ no_repo: true, project_id: "p1", pipeline: "Solo" });
    expect(body.target_repo).toBeUndefined();
    expect(body.target_repos).toBeUndefined();
    expect(body.source_branch).toBeUndefined();
    expect(body.provisioning).toBeUndefined();
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith("run-1"));
  });

  it("goes back to a repository when one is typed", async () => {
    renderModal();
    await chooseNoRepo();
    expect(screen.getByTestId("no-repo-note")).toBeInTheDocument();
    fireEvent.change(screen.getByTestId("target-repo-input"), { target: { value: REPO } });
    expect(screen.queryByTestId("no-repo-note")).toBeNull();
    expect(screen.queryByTestId("target-repo-none")).toBeNull();
  });

  it("refuses Run without a Projet, and says why", async () => {
    api.fetchProjects.mockResolvedValue([]);
    renderModal();
    await chooseNoRepo();
    expect(await screen.findByTestId("no-repo-project-required")).toHaveTextContent(
      "A Run without repository stays in a Project: choose one.",
    );
    expect(screen.getByTestId("launch-button")).toBeDisabled();
  });
});
