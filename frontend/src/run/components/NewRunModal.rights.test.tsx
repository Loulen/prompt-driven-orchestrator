/**
 * CORE-5: the New Run form follows the rights of the caller, as the question
 * of authorization (`POST /authorize`) answers them: no loupe when the disk
 * may not be browsed, the repositories of the allowed Projets grouped by
 * Projet, the hidden Projets counted; and the `run/new` sections learn the
 * Projet of the target repository.
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, fireEvent, waitFor } from "@testing-library/react";
import NewRunModal from "./NewRunModal";
import { useRunCreationRightsStore } from "../store/runCreationRightsStore";
import { runCreationQuestions, runCreationRights, UNKNOWN_RIGHTS } from "../model/runCreationRights";
import { useRecentReposStore } from "../../stores/recentReposStore";
import type { Project } from "../../workspace/model/project";
import type { Trigger } from "../../shared/generated/Trigger";
import type { Decision, OperationQuestion } from "../../shared/authorization/api";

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
  validateRepo: vi.fn().mockResolvedValue({ valid: false, error: "nope" }),
  listBranches: vi.fn().mockResolvedValue({ branches: [], last_fetch_at: null, fetch_error: null }),
  fetchRemotes: vi.fn().mockResolvedValue({ branches: [], last_fetch_at: null, fetch_error: null }),
  fetchRecentRepos: vi.fn().mockResolvedValue([]),
}));
vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(),
}));
// The sections show the context they receive.
vi.mock("../../shared/extensions/ExtensionSections", () => ({
  default: ({ extra }: { extra: unknown }) => (
    <pre data-testid="run-new-context">{JSON.stringify(extra)}</pre>
  ),
}));

const { askAuthorization } = await import("../../shared/authorization/api");

function project(id: string, name: string, members: string[]): Project {
  return { id, name, members, attributes: {} } as unknown as Project;
}
const PDO = project("p1", "PDO", ["/home/bob/code/PDO-v2", "/home/bob/code/pdo-docs"]);
const EXT = project("p2", "pdo-widgets", ["/home/bob/code/pdo-widgets"]);
const SECRET = project("p3", "Secret", ["/home/bob/code/secret"]);

/** Bob: no loupe, no Run in no Projet, Runs in PDO and pdo-widgets only. */
function answerAsBob(questions: OperationQuestion[]): Decision[] {
  return questions.map((q) => {
    const allowed =
      q.resource === "run" && (q.projects ?? []).some((p) => p === "p1" || p === "p2");
    return allowed ? { decision: "allow" } : { decision: "deny", reason: "not a Developer there" };
  });
}

beforeEach(() => {
  vi.mocked(askAuthorization).mockReset();
  window.localStorage.clear();
  useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [PDO, EXT, SECRET] });
  useRecentReposStore.setState({ recentRepos: [] });
});

const repoField = () => screen.getByTestId("target-repo-input") as HTMLInputElement;

function renderModal() {
  return render(<NewRunModal open={true} onClose={() => {}} onCreated={() => {}} />);
}

const SHARED = "/home/bob/code/shared-lib";

describe("New Run without reading the disk: the repositories of the caller's Projets", () => {
  const PDO_SHARED = project("p1", "PDO", ["/home/bob/code/PDO-v2", SHARED]);
  const EXT_SHARED = project("p2", "pdo-widgets", ["/home/bob/code/pdo-widgets", SHARED]);

  beforeEach(() => {
    useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [PDO_SHARED, EXT_SHARED, SECRET] });
    vi.mocked(askAuthorization).mockImplementation(async (q) => answerAsBob(q));
  });

  it("opens on no Projet and searches every Projet's repositories, typing no path", async () => {
    renderModal();
    await waitFor(() => expect(repoField()).toHaveAttribute("placeholder", "Search your Projects' repositories"));
    expect(screen.getByTestId("project-combobox")).toHaveTextContent("Pick a project…");
    fireEvent.focus(repoField());
    fireEvent.change(repoField(), { target: { value: "/tmp/mine" } });
    expect(screen.getByTestId("repo-no-match")).toHaveTextContent("No repository matches.");
    fireEvent.keyDown(repoField(), { key: "Enter" });
    fireEvent.blur(repoField());
    expect(repoField().value).toBe("");
    expect(screen.queryByTestId("repo-error")).toBeNull();

    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    expect(screen.getAllByTestId("repo-group").map((g) => g.getAttribute("aria-label"))).toEqual(["PDO", "pdo-widgets"]);
    // The repository of both Projets is under each, marked with the other one.
    const also = screen.getAllByTestId("repo-also-in");
    expect(also.map((a) => a.textContent)).toEqual(["+1", "+1"]);
    expect(also.map((a) => a.getAttribute("title"))).toEqual(["Also in pdo-widgets", "Also in PDO"]);
    // No sentence closes the list, and no Projet where a Run may not be created.
    expect(screen.queryByTestId("repo-groups-note")).toBeNull();
    expect(screen.queryByText("/home/bob/code/secret")).toBeNull();
  });

  it("does not open on a recent repository of both Projets, which would ask to pick its Project", async () => {
    useRecentReposStore.setState({ recentRepos: [SHARED, "/home/bob/code/pdo-widgets"] });
    renderModal();
    await waitFor(() => expect(repoField()).toHaveAttribute("placeholder", "Search your Projects' repositories"));
    await waitFor(() => expect(repoField().value).toBe("/home/bob/code/pdo-widgets"));
    expect(screen.queryByTestId("primary-ambiguous")).toBeNull();
  });

  it("sets the Projet from the repository picked under it, then empties a repository the next Projet lacks", async () => {
    renderModal();
    await waitFor(() => expect(repoField()).toHaveAttribute("placeholder", "Search your Projects' repositories"));
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    const widgets = screen.getAllByTestId("repo-group").find((g) => g.getAttribute("data-project-id") === "p2")!;
    const shared = Array.from(widgets.querySelectorAll("[data-testid=repo-group-item]")).find(
      (i) => i.getAttribute("title") === SHARED,
    )!;
    fireEvent.mouseDown(shared);

    expect(repoField().value).toBe(SHARED);
    expect(screen.getByTestId("project-combobox")).toHaveTextContent("pdo-widgets");
    expect(screen.getByTestId("project-from-repo")).toHaveTextContent("set from the repo");

    // PDO holds it too: it stays, the mark goes.
    fireEvent.click(screen.getByTestId("project-combobox"));
    fireEvent.mouseDown(screen.getAllByTestId("project-option").find((o) => o.getAttribute("data-project-id") === "p1")!);
    expect(repoField().value).toBe(SHARED);
    expect(screen.queryByTestId("project-from-repo")).toBeNull();

    // Then the list is PDO's, and a repository of pdo-widgets only is emptied
    // when PDO is chosen again over it.
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    expect(screen.getAllByTestId("repo-group").map((g) => g.getAttribute("aria-label"))).toEqual(["PDO"]);
    fireEvent.click(screen.getByTestId("project-combobox"));
    fireEvent.mouseDown(screen.getAllByTestId("project-option").find((o) => o.getAttribute("data-project-id") === "p2")!);
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    fireEvent.mouseDown(
      screen.getAllByTestId("repo-group-item").find((i) => i.getAttribute("title") === "/home/bob/code/pdo-widgets")!,
    );
    fireEvent.click(screen.getByTestId("project-combobox"));
    fireEvent.mouseDown(screen.getAllByTestId("project-option").find((o) => o.getAttribute("data-project-id") === "p1")!);
    expect(repoField().value).toBe("");
  });
});

describe("New Run under the rights of the caller (CORE-5)", () => {
  it("asks at each open, then greys the loupe and offers the allowed Projets' repositories", async () => {
    vi.mocked(askAuthorization).mockImplementation(async (q) => answerAsBob(q));
    renderModal();

    // CORE-205: the loupe stays, greyed with the refusal's sentence.
    await waitFor(() => expect(screen.getByTestId("repo-browse-trigger")).toHaveAttribute("aria-disabled", "true"));
    expect(askAuthorization).toHaveBeenCalledTimes(1);
    expect(vi.mocked(askAuthorization).mock.calls[0][0][0]).toEqual({
      resource: "repository",
      verb: "read",
    });
    // The greyed loupe says why: no line of help the core would make up.
    expect(screen.queryByTestId("repo-help")).toBeNull();
    // ADR-0087: the allowed Projets head the form, « No project » is not offered
    // (no Run in no Projet, nor the disk), and the hidden one is said.
    fireEvent.click(screen.getByTestId("project-combobox"));
    expect(screen.getAllByTestId("project-option").map((o) => o.getAttribute("data-project-id"))).toEqual([
      "p1",
      "p2",
    ]);
    expect(screen.queryByTestId("project-option-none")).toBeNull();
    expect(screen.getByTestId("project-combobox-note")).toHaveTextContent(
      "1 Project(s) hidden: you can't create Runs there.",
    );
    // No Projet chosen yet, the repository field offers every allowed Projet's
    // repositories; chosen, that Projet's.
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    expect(screen.getAllByTestId("repo-group").map((g) => g.getAttribute("aria-label"))).toEqual(["PDO", "pdo-widgets"]);
    fireEvent.mouseDown(screen.getAllByTestId("project-option").find((o) => o.getAttribute("data-project-id") === "p1")!);
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    const groups = screen.getAllByTestId("repo-group").map((g) => g.getAttribute("aria-label"));
    expect(groups).toEqual(["PDO"]);
    expect(screen.getAllByTestId("repo-group-item").map((i) => i.textContent)).toEqual([
      "~/code/PDO-v2",
      "~/code/pdo-docs",
    ]);
  });

  it("keeps the form as it was when everything is allowed", async () => {
    vi.mocked(askAuthorization).mockImplementation(async (q) =>
      q.map(() => ({ decision: "allow" }) as const),
    );
    renderModal();
    await waitFor(() => expect(useRunCreationRightsStore.getState().rights.known).toBe(true));
    expect(screen.getByTestId("repo-browse-trigger")).toBeInTheDocument();
    expect(screen.queryByTestId("repo-groups-trigger")).toBeNull();
    expect(screen.queryByTestId("repo-help")).toBeNull();
  });

  it("tells the run/new sections the Projet the Run is launched in", async () => {
    vi.mocked(askAuthorization).mockImplementation(async (q) => answerAsBob(q));
    renderModal();
    const context = () => JSON.parse(screen.getByTestId("run-new-context").textContent ?? "{}");
    await waitFor(() => expect(useRunCreationRightsStore.getState().rights.known).toBe(true));
    // Search-only, the form opens on no Projet: picking a repository sets it.
    expect(context().targetProject ?? null).toBeNull();
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    fireEvent.mouseDown(screen.getAllByTestId("repo-group-item").find((i) => i.getAttribute("title") === "/home/bob/code/PDO-v2")!);
    await waitFor(() =>
      expect(context().targetProject).toEqual({ id: "p1", name: "PDO", attributes: {} }),
    );
    fireEvent.click(screen.getByTestId("project-combobox"));
    fireEvent.mouseDown(
      screen.getAllByTestId("project-option").find((o) => o.getAttribute("data-project-id") === "p2")!,
    );
    await waitFor(() =>
      expect(context().targetProject).toEqual({ id: "p2", name: "pdo-widgets", attributes: {} }),
    );
  });

  describe("the repository the form opens on", () => {
    it("is never one of a Projet where a Run may not be created", async () => {
      vi.mocked(askAuthorization).mockImplementation(async (q) => answerAsBob(q));
      useRunCreationRightsStore.setState({
        rights: runCreationRights([PDO, EXT, SECRET], answerAsBob(runCreationQuestions([PDO, EXT, SECRET]))),
      });
      useRecentReposStore.setState({
        recentRepos: ["/home/bob/code/secret", "/home/bob/code/pdo-widgets"],
      });
      renderModal();
      expect(repoField().value).toBe("/home/bob/code/pdo-widgets");
    });

    it("is taken back when the rights arrive after it and refuse it", async () => {
      vi.mocked(askAuthorization).mockImplementation(async (q) => answerAsBob(q));
      useRecentReposStore.setState({ recentRepos: ["/home/bob/code/secret"] });
      renderModal();
      await waitFor(() => expect(useRunCreationRightsStore.getState().rights.known).toBe(true));
      // Search-only, no recent repository is offered: the field is left to search.
      await waitFor(() => expect(repoField().value).toBe(""));
    });

    it("leaves a repository the caller typed alone", async () => {
      let answer: (d: Decision[]) => void = () => {};
      vi.mocked(askAuthorization).mockImplementation(
        (q) => new Promise((resolve) => (answer = () => resolve(answerAsBob(q)))),
      );
      renderModal();
      fireEvent.change(repoField(), { target: { value: "/home/bob/code/secret" } });
      answer([]);
      await waitFor(() => expect(useRunCreationRightsStore.getState().rights.known).toBe(true));
      expect(repoField().value).toBe("/home/bob/code/secret");
    });

    it("is the most recent one when everything is allowed", async () => {
      vi.mocked(askAuthorization).mockImplementation(async (q) =>
        q.map(() => ({ decision: "allow" }) as const),
      );
      useRecentReposStore.setState({ recentRepos: ["/home/bob/code/secret", "/x"] });
      renderModal();
      await waitFor(() => expect(useRunCreationRightsStore.getState().rights.known).toBe(true));
      expect(repoField().value).toBe("/home/bob/code/secret");
    });
  });
});

describe("New Run without reading the disk: the repository a person clicks stays (CORE-716)", () => {
  const SITE_REPO = "/home/bob/code/site";
  const BLOG_REPO = "/home/bob/code/blog";
  // Held by two Projets: the form opens on it only under one of them.
  const DOCS_REPO = "/home/bob/code/docs";
  const SITE = project("p1", "Site", [SITE_REPO]);
  const BLOG = project("p2", "Blog", [BLOG_REPO, DOCS_REPO]);
  const MANUAL = project("p3", "Manual", ["/home/bob/code/other", DOCS_REPO]);
  const withPrimary = (p: Project, primary: string) => ({ ...p, primary_repo: primary }) as Project;

  /** No disk, no Run in no Projet, a Run in every Projet. */
  const answerInProjects = (questions: OperationQuestion[]): Decision[] =>
    questions.map((q) =>
      q.resource === "run" && (q.projects ?? []).length > 0
        ? { decision: "allow" }
        : { decision: "deny", reason: "no" },
    );

  /** The daemon's Projets, Site chosen last, « docs » then « blog » the most recent repositories. */
  async function given(projects: Project[]) {
    const { fetchProjects } = await import("../../workspace/api/projects");
    vi.mocked(fetchProjects).mockResolvedValue(projects);
    window.localStorage.setItem("pdo.newRun.lastProject", "p1");
    useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects });
    useRecentReposStore.setState({ recentRepos: [DOCS_REPO, BLOG_REPO] });
  }

  /** Opened with the rights already known, on Site. */
  async function openOnSite(projects: Project[]) {
    await given(projects);
    vi.mocked(askAuthorization).mockImplementation(async (q) => answerInProjects(q));
    useRunCreationRightsStore.setState({
      rights: runCreationRights(projects, answerInProjects(runCreationQuestions(projects))),
    });
    renderModal();
    await waitFor(() => expect(screen.getByTestId("project-combobox")).toHaveTextContent("Site"));
  }

  /** The answer to the question of authorization is held back until `answer()`. */
  function holdRights() {
    let resolveLast = () => {};
    vi.mocked(askAuthorization).mockImplementation(
      (q) => new Promise((resolve) => (resolveLast = () => resolve(answerInProjects(q)))),
    );
    return async function answer() {
      resolveLast();
      await waitFor(() => expect(useRunCreationRightsStore.getState().rights.known).toBe(true));
    };
  }

  function chooseProject(id: string) {
    fireEvent.click(screen.getByTestId("project-combobox"));
    fireEvent.mouseDown(
      screen.getAllByTestId("project-option").find((o) => o.getAttribute("data-project-id") === id)!,
    );
  }

  function clickRepo(path: string) {
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    fireEvent.mouseDown(screen.getAllByTestId("repo-group-item").find((i) => i.getAttribute("title") === path)!);
  }

  it("keeps the first click after the Project the form opened on is changed", async () => {
    await openOnSite([withPrimary(SITE, SITE_REPO), BLOG, MANUAL]);
    await waitFor(() => expect(repoField().value).toBe(SITE_REPO));
    chooseProject("p2");
    expect(repoField().value).toBe("");
    clickRepo(BLOG_REPO);
    expect(repoField().value).toBe(BLOG_REPO);
  });

  it("keeps the first click after going back and forth between two Projects", async () => {
    await openOnSite([withPrimary(SITE, SITE_REPO), BLOG, MANUAL]);
    await waitFor(() => expect(repoField().value).toBe(SITE_REPO));
    chooseProject("p2");
    chooseProject("p1");
    chooseProject("p2");
    clickRepo(BLOG_REPO);
    expect(repoField().value).toBe(BLOG_REPO);
  });

  it("keeps the prefilled repository clicked before the rights refuse it", async () => {
    await given([SITE, BLOG, MANUAL]);
    const answer = holdRights();
    renderModal();
    await waitFor(() => expect(screen.getByTestId("project-combobox")).toHaveTextContent("Site"));
    expect(repoField().value).toBe(DOCS_REPO);
    clickRepo(DOCS_REPO);
    await answer();
    expect(repoField().value).toBe(DOCS_REPO);
  });

  it("replaces the prefilled repository nobody clicked when the rights refuse it", async () => {
    await given([SITE, BLOG, MANUAL]);
    const answer = holdRights();
    renderModal();
    await waitFor(() => expect(repoField().value).toBe(DOCS_REPO));
    await answer();
    await waitFor(() => expect(repoField().value).toBe(BLOG_REPO));
  });

  it("keeps the prefilled repository when only the recent ones change", async () => {
    await openOnSite([SITE, BLOG, MANUAL]);
    await waitFor(() => expect(repoField().value).toBe(BLOG_REPO));
    act(() => useRecentReposStore.setState({ recentRepos: [SITE_REPO, BLOG_REPO] }));
    expect(repoField().value).toBe(BLOG_REPO);
  });

  it("keeps the prefilled repository the Project chosen holds too", async () => {
    await openOnSite([{ ...SITE, members: [SITE_REPO, BLOG_REPO] }, BLOG, MANUAL]);
    // Held by both, and the last Project chosen holds it: the form opens on it.
    await waitFor(() => expect(repoField().value).toBe(BLOG_REPO));
    chooseProject("p2");
    expect(repoField().value).toBe(BLOG_REPO);
  });

  it("forgets the choice at the next opening", async () => {
    await given([SITE, BLOG, MANUAL]);
    const answer = holdRights();
    const modal = (open: boolean) => <NewRunModal open={open} onClose={() => {}} onCreated={() => {}} />;
    const { rerender } = render(modal(true));
    await waitFor(() => expect(screen.getByTestId("project-combobox")).toHaveTextContent("Site"));
    expect(repoField().value).toBe(DOCS_REPO);
    clickRepo(DOCS_REPO);
    fireEvent.change(repoField(), { target: { value: "" } });
    rerender(modal(false));
    rerender(modal(true));
    await waitFor(() => expect(repoField().value).toBe(DOCS_REPO));
    await answer();
    await waitFor(() => expect(repoField().value).toBe(BLOG_REPO));
  });

  describe("opened again with a repository still in the field", () => {
    const modal = (open: boolean) => <NewRunModal open={open} onClose={() => {}} onCreated={() => {}} />;

    /** Blog and its repository chosen, then the form closed and opened again. */
    async function reopenOnBlog() {
      const projects = [withPrimary(SITE, SITE_REPO), BLOG, MANUAL];
      await given(projects);
      vi.mocked(askAuthorization).mockImplementation(async (q) => answerInProjects(q));
      useRunCreationRightsStore.setState({
        rights: runCreationRights(projects, answerInProjects(runCreationQuestions(projects))),
      });
      const { rerender } = render(modal(true));
      await waitFor(() => expect(repoField().value).toBe(SITE_REPO));
      chooseProject("p2");
      clickRepo(BLOG_REPO);
      rerender(modal(false));
      rerender(modal(true));
      await waitFor(() => expect(screen.getByTestId("project-combobox")).toHaveTextContent("Blog"));
      expect(repoField().value).toBe(BLOG_REPO);
    }

    it("keeps the Project chosen, and empties the repository it lacks", async () => {
      await reopenOnBlog();
      chooseProject("p1");
      expect(repoField().value).toBe("");
      expect(screen.getByTestId("project-combobox")).toHaveTextContent("Site");
      expect(screen.queryByTestId("project-from-repo")).toBeNull();
    });

    it("leaves the field empty when a person who may type a path clears it", async () => {
      await given([SITE, BLOG, MANUAL]);
      vi.mocked(askAuthorization).mockImplementation(async (q) => q.map(() => ({ decision: "allow" }) as const));
      const { rerender } = render(modal(true));
      await waitFor(() => expect(useRunCreationRightsStore.getState().rights.known).toBe(true));
      expect(repoField().value).toBe(DOCS_REPO);
      rerender(modal(false));
      rerender(modal(true));
      fireEvent.change(repoField(), { target: { value: "" } });
      expect(repoField().value).toBe("");
    });

    it("still opens on a recent repository after a Trigger was edited", async () => {
      const projects = [SITE, BLOG, MANUAL];
      await given(projects);
      vi.mocked(askAuthorization).mockImplementation(async (q) => answerInProjects(q));
      useRunCreationRightsStore.setState({
        rights: runCreationRights(projects, answerInProjects(runCreationQuestions(projects))),
      });
      const trigger = { id: "t1", name: "Nightly", pipeline_id: "x", cron: "0 9 * * *", project_id: "p1", target_repo: SITE_REPO } as unknown as Trigger;
      const { rerender } = render(
        <NewRunModal open={true} onClose={() => {}} onCreated={() => {}} openIntent={{ kind: "edit-trigger", trigger }} />,
      );
      await waitFor(() => expect(repoField().value).toBe(SITE_REPO));
      rerender(modal(false));
      rerender(modal(true));
      await waitFor(() => expect(repoField().value).toBe(BLOG_REPO));
    });
  });

  it("keeps the Project chosen before the recent repositories arrive", async () => {
    const projects = [SITE, BLOG, MANUAL];
    await given(projects);
    useRecentReposStore.setState({ recentRepos: [] });
    vi.mocked(askAuthorization).mockImplementation(async (q) => answerInProjects(q));
    useRunCreationRightsStore.setState({
      rights: runCreationRights(projects, answerInProjects(runCreationQuestions(projects))),
    });
    renderModal();
    await waitFor(() => expect(screen.getByTestId("project-combobox")).toHaveTextContent("Site"));
    chooseProject("p3");
    act(() => useRecentReposStore.setState({ recentRepos: [BLOG_REPO] }));
    expect(repoField().value).toBe("");
    expect(screen.getByTestId("project-combobox")).toHaveTextContent("Manual");
  });

  describe("chosen while the form still loads the Projects", () => {
    const modal = (open: boolean) => <NewRunModal open={open} onClose={() => {}} onCreated={() => {}} />;
    const PROJECTS = [withPrimary(SITE, SITE_REPO), BLOG, MANUAL];
    const allowAll = (questions: OperationQuestion[]): Decision[] => questions.map(() => ({ decision: "allow" }));

    /** Opened with the rights known, « blog » prefilled; the form's Projets arrive at `arrive()`. */
    async function openBeforeProjects(answerWith: (questions: OperationQuestion[]) => Decision[]) {
      await given(PROJECTS);
      const { fetchProjects } = await import("../../workspace/api/projects");
      // The skill tiers read them too: every request held back is answered.
      const held: (() => void)[] = [];
      vi.mocked(fetchProjects).mockImplementation(() => new Promise((r) => held.push(() => r(PROJECTS))));
      vi.mocked(askAuthorization).mockImplementation(async (q) => answerWith(q));
      useRunCreationRightsStore.setState({ rights: runCreationRights(PROJECTS, answerWith(runCreationQuestions(PROJECTS))) });
      useRecentReposStore.setState({ recentRepos: [BLOG_REPO] });
      const view = render(modal(true));
      expect(repoField().value).toBe(BLOG_REPO);
      return { ...view, arrive: () => act(async () => held.splice(0).forEach((answer) => answer())) };
    }

    it.each([
      ["the prefilled one", BLOG_REPO],
      ["another one", DOCS_REPO],
    ])("keeps the repository clicked, %s, and its Project", async (_, repo) => {
      const { arrive, rerender } = await openBeforeProjects(answerInProjects);
      clickRepo(repo);
      await arrive();
      expect(repoField().value).toBe(repo);
      expect(screen.getByTestId("project-combobox")).toHaveTextContent("Blog");

      // Closed and opened again, the draft is still there.
      rerender(modal(false));
      rerender(modal(true));
      await arrive();
      expect(repoField().value).toBe(repo);
      expect(screen.getByTestId("project-combobox")).toHaveTextContent("Blog");
    });

    it("keeps the repository typed by a person who reads the disk, in the Project holding it", async () => {
      const { arrive } = await openBeforeProjects(allowAll);
      fireEvent.change(repoField(), { target: { value: `${BLOG_REPO}/` } });
      await arrive();
      expect(repoField().value).toBe(`${BLOG_REPO}/`);
      expect(screen.getByTestId("project-combobox")).toHaveTextContent("Blog");
    });

    it("leaves the field cleared by hand empty", async () => {
      const { arrive } = await openBeforeProjects(allowAll);
      fireEvent.change(repoField(), { target: { value: "" } });
      await arrive();
      expect(screen.getByTestId("project-combobox")).toHaveTextContent("Site");
      expect(repoField().value).toBe("");
    });

    it.each([
      ["search-only", answerInProjects],
      ["with the disk", allowAll],
    ])("opens on the last Project and its primary when nobody chose, %s", async (_, answerWith) => {
      const { arrive } = await openBeforeProjects(answerWith);
      await arrive();
      expect(repoField().value).toBe(SITE_REPO);
      expect(screen.getByTestId("project-combobox")).toHaveTextContent("Site");
    });

    it("takes the primary again at the next opening, whatever was chosen in the previous one", async () => {
      const { arrive, rerender } = await openBeforeProjects(allowAll);
      await arrive();
      fireEvent.change(repoField(), { target: { value: "" } });
      rerender(modal(false));
      rerender(modal(true));
      expect(repoField().value).toBe(SITE_REPO);
    });
  });

  it("keeps the repository chosen when the rights refuse the Project the form opened on", async () => {
    await given([withPrimary(SITE, SITE_REPO), withPrimary(BLOG, BLOG_REPO), MANUAL]);
    let answer = () => {};
    vi.mocked(askAuthorization).mockImplementation(
      (q) =>
        new Promise((resolve) => {
          // The disk, and a Run anywhere but in Site.
          answer = () => resolve(q.map((o) => ((o.projects ?? []).includes("p1") ? { decision: "deny", reason: "no" } : { decision: "allow" })));
        }),
    );
    renderModal();
    await waitFor(() => expect(repoField().value).toBe(SITE_REPO));
    fireEvent.change(repoField(), { target: { value: DOCS_REPO } });
    await act(async () => answer());
    expect(screen.getByTestId("project-combobox")).not.toHaveTextContent("Site");
    expect(repoField().value).toBe(DOCS_REPO);
  });
});
