/**
 * CORE-760: a `run/new` section is told every repository chosen for the Run
 * (`RunNewContext.repositories`, contract 1.9): the main one first, then the
 * others, a new list at each change, in both modes of the form; none for a Run
 * without repository. `repository` keeps naming the main one alone.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import NewRunModal from "./NewRunModal";
import type { OpenIntent } from "../model/openIntent";
import { useRunCreationRightsStore } from "../store/runCreationRightsStore";
import { UNKNOWN_RIGHTS } from "../model/runCreationRights";
import { useRecentReposStore } from "../../stores/recentReposStore";
import { useEditStore } from "../../pipeline/store/editStore";
import { resetExtensions, setBundleLoader } from "../../shared/extensions/store";
import { hostReactMajor } from "../../shared/extensions/shared";
import type { RunNewContext, SectionProps } from "../../shared/extensions/contract";
import type { Project } from "../../workspace/model/project";
import type { Trigger } from "../../shared/generated/Trigger";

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

const { fetchProjects } = await import("../../workspace/api/projects");
const { validateRepo } = await import("../../workspace/api/repos");

const MAIN = "/code/shop-web";
const SECOND = "/code/shop-api";
const OUTSIDE = "/code/elsewhere";
const SHOP = {
  id: "p-shop",
  name: "Shop",
  members: [MAIN, SECOND],
  primary_repo: MAIN,
  attributes: {},
} as unknown as Project;

/** What the section last received. */
let seen: RunNewContext | undefined;

function serveSection() {
  resetExtensions();
  const extension = {
    id: "test",
    name: "test",
    version: "0.0.0",
    ui: {
      bundle_url: "/ext/test/ui.js",
      react_major: hostReactMajor(),
      ui_module_major: null,
      contributions: [{ location: "run/new", id: "s", label: "test", type: "section", component: "Section" }],
      commands: [],
      locations: [],
    },
  };
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) =>
      url === "/ext"
        ? new Response(JSON.stringify([extension]), { status: 200, headers: { "Content-Type": "application/json" } })
        : new Response("not found", { status: 404 }),
    ),
  );
  setBundleLoader(async () => ({
    Section: ({ context }: SectionProps<RunNewContext>) => {
      seen = context;
      return <p data-testid="test-section">section</p>;
    },
  }));
}

beforeEach(() => {
  vi.clearAllMocks();
  seen = undefined;
  window.localStorage.clear();
  useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [SHOP] });
  useRecentReposStore.setState({ recentRepos: [] });
  useEditStore.setState({ openTabs: [], activeTabId: null, pipelines: [] });
  vi.mocked(fetchProjects).mockResolvedValue([SHOP]);
  serveSection();
});

afterEach(() => {
  resetExtensions();
  vi.unstubAllGlobals();
});

const receives = (...paths: string[]) => waitFor(() => expect(seen?.repositories).toEqual(paths));
const repoField = () => screen.getByTestId("target-repo-input");
const tick = async () =>
  fireEvent.click(within(await screen.findByTestId("project-repo-unchecked")).getByRole("checkbox"));

/** New Run on the Projet « Shop », its main repository preselected. */
async function openOnShop(openIntent: OpenIntent = { kind: "run" }) {
  render(<NewRunModal open={true} onClose={() => {}} onCreated={() => {}} openIntent={openIntent} />);
  await screen.findByTestId("test-section");
  await receives(MAIN);
}

async function chooseNoRepo() {
  fireEvent.click(screen.getByLabelText("Show the repositories"));
  fireEvent.mouseDown(await screen.findByTestId("repo-no-repo-option"));
}

describe("the repositories a run/new section receives (CORE-760)", () => {
  it("follow a repository of the Projet ticked, then unticked", async () => {
    await openOnShop();
    await tick();
    await receives(MAIN, SECOND);
    expect(seen?.repository).toBe(MAIN);
    fireEvent.click(screen.getByTestId("project-repo-check-0"));
    await receives(MAIN);
  });

  it("hold a repository added by hand once its path is typed", async () => {
    await openOnShop();
    fireEvent.click(await screen.findByTestId("add-secondary-repo"));
    const field = await screen.findByLabelText("Secondary repository 1");
    expect(seen?.repositories).toEqual([MAIN]);
    fireEvent.change(field, { target: { value: ` ${OUTSIDE} ` } });
    await receives(MAIN, OUTSIDE);
  });

  it("start with the new main repository when it changes", async () => {
    await openOnShop();
    await tick();
    await receives(MAIN, SECOND);
    fireEvent.change(repoField(), { target: { value: OUTSIDE } });
    await receives(OUTSIDE, SECOND);
    expect(seen?.repository).toBe(OUTSIDE);
    // A secondary that becomes the main one is listed once.
    fireEvent.change(repoField(), { target: { value: SECOND } });
    await receives(SECOND);
  });

  it("are none for a Run without repository, and come back with one", async () => {
    await openOnShop();
    await tick();
    await receives(MAIN, SECOND);
    await chooseNoRepo();
    await receives();
    expect(seen?.repository).toBe("");
    fireEvent.change(repoField(), { target: { value: MAIN } });
    await receives(MAIN, SECOND);
    expect(seen?.repository).toBe(MAIN);
  });

  it("stay the repositories of a Trigger after « No repository » was chosen for a Run", async () => {
    await openOnShop();
    await tick();
    await receives(MAIN, SECOND);
    await chooseNoRepo();
    await receives();
    fireEvent.click(screen.getByTestId("mode-trigger"));
    await receives(MAIN, SECOND);
    expect(seen?.mode).toBe("trigger");
  });

  it("are those stored on an edited Trigger", async () => {
    const trigger = {
      id: "trg",
      name: "Nightly",
      pipeline_id: "pipe",
      pipeline_name: "Pipe",
      target_repo: MAIN,
      project_id: SHOP.id,
      target_repos: JSON.stringify([{ repo: MAIN }, { repo: OUTSIDE, read_only: true }]),
      source_branch: "main",
      input_template: "go",
      variables: {},
      cron: "0 9 * * *",
      overlap_policy: "skip",
      auto_name: true,
      enabled: true,
    } as Trigger;
    render(
      <NewRunModal open={true} onClose={() => {}} onCreated={() => {}} openIntent={{ kind: "edit-trigger", trigger }} />,
    );
    await receives(MAIN, OUTSIDE);
    expect(seen).toMatchObject({ mode: "trigger", trigger: "trg", repository: MAIN });
  });

  it("are the same array while something else changes", async () => {
    await openOnShop();
    await tick();
    await receives(MAIN, SECOND);
    // The ticked row settles: its validation, then its branch.
    await waitFor(() => expect(validateRepo).toHaveBeenCalledWith(SECOND));
    await waitFor(() => expect(screen.getByTestId("project-repo-branch-0")).toHaveTextContent("main"));
    const before = seen?.repositories;
    fireEvent.change(screen.getByTestId("input-textarea"), { target: { value: "Fix the login" } });
    await waitFor(() => expect(seen?.input).toBe("Fix the login"));
    expect(seen?.repositories).toBe(before);
  });
});
