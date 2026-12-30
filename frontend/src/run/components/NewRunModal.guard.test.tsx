/**
 * ACD-717: the guard of the Trigger form for who may not write one
 * (`trigger` × `write_guard`): readable under a lock, with the refusal's
 * sentence and another way, while the rest of the Trigger is still saved, its
 * guard left out of the request.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import NewRunModal from "./NewRunModal";
import type { OpenIntent } from "../model/openIntent";
import type { Trigger } from "../../shared/generated/Trigger";
import type { OperationQuestion } from "../../shared/authorization/api";
import { resetToasts, useToasts } from "../../shared/ui/toast";

vi.mock("../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));
vi.mock("../../settings/api/settings", () => ({
  fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
  fetchPipelines: vi.fn().mockResolvedValue([
    { id: "auditor", name: "Auditor", node_count: 3, modified: null, variables: {}, prompt_required: false, validation: { kind: "all" } },
  ]),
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
vi.mock("../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/projects")>()),
  fetchProjects: vi.fn().mockResolvedValue([]),
}));
vi.mock("../../workspace/api/repos", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/repos")>()),
  validateRepo: vi.fn().mockResolvedValue({ valid: true }),
  listBranches: vi.fn().mockResolvedValue({ branches: [
      { upstream: null, ahead: null, behind: null, last_commit_at: null, last_commit_subject: null, head: true, name: "main", kind: "local" },
    ], last_fetch_at: null, fetch_error: null }),
  fetchRemotes: vi.fn().mockResolvedValue({ branches: [
      { upstream: null, ahead: null, behind: null, last_commit_at: null, last_commit_subject: null, head: true, name: "main", kind: "local" },
    ], last_fetch_at: null, fetch_error: null }),
  fetchRecentRepos: vi.fn().mockResolvedValue([]),
}));
vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(),
}));
vi.mock("../../trigger/api/triggers", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  createTrigger: vi.fn().mockResolvedValue({ id: "trg-new" }),
  updateTrigger: vi.fn().mockResolvedValue({ id: "trg-1" }),
}));

const { fetchProjects } = await import("../../workspace/api/projects");
const { askAuthorization } = await import("../../shared/authorization/api");
const { createTrigger, updateTrigger } = await import("../../trigger/api/triggers");

const WHY = "You can't write a guard here. Ask an administrator.";
const GUARD = "gh issue list --label ready | grep .";

const actionOf = (q: OperationQuestion) => (typeof q.verb === "object" ? q.verb.action : q.verb);

const project = (id: string, repo: string) =>
  ({ id, name: id, members: [repo], primary_repo: repo, repositories: [], skills: [] }) as unknown as Awaited<ReturnType<typeof fetchProjects>>[number];

/** Pick the Projet `name` in the form. */
async function chooseProject(name: string) {
  fireEvent.click(document.getElementById("launch-project")!);
  fireEvent.mouseDown(await screen.findByRole("option", { name: new RegExp(name) }));
}

/** Refuse writing a guard where `refused` says so, allow the rest. */
function refuseGuards(refused: (q: OperationQuestion) => boolean) {
  vi.mocked(askAuthorization).mockImplementation(async (questions) =>
    questions.map((q) =>
      actionOf(q) === "write_guard" && refused(q)
        ? { decision: "deny", reason: "r", sentence: WHY }
        : { decision: "allow" },
    ),
  );
}

function trigger(guard_command?: string): Trigger {
  return {
    id: "trg-1",
    name: "Nightly",
    pipeline_id: "auditor",
    pipeline_name: "Auditor",
    target_repo: "/repos/foo",
    source_branch: "main",
    input_template: "go",
    variables: {},
    cron: "0 9 * * *",
    guard_command,
    overlap_policy: "skip",
    auto_name: true,
    enabled: true,
  } as Trigger;
}

function open(openIntent: OpenIntent) {
  render(<NewRunModal open onClose={() => {}} onCreated={() => {}} openIntent={openIntent} />);
}

async function save(testId: string) {
  const button = await screen.findByTestId(testId);
  // The repository is validated after a pause in the typing.
  await waitFor(() => expect(button).not.toBeDisabled(), { timeout: 5000 });
  fireEvent.click(button);
}

/** The guard questions of the last `POST /authorize` that asked some. */
function guardQuestions(): OperationQuestion[] {
  const asked = vi.mocked(askAuthorization).mock.calls.map(([q]) => q.filter((op) => actionOf(op) === "write_guard"));
  return asked.filter((q) => q.length > 0).at(-1) ?? [];
}

beforeEach(() => {
  vi.mocked(askAuthorization).mockReset();
  vi.mocked(createTrigger).mockClear();
  vi.mocked(updateTrigger).mockClear();
  vi.mocked(fetchProjects).mockResolvedValue([]);
  window.localStorage.clear();
  resetToasts();
});

describe("the guard of the Trigger form, refused", () => {
  it("locks the saved guard, and saves the rest without it", async () => {
    refuseGuards(() => true);
    open({ kind: "edit-trigger", trigger: trigger(GUARD) });
    const field = await screen.findByTestId("guard-command-locked");
    expect(field).toHaveValue(GUARD);
    expect(field).toHaveAttribute("readonly");
    expect(screen.queryByTestId("guard-command-input")).toBeNull();
    expect(screen.getByTestId("guard-test-button")).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByTestId("guard-locked-reason")).toHaveTextContent(
      `${WHY} Instead, start the pipeline with a script that ends with pdo skip. See how`,
    );
    expect(guardQuestions()).toEqual([
      { resource: "trigger", verb: { action: "write_guard" }, target: "trg-1", projects: [] },
    ]);

    fireEvent.change(screen.getByTestId("trigger-name-input"), { target: { value: "Weekly" } });
    await save("save-trigger-button");
    await waitFor(() => expect(updateTrigger).toHaveBeenCalledTimes(1));
    const [, sent] = vi.mocked(updateTrigger).mock.calls[0];
    expect(sent.name).toBe("Weekly");
    expect(sent.guard_command).toBeUndefined();
  });

  it("says a new Trigger has no guard, asked where it would launch", async () => {
    refuseGuards(() => true);
    open({ kind: "new-trigger" });
    const field = await screen.findByTestId("guard-command-locked");
    expect(field).toHaveValue("");
    expect(field).toHaveAttribute("placeholder", "No guard");
    expect(guardQuestions()).toEqual([
      { resource: "trigger", verb: { action: "write_guard" }, target: null, projects: [] },
    ]);
  });

  it("gives the script that makes the same check from the pipeline", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    refuseGuards(() => true);
    open({ kind: "edit-trigger", trigger: trigger(GUARD) });
    fireEvent.click(await screen.findByTestId("guard-see-how"));
    const panel = await screen.findByTestId("guard-from-pipeline");
    expect(panel).toHaveTextContent("Check from the pipeline");
    expect(panel).toHaveTextContent("Ask someone who can write guards to remove this one");
    expect(screen.getByTestId("guard-script")).toHaveTextContent(`if ! out=$(${GUARD}); then`);
    fireEvent.click(screen.getByTestId("guard-copy-script"));
    await waitFor(() => expect(useToasts.getState().toasts.map((t) => t.message)).toEqual(["Script copied"]));
    expect(writeText.mock.calls[0][0]).toContain('pdo skip --reason "Nothing to do"');
    Reflect.deleteProperty(navigator, "clipboard");
  });
});

describe("the repository of a Trigger whose guard is refused", () => {
  it("is locked with the refusal's sentence, and sent back as it is", async () => {
    refuseGuards(() => true);
    open({ kind: "edit-trigger", trigger: trigger(GUARD) });
    const field = await screen.findByTestId("target-repo-locked");
    expect(field).toHaveValue("/repos/foo");
    expect(field).toHaveAttribute("readonly");
    expect(screen.getByTestId("repo-locked-reason")).toHaveTextContent(`${WHY} The guard runs in this repository.`);
    fireEvent.change(screen.getByTestId("trigger-name-input"), { target: { value: "Weekly" } });
    await save("save-trigger-button");
    await waitFor(() => expect(updateTrigger).toHaveBeenCalledTimes(1));
    expect(vi.mocked(updateTrigger).mock.calls[0][1].target_repo).toBe("/repos/foo");
  });

  it("stays free without a guard, and on a new Trigger", async () => {
    refuseGuards(() => true);
    open({ kind: "edit-trigger", trigger: trigger() });
    await screen.findByTestId("guard-command-locked");
    expect(screen.queryByTestId("target-repo-locked")).toBeNull();
  });

  it("stays the Trigger's when another Projet is chosen", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([project("shop", "/repos/foo"), project("blog", "/repos/blog")]);
    refuseGuards(() => true);
    open({ kind: "edit-trigger", trigger: { ...trigger(GUARD), project_id: "shop" } });
    await screen.findByTestId("target-repo-locked");
    await chooseProject("blog");
    // Asked again for the Projet chosen.
    expect(await screen.findByTestId("target-repo-locked")).toHaveValue("/repos/foo");
    expect(await screen.findByTestId("repo-locked-error")).toBeInTheDocument();
    expect(screen.getByTestId("save-trigger-button")).toBeDisabled();
  });

  it("comes back when the Projet chosen is the one that refuses", async () => {
    vi.mocked(fetchProjects).mockResolvedValue([project("shop", "/repos/foo"), project("blog", "/repos/blog")]);
    refuseGuards((q) => q.projects?.includes("blog") ?? false);
    open({ kind: "edit-trigger", trigger: { ...trigger(GUARD), project_id: "shop" } });
    await screen.findByTestId("guard-command-input");
    await waitFor(() => expect(document.getElementById("launch-project")).toHaveTextContent("shop"));
    await chooseProject("blog");
    await waitFor(() => expect(screen.getByTestId("target-repo-locked")).toHaveValue("/repos/foo"));
    expect(await screen.findByTestId("guard-command-locked")).toHaveValue(GUARD);
  });
});

describe("the guard of the Trigger form, allowed", () => {
  it("removes an emptied guard", async () => {
    refuseGuards(() => false);
    open({ kind: "edit-trigger", trigger: trigger(GUARD) });
    const field = await screen.findByTestId("guard-command-input");
    await waitFor(() => expect(field).toHaveValue(GUARD));
    fireEvent.change(field, { target: { value: "" } });
    await save("save-trigger-button");
    await waitFor(() => expect(updateTrigger).toHaveBeenCalledTimes(1));
    expect(vi.mocked(updateTrigger).mock.calls[0][1].guard_command).toBe("");
  });
});
