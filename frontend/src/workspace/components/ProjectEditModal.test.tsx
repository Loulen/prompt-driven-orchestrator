import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { useEffect } from "react";
import type { ExtensionEntry } from "../../shared/generated/ExtensionEntry";
import type { UiContribution } from "../../shared/generated/UiContribution";
import type { SectionProps } from "../../shared/extensions/contract";
import { hostReactMajor } from "../../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../../shared/extensions/store";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import ProjectEditModal from "./ProjectEditModal";
import { ApiError } from "../../shared/http/client";
import type { Project } from "../model/project";
import { clickBackdrop } from "../../test/clickBackdrop";

const createProject = vi.fn();
const updateProject = vi.fn();
const addProjectMember = vi.fn();
const removeProjectMember = vi.fn();

vi.mock("../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));

vi.mock("../../settings/api/settings", () => {
  // Defined INSIDE the factory: `vi.mock` is hoisted above module top-level, so a
  // class declared outside would be in its TDZ here.
  class ApiError extends Error {}
  return {
    fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
    ApiError,
    // #586: the harness select fetches /settings for its dynamic options. Resolve
    // it with the embedded floor so claude/opencode are offered.
    fetchSettings: () =>
      Promise.resolve({
        harness_descriptors: {
          path: null,
          names: ["claude", "opencode"],
          harnesses: [
            { name: "claude", source: "builtin", installed: true },
            { name: "opencode", source: "builtin", installed: true },
          ],
          rejected: [],
          reason: null,
        },
      }),
  };
});
// The agentic profiles' API answers with the mock of `../../settings/api/settings` too.
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));

vi.mock("../api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../api/projects")>()),
  fetchProjects: vi.fn().mockResolvedValue([]),
  createProject: (name: string, members?: string[]) => createProject(name, members),
  updateProject: (id: string, req: unknown) => updateProject(id, req),
  addProjectMember: (id: string, path: string) => addProjectMember(id, path),
  removeProjectMember: (id: string, path: string) => removeProjectMember(id, path),
}));

// CORE-522: a local folder is validated as a repository before it joins the candidates.
const validateRepo = vi.fn();
vi.mock("../api/repos", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../api/repos")>()),
  validateRepo: (path: string) => validateRepo(path),
}));
// The explorer is a modal of its own (tested apart): here it picks at once.
vi.mock("./FsExplorerModal", () => ({
  default: ({ onPick, onClose }: { onPick: (path: string) => void; onClose: () => void }) => (
    <button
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

// Notion #7: the provisioning block (collapsed) loads and previews on open.
vi.mock("../api/provisioning", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../api/provisioning")>()),
  fetchProjectProvisioning: vi.fn().mockResolvedValue({ copy: [], hardlink: [], symlink: [] }),
  previewProvisioning: vi.fn().mockResolvedValue({ entries: [], rules: [], conflicts: [] }),
}));

// CORE-382: the Projet layer of the declared variables, over the instance's.
const fetchInstanceEnv = vi.fn();
const fetchProjectEnv = vi.fn();
const saveProjectEnv = vi.fn();
vi.mock("../api/envVars", () => ({
  fetchInstanceEnv: () => fetchInstanceEnv(),
  fetchProjectEnv: (id: string) => fetchProjectEnv(id),
  saveProjectEnv: (id: string, vars: unknown) => saveProjectEnv(id, vars),
  saveInstanceEnv: vi.fn(),
}));

beforeEach(() => {
  fetchInstanceEnv.mockReset().mockResolvedValue([]);
  fetchProjectEnv.mockReset().mockResolvedValue([]);
  saveProjectEnv.mockReset().mockImplementation((_id: string, vars: unknown) => Promise.resolve(vars));
  createProject.mockReset();
  validateRepo.mockReset();
  updateProject.mockReset();
  addProjectMember.mockReset();
  removeProjectMember.mockReset();
});

function renderModal(overrides: Partial<React.ComponentProps<typeof ProjectEditModal>> = {}) {
  const onClose = vi.fn();
  const onSaved = vi.fn();
  render(
    <ProjectEditModal
      initialProject={null}
      initialName="front"
      initialMemberPaths={["/repos/front"]}
      availableRepos={["/repos/front", "/repos/back"]}
      projects={[]}
      onClose={onClose}
      onSaved={onSaved}
      {...overrides}
    />,
  );
  return { onClose, onSaved };
}

/** The member row whose `data-path` matches, from `project-member-row`. */
function memberRow(path: string): HTMLElement {
  const rows = screen.getAllByTestId("project-member-row");
  const row = rows.find((r) => r.getAttribute("data-path") === path);
  if (!row) throw new Error(`no member row for ${path}`);
  return row;
}

describe("ProjectEditModal", () => {
  it("names the other projects holding a repo, and leaves it free to check (ADR-0087)", () => {
    const other: Project = {
      id: "p2",
      name: "Other",
      harness: undefined,
      members: ["/repos/back"],
    };
    renderModal({ projects: [other] });

    const backCheckbox = within(memberRow("/repos/back")).getByTestId(
      "project-member-checkbox",
    ) as HTMLInputElement;
    expect(backCheckbox).not.toBeDisabled();
    expect(within(memberRow("/repos/back")).getByTestId("project-member-also-in").textContent).toBe(
      "also in Other",
    );
    expect(within(memberRow("/repos/front")).queryByTestId("project-member-also-in")).toBeNull();
  });

  it("chooses the default primary among the members and saves it", async () => {
    const user = userEvent.setup();
    const project: Project = {
      id: "p1",
      name: "front",
      members: ["/repos/front", "/repos/back"],
      primary_repo: "/repos/front",
    };
    updateProject.mockResolvedValue(project);
    renderModal({
      initialProject: project,
      initialMemberPaths: project.members,
    });
    expect(within(memberRow("/repos/front")).getByTestId("project-member-primary")).toBeTruthy();

    await user.click(within(memberRow("/repos/back")).getByTestId("project-member-make-primary"));
    expect(within(memberRow("/repos/back")).getByTestId("project-member-primary")).toBeTruthy();
    await user.click(screen.getByTestId("project-edit-save"));

    await waitFor(() =>
      expect(updateProject).toHaveBeenCalledWith("p1", { primary_repo: "/repos/back" }),
    );
  });

  it("creates a project with the checked members, then sets its harness, on save", async () => {
    const user = userEvent.setup();
    createProject.mockResolvedValue({
      id: "p9",
      name: "front",
      harness: null,
      members: ["/repos/front", "/repos/back"],
    });
    updateProject.mockResolvedValue({});
    addProjectMember.mockResolvedValue({});
    const { onSaved, onClose } = renderModal();

    // Attach the second repo too, and pose a harness on the Projet (#586: a custom
    // sectioned dropdown — open it and pick opencode).
    fireEvent.click(
      within(memberRow("/repos/back")).getByTestId("project-member-checkbox"),
    );
    await user.click(screen.getByTestId("project-harness-select"));
    await user.click(
      await screen.findByTestId("project-harness-select-option-opencode"),
    );
    fireEvent.click(screen.getByTestId("project-edit-save"));

    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(createProject).toHaveBeenCalledWith("front", ["/repos/front", "/repos/back"]);
    expect(updateProject).toHaveBeenCalledWith("p9", { harness: "opencode" });
    // The members travelled with the creation: no separate attach.
    expect(addProjectMember).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  // #930 FP: an extension refusing only updates must not break naming a group.
  it("keeps its hidden harness select out of the tab order (CORE-232)", () => {
    renderModal();
    expect(screen.getByTestId("project-harness-hidden")).toHaveAttribute("inert");
  });

  it("names a group with no settings in one creation, without any update", async () => {
    createProject.mockResolvedValue({
      id: "p9",
      name: "front",
      harness: null,
      members: ["/repos/front"],
    });
    const { onSaved, onClose } = renderModal();

    fireEvent.click(screen.getByTestId("project-edit-save"));

    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(createProject).toHaveBeenCalledWith("front", ["/repos/front"]);
    expect(updateProject).not.toHaveBeenCalled();
    expect(addProjectMember).not.toHaveBeenCalled();
    expect(onSaved).toHaveBeenCalled();
  });

  it("keeps a created project when a later step is refused, and a retry edits it", async () => {
    const user = userEvent.setup();
    createProject.mockResolvedValue({
      id: "p9",
      name: "front",
      harness: null,
      members: ["/repos/front"],
    });
    updateProject.mockRejectedValue(new ApiError("operation refused: updates are frozen"));
    const { onSaved, onClose } = renderModal();

    await user.click(screen.getByTestId("project-harness-select"));
    await user.click(
      await screen.findByTestId("project-harness-select-option-opencode"),
    );
    fireEvent.click(screen.getByTestId("project-edit-save"));

    await waitFor(() =>
      expect(screen.getByTestId("project-edit-error").textContent).toBe(
        "operation refused: updates are frozen",
      ),
    );
    // The Projet exists: the list refreshes and the modal now edits it.
    expect(onSaved).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByTestId("project-edit-modal").textContent).toContain("Edit project");

    fireEvent.click(screen.getByTestId("project-edit-save"));
    await waitFor(() => expect(updateProject).toHaveBeenCalledTimes(2));
    expect(createProject).toHaveBeenCalledTimes(1);
    expect(updateProject).toHaveBeenLastCalledWith(
      "p9",
      expect.objectContaining({ name: "front", harness: "opencode" }),
    );
    expect(addProjectMember).not.toHaveBeenCalled();
  });

  it("renames and diffs members for an existing project (adds new, removes dropped)", async () => {
    const existing: Project = {
      id: "p1",
      name: "Product",
      harness: "claude",
      members: ["/repos/front"],
    };
    updateProject.mockResolvedValue({});
    addProjectMember.mockResolvedValue({});
    removeProjectMember.mockResolvedValue({});
    const { onSaved } = renderModal({
      initialProject: existing,
      initialName: "Product",
      initialMemberPaths: ["/repos/front"],
    });

    // Drop /repos/front, add /repos/back, rename.
    fireEvent.click(
      within(memberRow("/repos/front")).getByTestId("project-member-checkbox"),
    );
    fireEvent.click(
      within(memberRow("/repos/back")).getByTestId("project-member-checkbox"),
    );
    fireEvent.change(screen.getByTestId("project-name-input"), {
      target: { value: "Renamed" },
    });
    fireEvent.click(screen.getByTestId("project-edit-save"));

    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(updateProject).toHaveBeenCalledWith("p1", { name: "Renamed", harness: "claude" });
    expect(addProjectMember).toHaveBeenCalledWith("p1", "/repos/back");
    expect(removeProjectMember).toHaveBeenCalledWith("p1", "/repos/front");
    // The existing project is NOT re-created.
    expect(createProject).not.toHaveBeenCalled();
  });

  it("surfaces a refusal that names the owning project and keeps the modal open", async () => {
    createProject.mockRejectedValue(
      new ApiError("path already belongs to project 'Other'"),
    );
    const { onSaved, onClose } = renderModal();

    fireEvent.click(screen.getByTestId("project-edit-save"));

    await waitFor(() =>
      expect(screen.getByTestId("project-edit-error").textContent).toContain("Other"),
    );
    expect(onSaved).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  // #930: an extension refusing the rename answers 403 with its reason; the
  // modal's existing error shows it, with no extension-specific code.
  it("shows the sentence an extension gave for refusing a rename in the modal's error (CORE-205)", async () => {
    const actual = await vi.importActual<typeof import("../api/projects")>("../api/projects");
    updateProject.mockImplementation(actual.updateProject);
    const fetchMock = vi.fn(async () => ({
      ok: false,
      status: 403,
      json: async () => ({
        error: "operation_refused",
        message: "operation refused: renames are frozen",
        reason: "renames are frozen",
        sentence: "You can't rename Projects. Ask an administrator.",
      }),
    }));
    vi.stubGlobal("fetch", fetchMock);
    const existing: Project = { id: "p1", name: "Product", members: [] };
    const { onSaved, onClose } = renderModal({
      initialProject: existing,
      initialName: "Product",
      initialMemberPaths: [],
    });

    fireEvent.change(screen.getByTestId("project-name-input"), {
      target: { value: "Renamed" },
    });
    fireEvent.click(screen.getByTestId("project-edit-save"));

    await waitFor(() =>
      expect(screen.getByTestId("project-edit-error").textContent).toBe(
        "You can't rename Projects. Ask an administrator.",
      ),
    );
    expect(fetchMock).toHaveBeenCalledWith(
      "/projects/p1",
      expect.objectContaining({ method: "PATCH" }),
    );
    expect(onSaved).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    vi.unstubAllGlobals();
  });

  it("renders the Project provisioning block collapsed, without a Configure button (Notion #7)", async () => {
    renderModal({
      initialProject: { id: "p1", name: "Product", members: ["/repos/front"] },
      initialName: "Product",
    });

    const toggle = screen.getByRole("button", { name: /^Provisioning/ });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    await waitFor(() => expect(screen.getByTestId("provisioning-summary")).toHaveTextContent("none"));
    expect(
      screen.queryByRole("button", { name: /Configure worktree provisioning/ }),
    ).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Copy patterns")).not.toBeInTheDocument();

    await userEvent.click(toggle);
    expect(screen.getByLabelText("Copy patterns")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save provisioning" })).toBeInTheDocument();
  });

  it("adds a local folder, once validated as a repository, as a checked member (CORE-522)", async () => {
    createProject.mockResolvedValue({ id: "p9", name: "front", members: ["/home/me/code/picked"] });
    validateRepo.mockResolvedValueOnce({ valid: false, error: "/home/me/code/picked is not a git repository" });
    renderModal({ initialMemberPaths: [], availableRepos: [] });
    expect(screen.getByText("No repository")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("project-add-local-folder"));
    fireEvent.click(screen.getByTestId("explorer-pick"));
    expect(await screen.findByTestId("project-edit-error")).toHaveTextContent("/home/me/code/picked is not a git repository");
    expect(screen.queryAllByTestId("project-member-row")).toHaveLength(0);

    validateRepo.mockResolvedValueOnce({ valid: true });
    fireEvent.click(screen.getByTestId("project-add-local-folder"));
    fireEvent.click(screen.getByTestId("explorer-pick"));
    await waitFor(() => expect(memberRow("/home/me/code/picked")).toHaveAttribute("data-on", "true"));
    expect(screen.queryByTestId("project-edit-error")).not.toBeInTheDocument();
    expect(screen.getByTestId("project-edit-summary")).toHaveTextContent("1 repo");

    fireEvent.click(screen.getByTestId("project-edit-save"));
    await waitFor(() => expect(createProject).toHaveBeenCalledWith("front", ["/home/me/code/picked"]));
  });

  it("greys Add a local folder, with why, when the caller may not read the disk (CORE-522)", () => {
    renderModal({ browseRefused: "You may not browse the disk" });
    expect(screen.getByTestId("project-add-local-folder")).toHaveAttribute("aria-disabled", "true");
  });

  it("disables Save when the name is blank", () => {
    renderModal({ initialName: "  " });
    expect(screen.getByTestId("project-edit-save")).toBeDisabled();
  });
});

// ADR-0081 (#31): the `project/edit` sections of the extensions take part in
// the modal's Save and Cancel.
describe("ProjectEditModal — Environment (CORE-382)", () => {
  const project: Project = { id: "p1", name: "front", members: ["/repos/front"] };

  beforeEach(() => {
    fetchInstanceEnv.mockResolvedValue([
      { name: "RUSTC_WRAPPER", value: "sccache", secret: false },
      { name: "SCCACHE_DIR", value: "/mnt/cache/sccache", secret: false },
    ]);
    fetchProjectEnv.mockResolvedValue([
      { name: "CARGO_TARGET_DIR", value: "{run_dir}/target", secret: false },
      { name: "GITHUB_TOKEN", value: null, secret: true },
    ]);
    updateProject.mockResolvedValue(project);
  });

  it("shows the instance's variables inherited, the project's editable, and the footer note", async () => {
    renderModal({ initialProject: project, initialMemberPaths: project.members });
    const inherited = await screen.findByTestId("project-env-inherited-RUSTC_WRAPPER");
    expect(within(inherited).getByText("instance")).toBeInTheDocument();
    expect(within(inherited).getByTestId("project-env-override-RUSTC_WRAPPER")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId("project-env-name-0")).toHaveValue("CARGO_TARGET_DIR"));
    expect(screen.getByTestId("project-env-row-0")).toHaveTextContent("project");
    expect(screen.getByTestId("project-env-value-1")).toHaveValue("");
    expect(screen.getByTestId("project-edit-modal")).toHaveTextContent("Applies to sessions launched after saving.");
  });

  it("saves the project layer with the modal, the stored secret re-sent with a null value", async () => {
    const user = userEvent.setup();
    const { onClose } = renderModal({ initialProject: project, initialMemberPaths: project.members });
    await screen.findByTestId("project-env-override-SCCACHE_DIR");
    await waitFor(() => expect(screen.getByTestId("project-env-name-0")).toHaveValue("CARGO_TARGET_DIR"));
    await user.click(screen.getByTestId("project-env-override-SCCACHE_DIR"));
    expect(screen.getByTestId("project-env-name-2")).toHaveValue("SCCACHE_DIR");
    expect(screen.getByTestId("project-env-inherited-SCCACHE_DIR")).toHaveAttribute("data-overridden", "true");
    // The `+` stays on the overridden row and goes to its redefinition (CORE-382 FP).
    const plus = screen.getByTestId("project-env-override-SCCACHE_DIR");
    expect(plus).toHaveAccessibleName("Edit the override of SCCACHE_DIR");
    screen.getByTestId("project-env-name-0").focus();
    await user.click(plus);
    expect(screen.getByTestId("project-env-value-2")).toHaveFocus();
    expect(screen.queryByTestId("project-env-name-3")).toBeNull();
    await user.click(screen.getByTestId("project-edit-save"));
    await waitFor(() =>
      expect(saveProjectEnv).toHaveBeenCalledWith("p1", [
        { name: "CARGO_TARGET_DIR", value: "{run_dir}/target", secret: false },
        { name: "GITHUB_TOKEN", value: null, secret: true },
        { name: "SCCACHE_DIR", value: "/mnt/cache/sccache", secret: false },
      ]),
    );
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("writes no layer when it did not change", async () => {
    const user = userEvent.setup();
    const { onClose } = renderModal({ initialProject: project, initialMemberPaths: project.members });
    await waitFor(() => expect(screen.getByTestId("project-env-name-0")).toHaveValue("CARGO_TARGET_DIR"));
    await user.click(screen.getByTestId("project-edit-save"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(saveProjectEnv).not.toHaveBeenCalled();
  });

  it("greys the layer until it loaded, and never writes it when it failed to load", async () => {
    const user = userEvent.setup();
    let fail: (error: Error) => void = () => {};
    fetchProjectEnv.mockReturnValue(new Promise((_, reject) => (fail = reject)));
    const { onClose } = renderModal({ initialProject: project, initialMemberPaths: project.members });
    await screen.findByTestId("project-env-inherited-RUSTC_WRAPPER");
    expect(screen.getByTestId("project-env-add")).toBeDisabled();
    expect(screen.queryByTestId("project-env-override-RUSTC_WRAPPER")).toBeNull();
    fail(new Error("project env unavailable"));
    expect(await screen.findByTestId("project-env-error")).toHaveTextContent("project env unavailable");
    expect(screen.getByTestId("project-env-add")).toBeDisabled();
    await user.click(screen.getByTestId("project-edit-save"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(saveProjectEnv).not.toHaveBeenCalled();
  });

  it("disables Save on an overridden secret left blank", async () => {
    const user = userEvent.setup();
    fetchInstanceEnv.mockResolvedValue([{ name: "NPM_TOKEN", value: null, secret: true }]);
    renderModal({ initialProject: project, initialMemberPaths: project.members });
    await waitFor(() => expect(screen.getByTestId("project-env-name-0")).toHaveValue("CARGO_TARGET_DIR"));
    await user.click(screen.getByTestId("project-env-override-NPM_TOKEN"));
    expect(screen.getByTestId("project-env-error-2")).toHaveTextContent("Type a value or remove the override");
    expect(screen.getByTestId("project-edit-save")).toBeDisabled();
  });

  it("disables Save on a reserved name, and keeps the modal open on the daemon's refusal", async () => {
    const user = userEvent.setup();
    const { onClose } = renderModal({ initialProject: project, initialMemberPaths: project.members });
    await waitFor(() => expect(screen.getByTestId("project-env-name-0")).toHaveValue("CARGO_TARGET_DIR"));
    await user.click(screen.getByTestId("project-env-add"));
    fireEvent.change(screen.getByTestId("project-env-name-2"), { target: { value: "HOME" } });
    expect(screen.getByTestId("project-env-error-2")).toHaveTextContent("`HOME` is reserved by PDO");
    expect(screen.getByTestId("project-edit-save")).toBeDisabled();

    fireEvent.change(screen.getByTestId("project-env-name-2"), { target: { value: "OK_NAME" } });
    saveProjectEnv.mockRejectedValue(new ApiError("`OK_NAME` refused", { status: 400 }));
    await user.click(screen.getByTestId("project-edit-save"));
    expect(await screen.findByTestId("project-env-error")).toHaveTextContent("`OK_NAME` refused");
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe("ProjectEditModal — a refusal is brought into view (CORE-736)", () => {
  const project: Project = { id: "p1", name: "front", members: ["/repos/front"] };
  const original = Element.prototype.scrollIntoView;
  const scrollIntoView = vi.fn();

  /** The `data-testid` of every element scrolled into view, in order. */
  const scrolled = () => scrollIntoView.mock.instances.map((el) => (el as unknown as HTMLElement).dataset.testid);

  beforeEach(() => {
    scrollIntoView.mockReset();
    Element.prototype.scrollIntoView = scrollIntoView;
    fetchProjectEnv.mockResolvedValue([{ name: "RUST_LOG", value: "info", secret: false }]);
    updateProject.mockResolvedValue(project);
  });
  afterEach(() => {
    // jsdom ships no `scrollIntoView`: do not leave an own `undefined` behind.
    if (original) Element.prototype.scrollIntoView = original;
    else Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  });

  async function openProject() {
    const handlers = renderModal({ initialProject: project, initialMemberPaths: project.members });
    await waitFor(() => expect(screen.getByTestId("project-env-name-0")).toHaveValue("RUST_LOG"));
    return handlers;
  }
  const typeName = (value: string) =>
    fireEvent.change(screen.getByTestId("project-name-input"), { target: { value } });
  const save = () => fireEvent.click(screen.getByTestId("project-edit-save"));

  /** Edit the variable, then have its write refused. */
  async function refuseVariable() {
    saveProjectEnv.mockRejectedValueOnce(new ApiError("`RUST_LOG` refused", { status: 400 }));
    fireEvent.change(screen.getByTestId("project-env-value-0"), { target: { value: "debug" } });
    save();
    await waitFor(() => expect(scrolled()).toEqual(["project-env-error"]));
  }

  it("scrolls to the message of a refused Save, and again when the next one is refused alike", async () => {
    updateProject.mockRejectedValue(new ApiError("no such project"));
    const { onClose } = await openProject();
    typeName("Renamed");
    save();
    await waitFor(() => expect(scrolled()).toEqual(["project-edit-error"]));
    expect(scrollIntoView).toHaveBeenLastCalledWith({ block: "nearest" });
    expect(screen.getByTestId("project-edit-error")).toHaveAttribute("role", "alert");
    expect(screen.getByTestId("project-edit-error").textContent).toBe("no such project");

    save();
    await waitFor(() => expect(scrolled()).toEqual(["project-edit-error", "project-edit-error"]));
    expect(screen.getByTestId("project-name-input")).toHaveValue("Renamed");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("scrolls to the message of a refused variable", async () => {
    const { onClose } = await openProject();
    await refuseVariable();
    expect(scrollIntoView).toHaveBeenLastCalledWith({ block: "nearest" });
    expect(screen.getByTestId("project-env-error")).toHaveTextContent("`RUST_LOG` refused");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("scrolls to the latest refusal, not to an older variable's, and not while the name is corrected", async () => {
    await openProject();
    await refuseVariable();
    updateProject.mockRejectedValueOnce(new ApiError("no such project"));
    save();
    await waitFor(() => expect(scrolled()).toEqual(["project-env-error", "project-edit-error"]));
    expect(screen.getByTestId("project-env-error")).toBeInTheDocument();

    typeName("Renamed");
    expect(screen.queryByTestId("project-edit-error")).toBeNull();
    expect(scrollIntoView).toHaveBeenCalledTimes(2);
  });

  it("does not move the form when the variables fail to load", async () => {
    fetchProjectEnv.mockRejectedValue(new Error("project env unavailable"));
    renderModal({ initialProject: project, initialMemberPaths: project.members });
    expect(await screen.findByTestId("project-env-error")).toHaveTextContent("project env unavailable");
    expect(scrollIntoView).not.toHaveBeenCalled();
  });

  it("closes on a Save accepted after a refusal, scrolling nothing more", async () => {
    updateProject.mockRejectedValueOnce(new ApiError("no such project"));
    const { onClose } = await openProject();
    save();
    await waitFor(() => expect(scrolled()).toEqual(["project-edit-error"]));
    save();
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(scrollIntoView).toHaveBeenCalledTimes(1);
  });

  it("scrolls to the message of a refused local folder, and again when the same one is refused alike", async () => {
    validateRepo.mockResolvedValue({ valid: false, error: "/home/me/code/picked is not a git repository" });
    await openProject();
    const pick = () => {
      fireEvent.click(screen.getByTestId("project-add-local-folder"));
      fireEvent.click(screen.getByTestId("explorer-pick"));
    };
    pick();
    await waitFor(() => expect(scrolled()).toEqual(["project-edit-error"]));

    pick();
    await waitFor(() => expect(scrolled()).toEqual(["project-edit-error", "project-edit-error"]));
    expect(screen.getByTestId("project-edit-error")).toHaveTextContent("/home/me/code/picked is not a git repository");
  });
});

describe("ProjectEditModal — bounded to the window (#940)", () => {
  it("scrolls only its body: title and Save stay outside it, the member list nests in it", () => {
    renderModal();
    // The kit's modal: a title bar, the scrolling body (`d-frame__body`), a footer.
    const modal = screen.getByTestId("project-edit-modal");
    expect(modal).toHaveClass("d-dlg");
    const body = screen.getByTestId("project-edit-body");
    expect(body.closest(".d-frame__body")).not.toBeNull();
    expect(body).not.toHaveTextContent("Name project");
    expect(body).not.toContainElement(screen.getByTestId("project-edit-save"));
    expect(body).not.toContainElement(screen.getByTestId("project-edit-cancel"));
    expect(body).toContainElement(screen.getByTestId("project-name-input"));
    // The member list keeps its own maximum height inside the scrolling body.
    const members = screen.getByTestId("project-members-list");
    expect(body).toContainElement(members);
    expect(members).toHaveClass("ln-mlist");
  });

  it("keeps closing on a backdrop click, not on a click in the body", () => {
    const { onClose } = renderModal();
    fireEvent.click(screen.getByTestId("project-edit-body"));
    expect(onClose).not.toHaveBeenCalled();
    // A click on the dialog itself, outside its frame, is a click on the backdrop.
    clickBackdrop(screen.getByTestId("project-edit-modal"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("ProjectEditModal — the project/edit sections", () => {
  const saved: unknown[] = [];
  const cancelled: string[] = [];
  const bundle = {
    AttachSection: ({ entity, form }: SectionProps) => {
      useEffect(() => {
        if (!form) return undefined;
        const offSave = form.onSave((what) => {
          saved.push(what);
        });
        const offCancel = form.onCancel(() => {
          cancelled.push("attach");
        });
        return () => {
          offSave();
          offCancel();
        };
      }, [form]);
      return <p>{`Attach to ${entity?.name} (${entity?.id ?? "new"})`}</p>;
    },
    RefusingSection: ({ form }: SectionProps) => {
      useEffect(() => form?.onSave(() => Promise.reject(new Error("no note"))), [form]);
      return <p>refusing</p>;
    },
  };
  function serveSections(components: string[]) {
    const entry: ExtensionEntry = {
      id: "demo",
      name: "Demo",
      version: "1.0.0",
      ui: {
        bundle_url: "/ext/demo/ui.js",
        react_major: hostReactMajor(),
        ui_module_major: null,
        locations: [],
        commands: [],
        contributions: components.map((component) => ({
          location: "project/edit",
          id: component,
          label: "Demo",
          type: "section",
          component,
        })) as UiContribution[],
      },
    };
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string) =>
        url === "/ext"
          ? new Response(JSON.stringify([entry]), { status: 200, headers: { "Content-Type": "application/json" } })
          : new Response("not found", { status: 404 }),
      ),
    );
  }

  beforeEach(() => {
    saved.length = 0;
    cancelled.length = 0;
    resetExtensions();
    setBundleLoader(async () => bundle);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    resetExtensions();
  });

  it("shows the section at creation, then hands it the created Projet's id once the core saved", async () => {
    serveSections(["AttachSection"]);
    createProject.mockResolvedValue({ id: "p9", name: "front", harness: null, members: ["/repos/front"] });
    const { onClose } = renderModal();
    expect(await screen.findByText("Attach to front (new)")).toBeInTheDocument();
    // The name follows the field.
    fireEvent.change(screen.getByTestId("project-name-input"), { target: { value: "Front" } });
    expect(screen.getByText("Attach to Front (new)")).toBeInTheDocument();
    expect(saved).toEqual([]);

    fireEvent.click(screen.getByTestId("project-edit-save"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(saved).toEqual([{ kind: "project", id: "p9", name: "Front", attributes: {} }]);
  });

  it("keeps the modal open with the section's error, and runs the cancels on Cancel", async () => {
    serveSections(["AttachSection", "RefusingSection"]);
    const project = {
      id: "p1", name: "front", harness: null, members: ["/repos/front"], attributes: { "demo/x": "1" },
    } as unknown as Project;
    updateProject.mockResolvedValue({});
    const { onClose, onSaved } = renderModal({ initialProject: project });
    expect(await screen.findByText("Attach to front (p1)")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("project-edit-save"));
    expect(await screen.findByTestId("project-edit-error")).toHaveTextContent(
      "An extension section could not save: no note",
    );
    expect(onSaved).toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    expect(saved).toEqual([{ kind: "project", id: "p1", name: "front", attributes: { "demo/x": "1" } }]);

    fireEvent.click(screen.getByTestId("project-edit-cancel"));
    expect(cancelled).toEqual(["attach"]);
    expect(onClose).toHaveBeenCalled();
  });
});
