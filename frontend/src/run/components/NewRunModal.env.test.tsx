/**
 * CORE-382: New Run's « Env », the Run layer of the declared variables. Collapsed by
 * default, one line counting what the Run inherits; open, the instance's and the
 * chosen Projet's variables dashed (the Projet's winning by name), a `+` redefining one
 * for this Run; the Run rows ride in `POST /runs` as `env`.
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import NewRunModal from "./NewRunModal";
import { useRunCreationRightsStore } from "../store/runCreationRightsStore";
import { UNKNOWN_RIGHTS } from "../model/runCreationRights";
import { useRecentReposStore } from "../../stores/recentReposStore";
import { useEditStore } from "../../pipeline/store/editStore";
import type { Project } from "../../workspace/model/project";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { legacyScope } from "../../test/legacy";

vi.mock("../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));
vi.mock("../../settings/api/settings", () => ({
  fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
  fetchPipelines: vi.fn().mockResolvedValue([]),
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
    sandbox_profiles: [{ name: "full", virtual: true }],
    home: "/home/bob",
    autocomplete_turn_end: { effective: false, source: "default", stored: null, env: null, default: false },
    default_auto_name: { effective: true, source: "default", stored: null, env: null, default: true },
    update_check: { effective: true, source: "default", stored: null, env: null, default: true },
    price_table: { manual_path: "/p/models.yaml", fetched_path: "/p/fetched.json", source: null, fetched_at: null, fetched_rows: 0, manual_keys: [], reason: null },
    updated_at: "2026-07-01T10:00:00.000Z",
  }),
  createRun: vi.fn().mockResolvedValue({ run_id: "run-1" }),
}));
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
vi.mock("../api/createRun", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../../pipeline/api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/projects")>()),
  fetchProjects: vi.fn(),
}));
vi.mock("../../workspace/api/provisioning", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/provisioning")>()),
  previewProvisioning: vi.fn().mockResolvedValue({ entries: [], rules: [], conflicts: [] }),
}));
vi.mock("../../workspace/api/repos", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/repos")>()),
  validateRepo: vi.fn().mockResolvedValue({ valid: true }),
  listBranches: vi.fn().mockResolvedValue({ branches: [{ upstream: null, ahead: null, behind: null, last_commit_at: null, last_commit_subject: null, head: true, name: "main", kind: "local" }], last_fetch_at: null, fetch_error: null }),
  fetchRemotes: vi.fn().mockResolvedValue({ branches: [{ upstream: null, ahead: null, behind: null, last_commit_at: null, last_commit_subject: null, head: true, name: "main", kind: "local" }], last_fetch_at: null, fetch_error: null }),
  fetchRecentRepos: vi.fn().mockResolvedValue([]),
}));
vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(async (questions: unknown[]) => questions.map(() => ({ decision: "allow" }))),
}));

vi.mock("../../workspace/api/envVars", () => ({
  fetchInstanceEnv: vi.fn(),
  fetchProjectEnv: vi.fn(),
  saveInstanceEnv: vi.fn(),
  saveProjectEnv: vi.fn(),
}));

const { createRun } = await import("../api/createRun");
const { fetchPipelines } = await import("../../pipeline/api/pipelines");
const { fetchProjects } = await import("../../workspace/api/projects");
const { fetchInstanceEnv, fetchProjectEnv } = await import("../../workspace/api/envVars");

const ALPHA = {
  id: "p-alpha",
  name: "Alpha",
  members: ["/home/bob/code/alpha"],
  primary_repo: "/home/bob/code/alpha",
  attributes: {},
} as unknown as Project;

const pipeline: PipelineListEntry = {
  id: "pipe",
  name: "Pipe",
  scope: legacyScope("repo"),
  path: "/p/pipe.yaml",
  node_count: 1,
  modified: null,
  variables: {},
  prompt_required: false,
  validation: { kind: "all" },
};

beforeEach(() => {
  vi.clearAllMocks();
  window.localStorage.clear();
  useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [ALPHA] });
  useRecentReposStore.setState({ recentRepos: [] });
  useEditStore.setState({ openTabs: [], activeTabId: null, pipelines: [] });
  vi.mocked(fetchProjects).mockResolvedValue([ALPHA]);
  vi.mocked(fetchPipelines).mockResolvedValue([pipeline]);
  vi.mocked(fetchInstanceEnv).mockResolvedValue([
    { name: "RUSTC_WRAPPER", value: "sccache", secret: false },
    { name: "CARGO_TARGET_DIR", value: "/tmp/target", secret: false },
  ]);
  vi.mocked(fetchProjectEnv).mockResolvedValue([
    { name: "CARGO_TARGET_DIR", value: "{run_dir}/target", secret: false },
    { name: "GITHUB_TOKEN", value: null, secret: true },
  ]);
});

async function openReady() {
  render(<NewRunModal open={true} onClose={() => {}} onCreated={() => {}} openIntent={{ kind: "run" }} />);
  await waitFor(() => expect(screen.getByTestId("project-combobox")).toHaveTextContent("Alpha"));
  await waitFor(() => expect(screen.getByTestId("pipeline-select")).toHaveTextContent("Pipe"));
  await waitFor(() =>
    expect(screen.getByTestId("run-env-summary")).toHaveTextContent(
      "3 inherited (instance, project) · none set for this Run",
    ),
  );
}

const launch = () => screen.getByRole("button", { name: /^run/i });

describe("New Run › Env (CORE-382)", () => {
  it("is collapsed by default, counting what the Run inherits from the instance and the Projet", async () => {
    await openReady();
    expect(screen.getByTestId("run-env-toggle")).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByTestId("run-env")).not.toBeInTheDocument();
    expect(fetchProjectEnv).toHaveBeenCalledWith("p-alpha");
  });

  it("shows the inherited variables, the Projet winning by name, a secret masked", async () => {
    await openReady();
    await userEvent.click(screen.getByTestId("run-env-toggle"));
    const cargo = screen.getByTestId("run-env-inherited-CARGO_TARGET_DIR");
    expect(within(cargo).getByText("project")).toBeInTheDocument();
    expect(within(cargo).getByLabelText("CARGO_TARGET_DIR value (inherited)")).toHaveValue("{run_dir}/target");
    expect(within(screen.getByTestId("run-env-inherited-GITHUB_TOKEN")).getByLabelText("GITHUB_TOKEN value (inherited)")).toHaveValue(
      "••••••••",
    );
    expect(within(screen.getByTestId("run-env-inherited-RUSTC_WRAPPER")).getByText("instance")).toBeInTheDocument();
  });

  it("sends the Run rows as env: an override and a new variable", async () => {
    await openReady();
    await userEvent.click(screen.getByTestId("run-env-toggle"));
    await userEvent.click(screen.getByTestId("run-env-override-RUSTC_WRAPPER"));
    expect(screen.getByTestId("run-env-inherited-RUSTC_WRAPPER")).toHaveAttribute("data-overridden", "true");
    fireEvent.change(screen.getByTestId("run-env-value-0"), { target: { value: "ccache" } });
    await userEvent.click(screen.getByTestId("run-env-add"));
    fireEvent.change(screen.getByTestId("run-env-name-1"), { target: { value: "GREETING" } });
    fireEvent.change(screen.getByTestId("run-env-value-1"), { target: { value: "hi" } });
    await userEvent.click(screen.getByTestId("run-env-secret-1"));
    expect(screen.getByTestId("run-env-summary")).toHaveTextContent("· 2 set for this Run");

    await waitFor(() => expect(launch()).toBeEnabled());
    await userEvent.click(launch());
    await waitFor(() => expect(createRun).toHaveBeenCalled());
    expect(vi.mocked(createRun).mock.calls[0][0].env).toEqual([
      { name: "RUSTC_WRAPPER", value: "ccache", secret: false },
      { name: "GREETING", value: "hi", secret: true },
    ]);
  });

  it("sends no env when the Run sets none", async () => {
    await openReady();
    await waitFor(() => expect(launch()).toBeEnabled());
    await userEvent.click(launch());
    await waitFor(() => expect(createRun).toHaveBeenCalled());
    expect(vi.mocked(createRun).mock.calls[0][0]).not.toHaveProperty("env");
  });

  it("holds the launch on an inherited secret overridden and left blank", async () => {
    await openReady();
    await userEvent.click(screen.getByTestId("run-env-toggle"));
    await userEvent.click(screen.getByTestId("run-env-override-GITHUB_TOKEN"));
    expect(screen.getByTestId("run-env-error-0")).toHaveTextContent("Type a value or remove the override");
    expect(launch()).toBeDisabled();
    fireEvent.change(screen.getByTestId("run-env-value-0"), { target: { value: "ghp_x" } });
    await waitFor(() => expect(launch()).toBeEnabled());
  });

  it("inherits from the Projet the Run is launched in: with « No project », the one holding the repository", async () => {
    await openReady();
    fireEvent.click(screen.getByTestId("project-combobox"));
    fireEvent.mouseDown(screen.getByTestId("project-option-none"));
    await waitFor(() => expect(screen.getByTestId("project-combobox")).toHaveTextContent("No project"));
    const repo = screen.getByLabelText(/target repository/i);
    fireEvent.change(repo, { target: { value: "/home/bob/code/elsewhere" } });
    await waitFor(() =>
      expect(screen.getByTestId("run-env-summary")).toHaveTextContent("2 inherited (instance) · none set for this Run"),
    );
    fireEvent.change(repo, { target: { value: "/home/bob/code/alpha" } });
    await waitFor(() =>
      expect(screen.getByTestId("run-env-summary")).toHaveTextContent("3 inherited (instance, project)"),
    );
    expect(vi.mocked(fetchProjectEnv)).toHaveBeenLastCalledWith("p-alpha");
  });

  it("holds the launch on a reserved name, saying why", async () => {
    await openReady();
    await userEvent.click(screen.getByTestId("run-env-toggle"));
    await userEvent.click(screen.getByTestId("run-env-add"));
    fireEvent.change(screen.getByTestId("run-env-name-0"), { target: { value: "PATH" } });
    fireEvent.change(screen.getByTestId("run-env-value-0"), { target: { value: "/bin" } });
    expect(screen.getByTestId("run-env-error-0")).toHaveTextContent(
      "`PATH` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared",
    );
    expect(launch()).toBeDisabled();
  });
});
