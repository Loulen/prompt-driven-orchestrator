import { useCallback, useState } from "react";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CloneJob } from "../shared/generated/CloneJob";
import { pickOption, selectOptions, selectTrigger } from "../test/kitSelect";
import { seen } from "../test/seen";
import { branch, held, refuse, remoteBranch, workspaceDaemon, type Sent, type WorkspaceDaemon } from "../test/workspaceDaemon";
import { fetchProjects } from "./api/projects";
import ProjectsPanel from "./components/projects/ProjectsPanel";
import type { Project } from "./model/project";
import type { ProjectsEntry } from "./model/projectsSettings";

/**
 * Settings, Projects: the list on the left, one Project on the right. Each gesture is saved
 * at once and the list is read again, as the page that hosts the panel does.
 */

const API = "/home/me/pay/api";
const WEB = "/home/me/pay/web";
const project = (id: string, name: string, members: string[], over: object = {}) =>
  ({ id, name, harness: null, members, ...over }) as unknown as Project;
const PAY = project("p1", "Payments", [API, WEB], { primary_repo: API, included: [{ path: WEB, read_only: true }] });
const RISK = project("p2", "Risk", [API, "/srv/risk"]);

let daemon: WorkspaceDaemon;
const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));

function Host({ entry, active = true, initial }: { entry?: ProjectsEntry; active?: boolean; initial: Project[] }) {
  const [projects, setProjects] = useState(initial);
  const read = useCallback(() => void fetchProjects().then(setProjects), []);
  const runs = [{ project_id: "p1" }, { project_id: "p1", effective_repo: "/runs/only" }, { project_id: null }, { project_id: "p2" }];
  return <ProjectsPanel projects={projects} runs={runs} home="/home/me" entry={entry} active={active} onChanged={read} />;
}
async function open(seed: Parameters<typeof workspaceDaemon>[0] = {}, props: { entry?: ProjectsEntry; active?: boolean } = {}) {
  const denied = daemon?.state.denied ?? {};
  daemon = workspaceDaemon({ projects: [RISK, PAY], recent: [WEB, "/srv/ops"], ...seed });
  Object.assign(daemon.state.denied, denied);
  daemon.on("GET /repos/remote", ({ query }: Sent) => (query.path === API ? { remote: "git@github.com:acme/api.git" } : { remote: null }));
  daemon.on("GET /repos/branches", { branches: [branch("main"), remoteBranch("origin/next"), branch("pdo/run-12")], last_fetch_at: null, fetch_error: null, default_source: { name: "origin/main", kind: "remote", local: "main" } });
  daemon.on("GET /fs/browse", ({ query }: Sent) => ({ path: query.path ?? "/home/me", parent: "/home", entries: [], truncated: false, error: null }));
  const view = render(<Host {...props} initial={structuredClone(daemon.state.projects)} />);
  await settle();
  return view;
}
const at = (testId: string) => screen.getByTestId(testId);
const click = async (testId: string) => {
  fireEvent.click(at(testId));
  await settle();
};
const type = (testId: string, value: string) => fireEvent.change(at(testId), { target: { value } });
const key = async (testId: string, name: string) => {
  fireEvent.keyDown(at(testId), { key: name });
  await settle();
};
const list = () => seen(at("projects-list"));
const detail = () => seen(at("project-detail"));
const row = (path: string) => screen.getAllByTestId("project-repo-row").find((r) => r.dataset.path === path)!;
const error = () => screen.queryByTestId("project-detail-error")?.textContent ?? null;
const add = async (label: RegExp) => {
  await click("project-add-repo");
  fireEvent.click(screen.getByRole("menuitem", { name: label }));
  await settle();
};
const menu = async () => {
  await click("project-add-repo");
  const lines = seen(screen.getByRole("menu", { name: "Add repository" }));
  await click("project-add-repo");
  return lines;
};

beforeEach(() => {
  vi.useFakeTimers({ now: Date.parse("2026-09-18T12:00:00Z") });
});
afterEach(() => {
  daemon.state.denied = {};
  vi.useRealTimers();
  vi.unstubAllGlobals();
});


describe("the Projects panel", () => {
  it("lists the Projects by name and reads the one chosen, its repositories and what it can add", async () => {
    await open();
    expect(seen(at("projects-list"), { titles: true })).toEqual([
      "[on <briefcase> Payments 2‹2 repos›]‹Payments› [<briefcase> Risk 2‹2 repos›]‹Risk› [<plus> New project]",
    ]);
    expect(detail()).toEqual([
      "Payments [<pencil> Rename project] 2 runs [<sliders-horizontal>Edit] [<trash2> Delete Payments]",
      "Repository Role Source branch Remote",
      "<folder-git2> ~/pay /api [<folder-git2> Primary <chevron-down>] [remote default <chevron-down>] git@github.com:acme/api.git +1 [<x> Remove /home/me/pay/api from the project]",
      "<folder-git2> ~/pay /web [<lock> Included · read-only <chevron-down>] [remote default <chevron-down>] no remote [<x> Remove /home/me/pay/web from the project]",
      "[<plus>Add repository<chevron-down>]",
    ]);
    // Every row keeps the header's columns, an empty one included, and its icon in front.
    const columns = [...at("project-detail-repos").querySelectorAll(".set-rrow")].map((r) => r.childElementCount);
    expect(columns).toEqual([6, 7, 7]);
    expect(seen(row(API), { titles: true })).toEqual([
      "<folder-git2> ~/pay /api [<folder-git2> Primary <chevron-down>]‹Primary›‹Preselected as the target in New Run› [remote default <chevron-down>]‹Source branch of /home/me/pay/api›‹Runs of the Project start from the default branch of the remote (origin/HEAD), fetched› git@github.com:acme/api.git‹git@github.com:acme/api.git› +1‹Also in Risk› [<x> Remove /home/me/pay/api from the project]‹/home/me/pay/api⏎git@github.com:acme/api.git›",
    ]);
    expect(seen(row(WEB), { titles: true })).toEqual([
      "<folder-git2> ~/pay /web [<lock> Included · read-only <chevron-down>]‹Included · read-only› [remote default <chevron-down>]‹Source branch of /home/me/pay/web›‹Runs of the Project start from the default branch of the remote (origin/HEAD), fetched› no remote‹no remote› [<x> Remove /home/me/pay/web from the project]‹/home/me/pay/web›",
    ]);
    for (const path of [API, WEB]) {
      expect(selectTrigger(within(row(path)).getByTestId("project-repo-role"))).toHaveAccessibleName(`Role of ${path}`);
      expect(selectTrigger(within(row(path)).getByTestId("project-repo-branch"))).toHaveAccessibleName(`Source branch of ${path}`);
    }
    expect(selectOptions(within(row(WEB)).getByTestId("project-repo-role"))).toEqual([
      { label: "Primary", hint: "target of New Run", group: null },
      { label: "Included · read-write", hint: null, group: null },
      { label: "Included · read-only", hint: null, group: null },
      { label: "Not included", hint: null, group: null },
    ]);
    // A repository of another Project shows once, under that Project, not again as recent.
    expect(await menu()).toEqual([
      "From my Projects",
      "[<briefcase> /srv/risk Risk]",
      "Recent",
      "[<history> /srv/ops]",
      "---",
      "[<hard-drive> Local folder…]",
      "[<globe> Clone from a URL…]",
      "[<folder-plus> New empty repository… git init]",
    ]);
    daemon.sent(/./);
    fireEvent.click(within(at("projects-list")).getByTitle("Risk"));
    await settle();
    expect(daemon.sent(/remote/)).toEqual(['GET /repos/remote {"path":"/srv/risk"}']); // the other one is known
    expect(detail()).toEqual([
      "Risk [<pencil> Rename project] 1 run [<sliders-horizontal>Edit] [<trash2> Delete Risk]",
      "Repository Role Source branch Remote",
      "<folder-git2> ~/pay /api [<circle-dashed> Not included <chevron-down>] [remote default <chevron-down>] git@github.com:acme/api.git +1 [<x> Remove /home/me/pay/api from the project]",
      "<folder-git2> /srv /risk [<circle-dashed> Not included <chevron-down>] [remote default <chevron-down>] no remote [<x> Remove /srv/risk from the project]",
      "[<plus>Add repository<chevron-down>]",
    ]);
    expect(at("project-detail").dataset.projectId).toBe("p2");
  });

  it("opens on the Project asked for, and asks nothing while its page is hidden", async () => {
    const { unmount } = await open({}, { entry: { projectId: "p2" } });
    expect(at("project-detail").dataset.projectId).toBe("p2");
    unmount();
    const hidden = await open({}, { active: false });
    expect(daemon.sent(/authorize|recent/)).toEqual([]);
    hidden.unmount();
    // The daemon answers 500 questions at most: more are asked in several times.
    await open({ projects: Array.from({ length: 130 }, (_, i) => project(`p${i}`, `P${i}`, [])) });
    const asked = daemon.sent(/authorize/).map((l) => JSON.parse(l.slice(l.indexOf("{"))).operations.length);
    expect(asked).toEqual([500, 22]);
  });

  it("opens the settings of the Project, with every repository it knows, and reads the list again", async () => {
    await open();
    await click("project-more-settings");
    expect(screen.getByRole("dialog")).toHaveAccessibleName("Edit project Payments");
    expect(screen.getAllByTestId("project-member-row").map((r) => r.dataset.path)).toEqual([API, WEB, "/runs/only", "/srv/ops"]);
    fireEvent.change(at("project-name-input"), { target: { value: "Billing" } });
    await click("project-edit-save");
    expect([screen.queryByRole("dialog"), at("project-detail-name").textContent]).toEqual([null, "Billing"]);
  });

  it("renames on Enter or when leaving the field, not on Escape nor for the same name", async () => {
    await open({}, { entry: { projectId: "p1" } });
    const rename = async (value: string, leave: () => unknown) => {
      if (screen.queryByTestId("project-rename")) await click("project-rename");
      type("project-rename-input", value);
      await leave();
      await settle();
      return [daemon.sent(), screen.queryByTestId("project-detail-name")?.textContent, error()];
    };
    const enter = () => key("project-rename-input", "Enter");
    const saved = (name: string) => [`PATCH /projects/p1 {"name":"${name}"}`];
    expect(await rename("  Billing ", enter)).toEqual([saved("Billing"), "Billing", null]);
    expect(await rename("Money", () => fireEvent.blur(at("project-rename-input")))).toEqual([saved("Money"), "Money", null]);
    expect(await rename("Other", () => key("project-rename-input", "Escape"))).toEqual([[], "Money", null]);
    expect(await rename("  ", enter)).toEqual([[], "Money", null]);
    expect(await rename(" Money", enter)).toEqual([[], "Money", null]);
    expect(list()[0]).toContain("[on <briefcase> Money 2]");

    // Refused, the field keeps what was typed; the next gesture clears the sentence.
    daemon.on("PATCH /projects/p1", refuse("A project named Risk exists"));
    expect(await rename("Risk", enter)).toEqual([saved("Risk"), undefined, "A project named Risk exists"]);
    expect(at("project-rename-input")).toHaveValue("Risk");
    daemon.on("PATCH /projects/p1", () => Object.assign(daemon.state.projects.find((p) => p.id === "p1")!, { name: "Riskier" }));
    expect(await rename("Riskier", enter)).toEqual([saved("Riskier"), "Riskier", null]);
  });

  it("sets the role and the source branch of a repository, and takes it out", async () => {
    await open();
    const cell = (path: string, which: "role" | "branch") => within(row(path)).getByTestId(`project-repo-${which}`);
    const pick = async (path: string, which: "role" | "branch", label: string) => {
      pickOption(cell(path, which), label);
      await settle();
      return [daemon.sent(), { ...cell(path, "role").dataset }.role, { ...cell(path, "branch").dataset }.branch];
    };
    const wrote = (path: string, body: object) => [`PATCH /projects/p1/members ${JSON.stringify({ path, ...body })}`];
    expect(await pick(WEB, "role", "Included · read-write")).toEqual([wrote(WEB, { role: "included_read_write" }), "included_read_write", ""]);
    expect(await pick(WEB, "role", "Included · read-write")).toEqual([[], "included_read_write", ""]);
    expect(await pick(WEB, "role", "Not included")).toEqual([wrote(WEB, { role: "not_included" }), "not_included", ""]);
    // The primary gives its place only when another one takes it.
    expect(await pick(API, "role", "Not included")).toEqual([[], "primary", ""]);
    expect(await pick(WEB, "role", "Primary")).toEqual([wrote(WEB, { role: "primary" }), "primary", ""]);
    expect(cell(API, "role").dataset.role).toBe("not_included");

    expect(selectOptions(cell(API, "branch"))).toEqual([
      { label: "remote default", hint: "origin/HEAD", group: null },
      { label: "main", hint: null, group: "Fixed branch" },
      { label: "next", hint: null, group: "Fixed branch" },
    ]);
    expect(await pick(API, "branch", "remote default")).toEqual([[], "not_included", ""]);
    expect(await pick(API, "branch", "next")).toEqual([wrote(API, { source_branch: "next" }), "not_included", "next"]);
    expect(cell(API, "branch").title).toBe("Runs of the Project start from next (its tracking ref)");
    expect(await pick(API, "branch", "remote default")).toEqual([wrote(API, { source_branch: null }), "not_included", ""]);

    daemon.on("PATCH /projects/p1/members", refuse("The branch does not exist"));
    await pick(API, "branch", "main");
    expect([error(), screen.getByRole("alert")]).toEqual(["The branch does not exist", at("project-detail-error")]);
    const take = async (path: string) => {
      fireEvent.click(within(row(path)).getByTestId("project-repo-remove"));
      await settle();
    };
    await take(WEB);
    expect([daemon.sent(/DELETE/), error()]).toEqual([[`DELETE /projects/p1/members {"path":"${WEB}"}`], null]);
    await take(API);
    expect(seen(at("project-detail-repos"))).toEqual(["<folder-git2> No repository"]);
  });

  it("names the branch a repository starts from when nothing fixes it, or when it is not there any more", async () => {
    const gone = project("p1", "Payments", [API, WEB], { source_branches: [{ path: API, branch: "gone" }] });
    const view = await open({ projects: [gone] });
    const cell = (path: string) => within(row(path)).getByTestId("project-repo-branch");
    expect(selectOptions(cell(API)).map((o) => o.label)).toEqual(["remote default", "gone", "main", "next"]);
    view.unmount();

    const source = { name: "trunk", kind: "local_head", local: null, ahead_of_local: null, last_commit_at: null, last_commit_subject: null };
    daemon = workspaceDaemon({ projects: [gone] });
    daemon.on("GET /repos/branches", { branches: [branch("trunk")], last_fetch_at: null, fetch_error: null, default_source: source });
    render(<Host initial={[gone]} />);
    await settle();
    expect([cell(WEB).title, seen(cell(WEB))]).toEqual([
      "No remote: Runs of the Project start from the local HEAD (trunk)",
      ["[trunk · local <chevron-down>]"],
    ]);
    expect(selectOptions(cell(WEB))[0]).toEqual({ label: "trunk · local", hint: "no remote: local HEAD", group: null });
  });

  it("adds a repository of a Project, a recent one, or a folder once the daemon knows it is a repository", async () => {
    await open();
    await add(/risk/);
    await add(/ops/);
    expect(daemon.sent()).toEqual(["/srv/risk", "/srv/ops"].map((path) => `POST /projects/p1/members {"path":"${path}"}`));
    expect(screen.getAllByTestId("project-repo-row").map((r) => r.dataset.path)).toEqual([API, WEB, "/srv/risk", "/srv/ops"]);

    // The explorer starts beside the first repository.
    const addFolder = async (answer: unknown) => {
      daemon.on("GET /repos/validate", answer);
      await add(/Local folder/);
      expect(screen.getByRole("dialog")).toHaveAccessibleName("Add a local repository");
      fireEvent.click(screen.getByRole("button", { name: "Add this repository" }));
      await settle();
      expect(screen.queryByRole("dialog")).toBeNull();
      return [daemon.sent(/browse|validate|members/).map((l) => l.replace(/\{"path":(.*)\}/, "$1")), error()];
    };
    const looked = ['GET /fs/browse "/home/me/pay"', 'GET /repos/validate "/home/me/pay"'];
    expect(await addFolder({ valid: false, error: "bare repository" })).toEqual([looked, "bare repository"]);
    expect(await addFolder({ valid: false })).toEqual([looked, "/home/me/pay is not a git repository"]);
    expect(await addFolder({ valid: true })).toEqual([[...looked, 'POST /projects/p1/members "/home/me/pay"'], null]);
  });

  it("creates an empty repository where asked, and keeps the form when it is refused", async () => {
    await open();
    await add(/New empty/);
    const form = () => seen(at("project-new-repo"));
    expect(form()[0]).toBe("<folder-plus> {Folder of the new repository: ~/} [<folder-open> Choose the parent folder] [Create and add] [<x> Cancel]");
    type("project-new-repo-path", "code/fresh");
    await key("project-new-repo-path", "Enter");
    type("project-new-repo-path", "/ok");
    await key("project-new-repo-path", "k");
    type("project-new-repo-path", "code/fresh");
    expect([daemon.sent(), form()[1]]).toEqual([[], "An absolute path, ending with the folder name"]);
    type("project-new-repo-path", " ~/code/fresh/ ");
    expect(form().slice(1)).toEqual(["Into ~/code · fresh"]);

    // The explorer changes the parent and keeps the name.
    await click("project-new-repo-browse");
    expect(screen.getByRole("dialog")).toHaveAccessibleName("Where to create the repository");
    daemon.on("POST /repos/create", refuse("The folder is not empty"));
    fireEvent.click(screen.getByRole("button", { name: "Create it in this folder" }));
    await settle();
    expect(at("project-new-repo-path")).toHaveValue("~/code/fresh");
    await click("project-new-repo-create");
    expect(form().at(-1)).toBe("The folder is not empty");
    type("project-new-repo-path", "/fresh");
    expect(form().at(-1)).not.toContain("not empty");
    await click("project-new-repo-create");
    await click("project-new-repo-browse");
    fireEvent.click(screen.getByRole("button", { name: "Create it in this folder" }));
    await settle();
    expect(form().slice(1)).toEqual(["Into / · fresh"]);
    const made = held({ path: "/fresh" });
    daemon.on("POST /repos/create", made.answer);
    daemon.sent();
    await key("project-new-repo-path", "Enter");
    await key("project-new-repo-path", "Enter");
    expect(form()[0]).toContain("Creating…");
    await act(async () => made.release());
    await settle();
    expect(daemon.sent()).toEqual([
      "POST /repos/create {\"parent\":\"/\",\"name\":\"fresh\",\"files\":[],\"project_id\":\"p1\"}",
    ]);
    expect(screen.queryByTestId("project-new-repo")).toBeNull();

    await add(/New empty/);
    await key("project-new-repo-path", "Escape");
    expect(screen.queryByTestId("project-new-repo")).toBeNull();
  });
});

describe("a clone into a Project", () => {
  const URL_ = "https://github.com/acme/app.git";
  const job = (over: Partial<CloneJob> = {}): CloneJob => ({
    id: "c1", url: URL_, path: "/clones/acme/app", project_ids: ["p1"], state: "running", reused: false, progress: null, error: null, ...over,
  });
  const form = () => seen(at("project-clone"), { titles: true });
  const running = () => screen.queryAllByTestId("project-clone-job").map((j) => seen(j, { titles: true }));

  it("says where the clone will go, starts it, follows it and shows the repository once it is there", async () => {
    await open();
    daemon.on("GET /repos/clone-target", { path: "/clones/acme/app", cloned: false });
    await add(/Clone from a URL/);
    expect(form()).toEqual([
      "<globe> {URL of the repository to clone: (https://github.com/acme/app.git)} [off Clone and add] [<x> Cancel]",
      "https://, ssh:// or git@host:path full clone‹With the git credentials an extension provides for you, otherwise the daemon's›",
    ]);
    type("project-clone-url", "not a url");
    await key("project-clone-url", "Enter");
    await settle(250);
    expect(daemon.sent(/clone-target|POST .repos/)).toEqual([]);
    type("project-clone-url", "https://github.com/acme");
    await settle(249);
    type("project-clone-url", ` ${URL_} `);
    await key("project-clone-url", "a");
    await settle(249);
    expect(daemon.sent(/clone-target|POST .repos/)).toEqual([]);
    await settle(1);
    expect(daemon.sent(/clone/)).toEqual([`GET /repos/clone-target {"url":"${URL_}","project_id":"p1"}`]);
    expect(form().slice(1)).toEqual([
      "Into /clones/acme /app‹/clones/acme/app› [change] full clone‹With the git credentials an extension provides for you, otherwise the daemon's›",
    ]);

    await click("project-clone-change");
    expect(at("project-clone-path")).toHaveValue("/clones/acme/app");
    type("project-clone-path", " ~/app ");
    daemon.on("POST /repos/clones", refuse("The folder exists"));
    await click("project-clone-start");
    expect(at("project-clone-error")).toHaveTextContent("The folder exists");
    type("project-clone-url", URL_);
    expect(screen.queryByTestId("project-clone-error")).toBeNull();
    daemon.sent();
    const started = held(job());
    daemon.on("POST /repos/clones", started.answer);
    await key("project-clone-url", "Enter");
    expect(form()[0]).toContain("Starting…");
    fireEvent.click(at("project-clone-start"));
    daemon.state.clones = [job({ progress: { phase: "Receiving objects", percent: 50, size: "12 MiB" } })];
    await act(async () => started.release());
    await settle();
    expect(daemon.sent()).toEqual([`POST /repos/clones {"url":"${URL_}","project_id":"p1","path":"~/app"}`]);
    expect([screen.queryByTestId("project-clone"), running()]).toEqual([null, [
      ["<loader-circle: cloning> https://github.com/acme/app.git‹https://github.com/acme/app.git› Starting the clone…‹Starting the clone…› [Cancel]", "→ /clones/acme /app‹/clones/acme/app›‹Joins Payments when the clone is done›"],
    ]]);

    await settle(500);
    expect(running()).toEqual([
      ["<loader-circle: cloning> https://github.com/acme/app.git‹https://github.com/acme/app.git› Receiving objects · 50 % · 12 MiB‹Receiving objects · 50 % · 12 MiB› [Cancel]", "→ /clones/acme /app‹/clones/acme/app›‹Joins Payments when the clone is done›"],
    ]);
    expect(at("project-clone-job").querySelector("[style]")).toHaveStyle({ width: "45%" });
    daemon.state.clones = [job({ state: "done" })];
    daemon.state.projects[1].members.push("/clones/acme/app");
    daemon.sent(/./);
    await settle(500);
    expect([running(), row("/clones/acme/app").title]).toEqual([[], "/clones/acme/app"]);
    // Nothing runs any more: it stops asking.
    daemon.sent(/./);
    await settle(2000);
    expect(daemon.sent(/clones/)).toEqual([]);
  });

  it("adds at once a repository already cloned", async () => {
    await open();
    daemon.on("GET /repos/clone-target", { path: "/clones/acme/app", cloned: true });
    daemon.on("POST /repos/clones", () => {
      daemon.state.projects[1].members.push("/clones/acme/app");
      return job({ state: "done", reused: true });
    });
    await add(/Clone from a URL/);
    type("project-clone-url", URL_);
    await settle(250);
    expect(form()).toEqual([
      "<globe> {URL of the repository to clone: https://github.com/acme/app.git} [Add] [<x> Cancel]",
      "Into /clones/acme /app‹/clones/acme/app› [change] reused‹Already cloned there: reused once the remote accepts your git credentials› full clone‹With the git credentials an extension provides for you, otherwise the daemon's›",
    ]);
    await click("project-clone-start");
    expect(daemon.sent()).toEqual([`POST /repos/clones {"url":"${URL_}","project_id":"p1"}`]);
    expect([screen.queryByTestId("project-clone"), !!row("/clones/acme/app")]).toEqual([null, true]);

    // The target is a help: without it the clone is still possible.
    daemon.on("GET /repos/clone-target", refuse("no"));
    await add(/Clone from a URL/);
    type("project-clone-url", "git@host:a/b.git");
    await settle(250);
    expect(form()[0]).toContain("[Clone and add]");
    expect(form().slice(1)).toEqual([
      "https://, ssh:// or git@host:path full clone‹With the git credentials an extension provides for you, otherwise the daemon's›",
    ]);
    expect(at("project-clone-start")).toBeEnabled();
    // Neither does the target of the former URL stay on screen.
    daemon.on("GET /repos/clone-target", ({ query }: Sent) => (query.url === URL_ ? { path: "/home/me/clones/app", cloned: false } : refuse("no")));
    type("project-clone-url", URL_);
    await settle(250);
    expect(seen(at("project-clone-into"))).toEqual(["~/clones /app"]);
    type("project-clone-url", "git@host:a/b.git");
    await settle(250);
    expect(screen.queryByTestId("project-clone-into")).toBeNull();

    // A clone over before the first look at it is seen as over all the same.
    daemon.on("POST /repos/clones", job({ id: "c7" }));
    await click("project-clone-start");
    daemon.state.clones = [job({ id: "c7", state: "done" })];
    daemon.sent(/./);
    await settle(500);
    expect([running(), daemon.sent(/GET .projects$/)]).toEqual([[], ["GET /projects"]]);
    await add(/Clone from a URL/);
    await key("project-clone-url", "Escape");
    expect(screen.queryByTestId("project-clone")).toBeNull();
  });

  it("follows the clones already running, those of this Project only", async () => {
    const [mine, other] = [job(), job({ id: "c3", project_ids: ["p2"] })];
    await open({ clones: [mine, other] }, { entry: { projectId: "p1" } });
    const seenAfter = async (...clones: CloneJob[]) => {
      daemon.state.clones = clones;
      daemon.sent(/./);
      await settle(500);
      return [running().length, daemon.sent(/GET .projects$/).length];
    };
    expect(await seenAfter(mine, { ...other, state: "done" })).toEqual([1, 0]);
    // The daemon may answer a cancel before the clone has stopped: it is still followed.
    daemon.on("DELETE /repos/clones/c1", mine);
    await click("project-clone-cancel");
    expect(running()[0][0]).toContain("Starting the clone…");
    // Deleted meanwhile in another browser: the panel falls back on the first Project left.
    daemon.state.projects = [RISK];
    expect(await seenAfter({ ...mine, state: "done" })).toEqual([0, 1]);
    expect([list(), at("project-detail").dataset.projectId]).toEqual([["[on <briefcase> Risk 2] [<plus> New project]"], "p2"]);
  });

  it("lets a clone be cancelled, dismissed or tried again, and leaves the other Projects' clones aside", async () => {
    await open({ clones: [job(), job({ id: "c2", state: "failed", error: "Authentication failed" }), job({ id: "c3", project_ids: ["p2"] }), job({ id: "c4", state: "done" })] });
    expect(running()).toEqual([
      ["<loader-circle: cloning> https://github.com/acme/app.git‹https://github.com/acme/app.git› Starting the clone…‹Starting the clone…› [Cancel]", "→ /clones/acme /app‹/clones/acme/app›‹Joins Payments when the clone is done›"],
      ["<circle-x: failed> https://github.com/acme/app.git‹https://github.com/acme/app.git› [Dismiss] [<rotate-ccw>Try again]", "Authentication failed‹Authentication failed›"],
    ]);
    daemon.on("DELETE /repos/clones/c1", () => (daemon.state.clones = daemon.state.clones.filter((c) => c.id !== "c1"), job({ state: "failed", error: "Cancelled" })));
    await click("project-clone-cancel");
    expect(daemon.sent()).toEqual(["DELETE /repos/clones/c1"]);
    expect(running()[0]).toContain("Cancelled‹Cancelled›");
    const failed = screen.getAllByTestId("project-clone-job").at(-1)!;
    fireEvent.click(within(failed).getByTestId("project-clone-retry"));
    await settle();
    expect(daemon.sent()).toEqual(["DELETE /repos/clones/c2"]);
    expect(at("project-clone-url")).toHaveValue(URL_);
    expect(running()).toHaveLength(1);
    fireEvent.click(within(screen.getByTestId("project-clone-job")).getByTestId("project-clone-dismiss"));
    await settle();
    expect([running(), daemon.sent()]).toEqual([[], ["DELETE /repos/clones/c1"]]); // gone for the daemon too
  });
});

describe("creating and deleting a Project", () => {
  it("creates one from its name, with the repositories the page came with", async () => {
    await open({ projects: [] }, { entry: { draft: { name: "pay", members: [API, "/srv/ops"] } } });
    expect(list()).toEqual(["{New project name: pay} [Create]", "with ~/pay/api, /srv/ops"]);
    expect(at("projects-new-members").title).toBe(`${API}\n/srv/ops`);
    type("projects-new-name", "  ");
    await key("projects-new-name", "Enter");
    expect(daemon.sent()).toEqual([]);
    type("projects-new-name", " Shop ");
    daemon.on("POST /projects", refuse("A project named Shop exists"));
    await key("projects-new-name", "Enter");
    expect([at("projects-error").textContent, screen.getByRole("alert"), at("projects-new-name")]).toEqual(["A project named Shop exists", at("projects-error"), at("projects-new-name")]);
    type("projects-new-name", "Shop 2");
    expect(screen.queryByTestId("projects-error")).toBeNull();
    expect(daemon.sent()).toEqual([`POST /projects {"name":"Shop","members":["${API}","/srv/ops"]}`]);
    const made = held(null);
    daemon.on("POST /projects", async ({ body }: Sent) => {
      await made.answer();
      const created = project("p9", "", [], body as object);
      daemon.state.projects.push(created);
      return created;
    });
    await click("projects-new-create");
    expect(list()[0]).toContain("Creating…");
    expect(at("projects-new-name")).toBeDisabled();
    await act(async () => made.release());
    await settle();
    expect(daemon.sent()).toEqual([`POST /projects {"name":"Shop 2","members":["${API}","/srv/ops"]}`]);
    expect([list(), at("project-detail").dataset.projectId]).toEqual([["[on <briefcase> Shop 2 2] [<plus> New project]"], "p9"]);

    await click("projects-new");
    expect(list()[1]).toBe("{New project name: (Project name)} [off Create]");
    type("projects-new-name", "x");
    await key("projects-new-name", "Escape");
    expect(at("projects-new")).toBeInTheDocument();
  });

  it("deletes one after a confirmation that says what stays", async () => {
    await open({ projects: [PAY, project("p2", "Risk", [API])] });
    const ask = async (name: string) => {
      fireEvent.click(within(at("projects-list")).getByTitle(name));
      await click("project-delete");
      return seen(screen.getByRole("dialog"));
    };
    expect(await ask("Payments")).toEqual([
      "Delete project Payments?",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Runs keep it, marked deleted",
      "2 repositories stay on disk",
      "[Cancel] [Delete]",
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    const confirm = async () => {
      fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
      await settle();
    };
    expect((await ask("Risk")).join()).toContain("1 repository stays on disk");
    daemon.on("DELETE /projects/p2", refuse("Risk has a run in progress"));
    await confirm();
    expect([at("projects-error").textContent, at("project-detail").dataset.projectId]).toEqual(["Risk has a run in progress", "p2"]);
    fireEvent.click(within(at("projects-list")).getByTitle("Payments"));
    expect(screen.queryByTestId("projects-error")).toBeNull();
    daemon.sent();
    await ask("Payments");
    await confirm();
    expect([daemon.sent(), at("project-detail").dataset.projectId]).toEqual([["DELETE /projects/p1"], "p2"]);

    daemon.state.projects = [];
    daemon.on("DELETE /projects/p2", null);
    await ask("Risk");
    await confirm();
    expect(seen(at("projects-panel"))).toEqual(["<briefcase> No project yet [<plus>New project]"]);
    await click("projects-new");
    expect(at("projects-new-name")).toHaveFocus();
  });
});

describe("the rights on the Projects", () => {
  it("shows a Project one may only read, greyed, with the reason of each refusal", async () => {
    await open();
    const why = "Ask an owner of Payments.";
    Object.assign(daemon.state.denied, { "project update p1": why, "project delete p1": "Only an admin deletes.", "project create": "You can't create." });
    fireEvent.click(within(at("projects-list")).getByTitle("Risk"));
    await add(/ops/); // the list is read again, and the rights with it
    fireEvent.click(within(at("projects-list")).getByTitle("Payments"));
    await settle();
    expect(detail()).toEqual([
      "Payments [off <pencil> Rename project] 2 runs read-only [off <sliders-horizontal>Edit] [off <trash2> Delete Payments]",
      "Repository Role Source branch Remote",
      "<folder-git2> ~/pay /api [off <folder-git2> Primary <chevron-down>] [off remote default <chevron-down>] git@github.com:acme/api.git +1 [off <x> Remove /home/me/pay/api from the project]",
      "<folder-git2> ~/pay /web [off <lock> Included · read-only <chevron-down>] [off remote default <chevron-down>] no remote [off <x> Remove /home/me/pay/web from the project]",
      "[off <plus>Add repository]",
    ]);
    expect(at("project-read-only").title).toBe(why);
    daemon.sent();
    for (const id of ["project-rename", "project-more-settings", "project-delete", "project-add-repo", "projects-new"]) {
      expect([id, at(id).getAttribute("aria-disabled")]).toEqual([id, "true"]);
      await click(id);
    }
    fireEvent.click(within(row(WEB)).getByTestId("project-repo-remove"));
    await settle();
    expect([daemon.sent(), screen.queryByRole("dialog"), screen.queryByRole("menu"), screen.queryByTestId("projects-new-name")]).toEqual([[], null, null, null]);
    expect(["role", "branch"].map((c) => within(row(WEB)).getByTestId(`project-repo-${c}`).title)).toEqual([why, why]);
    fireEvent.click(within(at("projects-list")).getByTitle("Risk"));
    expect(at("project-rename")).not.toHaveAttribute("aria-disabled");
  });

  it("offers a clone first to who may not browse the daemon's disk", async () => {
    await open({ recent: [WEB, "/srv/ops", "/srv/alone"] });
    expect(await menu()).toContain("[<history> /srv/alone]");
    Object.assign(daemon.state.denied, { "repository read": "You can't browse.", "repository create p2": "You can't create here.", "repository read p2": "no" });
    await add(/ops/);
    expect(await menu()).toEqual([
      "[<globe> Clone from a URL…]",
      "[<folder-plus> New empty repository… git init]",
      "---",
      "[off <hard-drive> Local folder…]",
    ]);
    await click("project-add-repo");
    const folder = screen.getByRole("menuitem", { name: /Local folder/ });
    fireEvent.pointerDown(folder);
    expect(folder).toHaveAccessibleDescription("You can't browse.");
    await click("project-add-repo");
    daemon.on("GET /repos/clone-target", { path: "/clones/a", cloned: false });
    await add(/Clone from a URL/);
    type("project-clone-url", "https://h/a.git");
    await settle(250);
    expect([at("project-clone-change").title, (at("project-clone-change") as HTMLButtonElement).disabled]).toEqual(["You can't browse.", true]);
    await key("project-clone-url", "Escape");

    // The daemon chooses the folder: only a name is asked.
    await add(/New empty/);
    expect(seen(at("project-new-repo"))).toEqual([
      "<folder-plus> {Name of the new repository: (new-repository)} [off Create and add] [<x> Cancel]",
      "A folder name, made in the clones folder",
    ]);
    type("project-new-repo-path", "a/b");
    expect(at("project-new-repo-create")).toBeDisabled();
    type("project-new-repo-path", "fresh");
    expect(seen(at("project-new-repo")).at(-1)).toBe("Into the clones folder · fresh");
    daemon.sent();
    daemon.on("POST /repos/create", { path: "/clones/fresh" });
    await click("project-new-repo-create");
    expect(daemon.sent()).toEqual(["POST /repos/create {\"name\":\"fresh\",\"files\":[],\"project_id\":\"p1\"}"]);

    fireEvent.click(within(at("projects-list")).getByTitle("Risk"));
    await settle();
    expect(await menu()).toEqual([
      "[off <globe> Clone from a URL…]",
      "[off <folder-plus> New empty repository… git init]",
      "---",
      "From my Projects",
      "[<briefcase> ~/pay/web Payments]",
      "[<briefcase> /srv/ops Payments]",
      "---",
      "[off <hard-drive> Local folder…]",
    ]);
  });
});
