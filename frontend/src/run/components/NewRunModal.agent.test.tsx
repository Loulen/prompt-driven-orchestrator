/**
 * CORE-381: New Run's « Agent » stays « Inherit » and shows what the Run inherits below
 * its own tier: the Projet's profile, then the caller's default (« cheap (your
 * default) »), then the instance — never copied into the Run tier.
 * CORE-648: in Trigger mode, the same field is what every fired Run names.
 * CORE-657: it also shows the bare harness a Trigger stores (`--harness`), and any
 * choice made in it replaces that harness.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import NewRunModal from "./NewRunModal";
import { useRunCreationRightsStore } from "../store/runCreationRightsStore";
import { UNKNOWN_RIGHTS } from "../model/runCreationRights";
import { useRecentReposStore } from "../../stores/recentReposStore";
import { useEditStore } from "../../pipeline/store/editStore";
import type { Project } from "../../workspace/model/project";
import type { AgentChoice } from "../../shared/generated/AgentChoice";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import type { Trigger } from "../../shared/generated/Trigger";
import { legacyScope } from "../../test/legacy";
import { resetExtensions, setBundleLoader } from "../../shared/extensions/store";
import { hostReactMajor } from "../../shared/extensions/shared";
import type { RunNewContext, SectionProps } from "../../shared/extensions/contract";

vi.mock("../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));
vi.mock("../../settings/api/settings", () => ({
  fetchAgentProfiles: vi.fn().mockResolvedValue({
    profiles: [
      { id: "default", name: "Default", harness: "claude", created_at: "", updated_at: "" },
      { id: "cheap", name: "cheap", harness: "claude", model: "claude-haiku-5-5", effort: "high", created_at: "", updated_at: "" },
      { id: "all", name: "all_purpose", harness: "claude", model: "opus", effort: "medium", created_at: "", updated_at: "" },
      { id: "open", name: "open_work", harness: "opencode", created_at: "", updated_at: "" },
    ],
  }),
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

vi.mock("../../trigger/api/triggers", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../trigger/api/triggers")>()),
  createTrigger: vi.fn(),
  updateTrigger: vi.fn(),
}));

vi.mock("../../settings/api/agentDefault", () => ({
  fetchAgentDefault: vi.fn(),
  saveAgentDefault: vi.fn(),
}));

vi.mock("../../workspace/api/envVars", () => ({
  fetchInstanceEnv: vi.fn(),
  fetchProjectEnv: vi.fn(),
  saveInstanceEnv: vi.fn(),
  saveProjectEnv: vi.fn(),
}));

const { createRun } = await import("../api/createRun");
const { fetchPipelines } = await import("../../pipeline/api/pipelines");
const { fetchSettings } = await import("../../settings/api/settings");
const { fetchProjects } = await import("../../workspace/api/projects");
const { fetchInstanceEnv, fetchProjectEnv } = await import("../../workspace/api/envVars");
const { fetchAgentDefault } = await import("../../settings/api/agentDefault");
const { createTrigger, updateTrigger } = await import("../../trigger/api/triggers");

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
  vi.mocked(fetchAgentDefault).mockResolvedValue({ profile_id: "cheap" });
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
}

const launch = () => screen.getByRole("button", { name: /^run/i });

describe("New Run › Agent (CORE-381)", () => {
  it("inherits the caller's default when the Projet names no profile, and launches Inherit", async () => {
    await openReady();
    const field = screen.getByTestId("run-agent-control");
    await waitFor(() => expect(field).toHaveTextContent("cheap (your default)"));
    expect(field).toHaveTextContent("Inherit");
    expect(field).toHaveAttribute("data-choice", "inherit");
    expect(screen.getByTestId("run-agent-inherited")).toHaveTextContent(
      "Inherits cheap from your default; the Project sets none. Choose a profile to override it for this Run only.",
    );
    expect(screen.getByTestId("new-run-summary")).toHaveTextContent("cheap");
    await waitFor(() => expect(launch()).toBeEnabled());
    await userEvent.click(launch());
    await waitFor(() => expect(createRun).toHaveBeenCalled());
    const body = vi.mocked(createRun).mock.calls[0][0] as { agent_choice?: { mode: string } };
    expect(body.agent_choice?.mode ?? "inherit").toBe("inherit");
  });

  it("names the Projet's profile when it sets one: it wins over the default", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([{ ...ALPHA, agent_choice: { mode: "profile", profile_id: "all" } } as Project]);
    useRunCreationRightsStore.setState({
      rights: UNKNOWN_RIGHTS,
      projects: [{ ...ALPHA, agent_choice: { mode: "profile", profile_id: "all" } } as Project],
    });
    await openReady();
    await waitFor(() => expect(screen.getByTestId("run-agent-control")).toHaveTextContent("all_purpose (project)"));
    expect(screen.getByTestId("run-agent-inherited")).toHaveTextContent("Inherits all_purpose from the Project Alpha");
  });

  it("warns in amber when the default's profile was deleted, the instance applying", async () => {
    vi.mocked(fetchAgentDefault).mockResolvedValue({ profile_id: "gone" });
    await openReady();
    const line = await screen.findByTestId("run-agent-inherited");
    expect(line).toHaveTextContent("Your default profile was deleted: the instance applies");
    expect(line).toHaveClass("ln-note--await");
  });

  it("says nothing more than before without a default", async () => {
    vi.mocked(fetchAgentDefault).mockResolvedValue({ profile_id: null });
    await openReady();
    await waitFor(() => expect(screen.getByTestId("run-agent-control")).toHaveTextContent("claude"));
    expect(screen.queryByTestId("run-agent-inherited")).toBeNull();
  });
});

describe("Trigger › Agent (CORE-648)", () => {
  const nightly: Trigger = {
    id: "trg-1",
    name: "Nightly",
    pipeline_id: "pipe",
    pipeline_name: "Pipe",
    target_repo: "/home/bob/code/alpha",
    project_id: "p-alpha",
    source_branch: "main",
    input_template: "audit",
    variables: {},
    cron: "0 * * * *",
    overlap_policy: "skip",
    auto_name: true,
    enabled: true,
  };
  const profile = (profile_id: string): AgentChoice => ({ mode: "profile", profile_id });
  const custom: AgentChoice = { mode: "custom", harness: "claude", model: "opus", effort: "high" };

  beforeEach(() => {
    vi.mocked(createTrigger).mockResolvedValue(nightly);
    vi.mocked(updateTrigger).mockResolvedValue(nightly);
  });

  async function pick(row: string) {
    await userEvent.click(screen.getByTestId("run-agent-control"));
    await userEvent.click(await screen.findByTestId(`run-agent-control-choice-${row}`));
  }

  it.each([
    ["the profile chosen", "all", profile("all")],
    ["no choice when it stays on Inherit", null, null],
  ])("creates the Trigger with %s", async (_, row, stored) => {
    render(<NewRunModal open={true} onClose={() => {}} onCreated={() => {}} openIntent={{ kind: "new-trigger" }} />);
    await waitFor(() => expect(screen.getByTestId("pipeline-select")).toHaveTextContent("Pipe"));
    await userEvent.type(screen.getByTestId("trigger-name-input"), "Nightly");
    if (row) await pick(row);
    await waitFor(() => expect(screen.getByTestId("create-trigger-button")).toBeEnabled());
    await userEvent.click(screen.getByTestId("create-trigger-button"));
    await waitFor(() => expect(createTrigger).toHaveBeenCalledOnce());
    expect(vi.mocked(createTrigger).mock.calls[0][0].agent_choice ?? null).toEqual(stored);
  });

  it.each([
    ["keeps the saved profile", profile("cheap"), "profile:cheap", null, profile("cheap")],
    ["keeps a saved custom combination", custom, "custom", null, custom],
    ["changes the profile", profile("cheap"), "profile:cheap", "all", profile("all")],
    ["names one on a Trigger that had none", undefined, "inherit", "all", profile("all")],
    ["clears it, back on Inherit", profile("cheap"), "profile:cheap", "inherit", null],
  ])("reopens on the saved choice and %s", async (_, saved, shown, row, stored) => {
    const trigger: Trigger = { ...nightly, agent_choice: saved };
    render(<NewRunModal open={true} onClose={() => {}} onCreated={() => {}} openIntent={{ kind: "edit-trigger", trigger }} />);
    await waitFor(() => expect(screen.getByTestId("run-agent-control")).toHaveAttribute("data-choice", shown));
    if (row) await pick(row);
    await waitFor(() => expect(screen.getByTestId("save-trigger-button")).toBeEnabled());
    await userEvent.click(screen.getByTestId("save-trigger-button"));
    await waitFor(() => expect(updateTrigger).toHaveBeenCalledOnce());
    const [id, patch] = vi.mocked(updateTrigger).mock.calls[0];
    expect(id).toBe("trg-1");
    // A field the edit leaves out keeps what the daemon stored; `null` clears it.
    expect(patch.agent_choice === undefined ? saved : patch.agent_choice).toEqual(stored);
  });

  describe("with a bare harness stored by --harness (CORE-657)", () => {
    async function openStored(agent_choice?: AgentChoice) {
      const trigger: Trigger = { ...nightly, harness: "opencode", agent_choice };
      render(<NewRunModal open={true} onClose={() => {}} onCreated={() => {}} openIntent={{ kind: "edit-trigger", trigger }} />);
      return screen.findByTestId("run-agent-control");
    }

    async function save() {
      await waitFor(() => expect(screen.getByTestId("save-trigger-button")).toBeEnabled());
      await userEvent.click(screen.getByTestId("save-trigger-button"));
      await waitFor(() => expect(updateTrigger).toHaveBeenCalledOnce());
      return vi.mocked(updateTrigger).mock.calls[0][1];
    }

    it("shows that harness, not « Inherit », and an untouched save converts nothing", async () => {
      const field = await openStored();
      await waitFor(() => expect(field).toHaveAttribute("data-choice", "custom"));
      expect(field).toHaveTextContent("opencode · — · —");
      expect(screen.queryByTestId("run-agent-inherited")).toBeNull();
      expect(await save()).toMatchObject({ harness: "opencode", agent_choice: null });
    });

    it("names the instance's default model for that harness, and never saves it", async () => {
      const settings = await fetchSettings();
      vi.mocked(fetchSettings).mockResolvedValueOnce({
        ...settings,
        default_harness_model: { effective: { opencode: "openai/gpt-demo" }, stored: {} },
      });
      const field = await openStored();
      await waitFor(() => expect(field).toHaveTextContent("opencode · openai/gpt-demo · —"));
      expect(await save()).toMatchObject({ harness: "opencode", agent_choice: null });
    });

    it.each([
      ["« Inherit » clears it", undefined, "custom", "inherit", "inherit", null],
      ["a profile replaces it", undefined, "custom", "all", "profile:all", profile("all")],
      ["« Inherit » clears it with the profile above it", profile("cheap"), "profile:cheap", "inherit", "inherit", null],
    ])("%s", async (_, saved, shown, row, picked, stored) => {
      const field = await openStored(saved);
      await waitFor(() => expect(field).toHaveAttribute("data-choice", shown));
      await pick(row);
      expect(field).toHaveAttribute("data-choice", picked);
      expect(await save()).toMatchObject({ harness: null, agent_choice: stored });
    });
  });
});

describe("New Run › Agent, as a run/new section receives it (CORE-431)", () => {
  type Props = SectionProps<RunNewContext>;

  beforeEach(() => {
    resetExtensions();
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string) =>
        url === "/ext"
          ? new Response(
              JSON.stringify([
                {
                  id: "test",
                  name: "Test extension",
                  version: "0.0.0",
                  ui: {
                    bundle_url: "/ext/test/ui.js",
                    react_major: hostReactMajor(),
                    ui_module_major: null,
                    contributions: [{ location: "run/new", id: "s", label: "Test", type: "section", component: "Agent" }],
                    commands: [],
                    locations: [],
                  },
                },
              ]),
              { status: 200, headers: { "Content-Type": "application/json" } },
            )
          : new Response("not found", { status: 404 }),
      ),
    );
    setBundleLoader(async () => ({
      Agent: ({ context }: Props) => <p data-testid="section-agent">agent {context.agent ?? "unknown"}</p>,
    }));
  });

  afterEach(() => {
    resetExtensions();
    vi.unstubAllGlobals();
  });

  it("receives the inherited harness, then the one the field Agent names, without reopening", async () => {
    await openReady();
    const section = await screen.findByTestId("section-agent");
    await waitFor(() => expect(section).toHaveTextContent("agent claude"));
    await userEvent.click(screen.getByTestId("run-agent-control"));
    await userEvent.click(screen.getByText("open_work"));
    await waitFor(() => expect(screen.getByTestId("section-agent")).toHaveTextContent("agent opencode"));
  });
});
