import { act, fireEvent, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { MODAL_FRAME_STORAGE_PREFIX, resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";
import { later, Status } from "../test/daemon";
import { local, pipeline, project, remote } from "../test/launchDaemon";
import { API, aroundEachForm, BLOG, daemon, DOCS, drop, file, footer, list, onClose, onCreated, open, pick, pickBranch, pickPipeline, pickProject, posted, press, prompt, refusal, repo, REPOS, row, run, say, settled, SHOP, start, tick, toasts, typeRepo } from "../test/newRunForm";
import { seen } from "../test/seen";
import { announceLaunchOfferChanged } from "./store/useLaunchTargets";

/** New Run, from its opening to `POST /runs`: where the Run works, on which Pipeline, and what the form keeps. */
aroundEachForm();
const NO_REPO = ["<folder-git2>", "{Target repository: (Path or URL)}", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]"];

it("a first Run: its repository, its branch, its Pipeline and its prompt, then the request as filled", async () => {
  const broken = "/home/me/notes";
  start({
    repos: { ...REPOS, [broken]: { refused: "No commit yet" } },
    pipelines: [pipeline("fix", { name: "Fix a bug", node_count: 1 }), pipeline("doc", { name: "Write docs", node_count: 2, prompt_required: false })],
  });
  const { close, reopen } = await open();
  expect(row("Project")).toEqual(["<briefcase>No project yet [<folder-plus>New project]"]);
  expect([row("Repo"), row("Branch"), row("Pipeline"), footer(), run()]).toEqual([NO_REPO, ["(no row)"], ["[off <workflow> Choose a repository first <chevron-down>]"], "claude", "off"]);
  await typeRepo(broken);
  expect([row("Repo").filter((l) => /commit/.test(l)), row("Branch"), row("Pipeline"), footer(), run()]).toEqual([
    ["No commit yet"], ["(no row)"], ["[off <workflow> Choose a repository first <chevron-down>]"], "claude · notes@default branch", "off: No commit yet",
  ]);

  // The verdict lands, with the branches, before a Pipeline is offered; the prompt is still missing.
  await typeRepo(`  ${SHOP} `);
  expect([row("Branch")[0], row("Pipeline"), footer(), run()]).toEqual(["[<laptop> main <chevron-down>]", ["[<workflow> Fix a bug 1n <chevron-down>]"], "1 node · claude · shop@main", "off"]);
  // Nobody waits for the Pipeline: no ring on it, and the keyboard is elsewhere.
  const field = screen.getByTestId("pipeline-select");
  expect([field.dataset.awaiting, document.activeElement === field]).toEqual([undefined, false]);
  await pickBranch("origin/dev");
  say("   ");
  expect([footer(), run()]).toEqual(["1 node · claude · shop@origin/dev", "off"]);
  say("  The login loops ");
  expect(run()).toBe("on");
  expect(seen(screen.getByTestId("new-run-modal"))).toEqual([
    "New Run",
    "[on <play> Run] [<calendar-clock> Trigger]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Name",
    "{off Auto-named: (Auto-named)}",
    "{on }Auto",
    "Where",
    "Project",
    "<briefcase>No project yet [<folder-plus>New project]",
    "Repo",
    "<folder-git2>",
    "{Target repository: /home/me/shop } /home/me /shop",
    "<circle-check> [<chevron-down> Show the repositories]",
    "[<folder-search> Browse folders]",
    "Branch",
    "[<cloud> origin/dev <chevron-down>]",
    "[<cloud> Remote ref — as of the last fetch]",
    "[<plus> Repository]",
    "How",
    "Pipeline",
    "[<workflow> Fix a bug 1n <chevron-down>]",
    "Sandbox",
    "<box> {sandbox-select: (Default (off)) | Off, on the host | full | minimal} <chevron-down>",
    "Agent",
    "[<icon> Inherit claude · — · — <chevron-down>]",
    "Skills",
    "[<sparkles> Skills No skill <chevron-down>]",
    "Env",
    "[<chevron-right> nothing inherited · none set for this Run]",
    "What",
    "Prompt",
    "{Free-text prompt or issue URL: The login loops }",
    "Files",
    "{: ()}",
    "[<paperclip>Attach]",
    "[Provisioning]",
    "[<chevron-right>] none /home/me /shop",
    "1 node · claude · shop@origin/dev",
    "[Cancel] [<play>RunCtrl ↵]",
  ]);
  await press("launch-button");
  expect(posted()).toEqual([{ pipeline: "Fix a bug", pipeline_id: "fix", input: "The login loops", variables: {}, target_repo: SHOP, source_branch: "origin/dev", auto_name: true }]);
  expect([onCreated.mock.calls, onClose.mock.calls.length, daemon.asked(/recent/).length]).toEqual([[["r-new"]], 1, 2]);

  // The next one starts from the same target, with nothing left of the last.
  await close();
  await reopen();
  expect([repo().value.trim(), prompt().value, footer(), run()]).toEqual([SHOP, "", "1 node · claude · shop@origin/dev", "off"]);
  // A Pipeline that finds its own work needs no prompt.
  await pickPipeline("doc");
  expect([footer(), run()]).toEqual(["2 nodes · claude · shop@origin/dev", "on"]);
  await press("launch-button");
  expect([posted()[1].pipeline_id, posted()[1].input]).toEqual(["doc", ""]);
});

it("closed without launching, the draft is there at the next opening, but its provisioning; and the pipelines are read again", async () => {
  start({ recent: [SHOP] });
  const { close, reopen } = await open();
  expect(repo().value).toBe(SHOP);
  await typeRepo(API);
  say("Half a sentence");
  await press("auto-name-checkbox");
  fireEvent.change(screen.getByTestId("run-name-input"), { target: { value: "My run" } });
  await press("provisioning-toggle");
  fireEvent.change(screen.getByRole("textbox", { name: "Copy patterns" }), { target: { value: ".env" } });
  await settled();
  await press("new-run-cancel");
  expect(onClose).toHaveBeenCalledTimes(1);
  await close();
  expect(screen.queryByTestId("new-run-modal")).toBeNull();
  // Closed, it reads nothing.
  const read = daemon.asked().length;
  await act(async () => announceLaunchOfferChanged());
  await settled();
  expect(daemon.asked().slice(read)).toEqual([]);
  daemon.state.pipelines = [pipeline("fix"), pipeline("new", { name: "Made since" })];
  await reopen();
  expect([repo().value, prompt().value, footer()]).toEqual([API, "Half a sentence", "3 nodes · claude · api@main"]);
  expect(row("Provisioning")).toEqual(["[<chevron-right>] none ~ /api"]);
  await press("provisioning-toggle");
  expect(screen.getByRole("textbox", { name: "Copy patterns" })).toHaveValue("");
  // Auto is the instance's again; the name typed waits under it.
  expect(row("Name")).toEqual(["{off Auto-named: (Auto-named)}", "{on }Auto"]);
  await press("auto-name-checkbox");
  expect(row("Name")).toEqual(["{Untitled run: My run}", "{}Auto"]);
  await press("pipeline-select");
  expect(seen(screen.getByTestId("pipeline-select-menu")).join()).toContain("Made since");
});

it("the branch follows the repository: the same name kept when it has it, else its default; launched before the list, the daemon picks", async () => {
  start({ recent: [SHOP], projects: [] });
  await open();
  say("x");
  const sent = async () => (await press("launch-button"), posted().at(-1)!.source_branch);
  await pickBranch("fix/x");
  await typeRepo(API);
  expect(footer()).toBe("3 nodes · claude · api@main");
  await pickBranch("develop");
  await typeRepo(DOCS);
  await typeRepo(API);
  expect(footer()).toBe("3 nodes · claude · api@main");
  await typeRepo(SHOP);
  await pickBranch("fix/x");
  const slow = later({ branches: [local("trunk")], last_fetch_at: null, fetch_error: null });
  daemon.on("GET /repos/branches", slow.answer);
  daemon.on("POST /repos/fetch", slow.answer);
  const read = daemon.asked().length;
  await typeRepo(DOCS);
  expect([footer(), run(), daemon.asked().slice(read)]).toEqual([
    "3 nodes · claude · docs@default branch",
    "on",
    [
      "POST /authorize {\"operations\":[{\"resource\":\"repository\",\"verb\":{\"action\":\"fast_forward\"},\"target\":\"/home/me/docs\",\"projects\":[]}]}",
      "GET /repos/validate?path=/home/me/docs",
      "POST /repos/fetch?path=/home/me/docs",
      "GET /repos/branches?path=/home/me/docs",
    ],
  ]);
  expect(await sent()).toBeUndefined();
  slow.release();
  await settled();
  expect([footer(), daemon.asked(/preview/).at(-1)]).toEqual([
    "3 nodes · claude · docs@trunk",
    "POST /repos/provisioning/preview {\"repository\":\"/home/me/docs\",\"git_ref\":\"trunk\",\"scope\":\"run\",\"rules\":{\"copy\":[],\"hardlink\":[],\"symlink\":[]},\"project_id\":null}",
  ]);
});

it("in a Projet: its primary repository, those it includes, the others on demand; what was chosen last opens the next form", async () => {
  start({ projects: [project("p2", "Blog", [BLOG]), project("p1", "Shop", [SHOP, API, DOCS], { included: [{ path: API, read_only: false }], source_branches: [{ path: SHOP, branch: "origin/dev" }] })], recent: [DOCS] });
  const { close, reopen } = await open();
  expect([row("Project"), repo().value, footer()]).toEqual([["[<briefcase> Blog 1 repo <chevron-down>]"], BLOG, "3 nodes · claude · blog@trunk"]);
  await pickProject("Shop");
  say("x");
  expect([row("Project"), repo().value, row("Branch")[0], row("Also"), footer(), run()]).toEqual([
    ["[<briefcase> Shop 3 repos <chevron-down>]"], SHOP, "[<globe> origin/dev default <chevron-down>]",
    [
      "{on Use /home/me/api as a secondary repository} ~ /api [Read-write <chevron-down>] [<git-branch> main]",
      "{Use /home/me/docs as a secondary repository} ~ /docs",
      "<info>Checked from Shop's defaults (Settings › Projects).",
    ],
    "3 nodes · claude · shop@origin/dev +1 repo", "on",
  ]);
  await tick(`Use ${DOCS} as a secondary repository`);
  await press("launch-button");
  expect(posted()).toEqual([
    { pipeline: "fix", input: "x", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/shop", project_id: "p1", target_repos: [{ repo: "/home/me/shop", base_branch: "origin/dev" }, { repo: "/home/me/api", base_branch: "main", read_only: false }, { repo: "/home/me/docs", base_branch: "trunk", read_only: true }], source_branch: "origin/dev", auto_name: true },
  ]);
  await close();
  await reopen();
  expect([row("Project"), row("Also"), footer()]).toEqual([
    ["[<briefcase> Shop 3 repos <chevron-down>]"],
    [
      "{on Use /home/me/api as a secondary repository} ~ /api [Read-write <chevron-down>] [<git-branch> main]",
      "{on Use /home/me/docs as a secondary repository} ~ /docs [Read-only <chevron-down>] [<git-branch> trunk]",
      "<info>Checked from Shop's defaults (Settings › Projects).",
    ],
    "3 nodes · claude · shop@origin/dev +2 repos",
  ]);
  // Leaving the Projet takes its repositories along; a path of its own needs no Projet.
  await pickProject("Blog");
  expect([row("Also"), footer(), localStorage.getItem("pdo.newRun.lastProject")]).toEqual([["(no row)"], "3 nodes · claude · blog@trunk", "p2"]);
  say("x");
  await typeRepo(DOCS);
  expect([footer(), run(), row("Repo", true)]).toEqual([
    "3 nodes · claude · docs@trunk",
    "off: /home/me/docs is not a repository of Blog.",
    ["<folder-git2>", "{bad Target repository: /home/me/docs}‹/home/me/docs› ~ /docs", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]", "/home/me/docs is not a repository of Blog."],
  ]);
  // The keyboard launches no more than the button.
  fireEvent.keyDown(prompt(), { key: "Enter", ctrlKey: true });
  await typeRepo("/home/me/nowhere");
  expect([footer(), run(), row("Repo", true)]).toEqual([
    "3 nodes · claude · nowhere@default branch",
    "off: Not a git repository",
    ["<folder-git2>", "{bad Target repository: /home/me/nowhere}‹/home/me/nowhere› ~ /nowhere", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]", "Not a git repository"],
  ]);
  await pickProject("No project");
  expect([row("Project"), repo().value, footer(), run()]).toEqual([["[<briefcase> No project <chevron-down>]"], "/home/me/nowhere", "3 nodes · claude · nowhere@default branch", "off: Not a git repository"]);
  await typeRepo(SHOP);
  expect([footer(), run()]).toEqual(["3 nodes · claude · shop@main", "on"]);
  await press("launch-button");
  expect(posted().slice(1)).toEqual([{ pipeline: "fix", input: "x", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/shop", source_branch: "main", auto_name: true }]);

  // The branch the Projet fixes changes in Settings: the form follows, unless one was picked.
  await pickProject("Shop");
  const fix = async (branch: string) => {
    daemon.state.projects = daemon.state.projects.map((p) => (p.id === "p1" ? { ...p, source_branches: [{ path: SHOP, branch }] } : p));
    await act(async () => announceLaunchOfferChanged());
    await settled();
    return footer();
  };
  const branches = [footer(), await fix("fix/x")];
  await pickBranch("main");
  branches.push(await fix("origin/dev"));
  expect(branches).toEqual(["3 nodes · claude · shop@origin/dev +1 repo", "3 nodes · claude · shop@fix/x +1 repo", "3 nodes · claude · shop@main +1 repo"]);
});

it("a repository of two Projets needs its Projet named", async () => {
  start({ projects: [project("p1", "beta", [SHOP, DOCS]), project("p2", "Alpha", [SHOP, DOCS]), project("p3", "Gamma", [SHOP, API])] });
  await open();
  say("x");
  await pickProject("No project");
  await typeRepo(`${SHOP}/`);
  expect([row("Repo", true), run()]).toEqual([
    [
      "<folder-git2>",
      "{bad Target repository: /home/me/shop/}‹/home/me/shop/› ~ /shop",
      "[<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "This repository is in Alpha, beta and Gamma: pick its Project.",
    ],
    "off: This repository is in Alpha, beta and Gamma: pick its Project.",
  ]);
  await typeRepo(`${API}/`);
  expect([row("Repo", true), run()]).toEqual([
    ["<folder-git2>", "{Target repository: /home/me/api/}‹/home/me/api/› ~ /api", "<circle-check>‹Valid git repository› [<chevron-down> Show the repositories]", "[<folder-search> Browse folders]"],
    "on",
  ]);
  await typeRepo(DOCS);
  expect(run()).toEqual("off: This repository is in Alpha and beta: pick its Project.");
});

it("without repository, a Run stays in a Projet, and sends none of the repositories the form still holds", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API], { included: [{ path: API, read_only: true }] })], recent: [SHOP] });
  await open();
  say("Write the plan");
  await press("repo-groups-trigger");
  expect(list("Repositories")).toEqual([
    "Shop‹Shop›",
    "[on <check> <history> ~ /shop]‹/home/me/shop›",
    "[<history> ~ /api]‹/home/me/api›",
    "---",
    "[<square-dashed> No repository work/ folder, no git]‹No repository: work/ folder, no git›",
  ]);
  await pick(/^No repository/);
  expect([row("Repo", true), row("Branch"), row("Also"), row("Provisioning"), footer(), run()]).toEqual([
    [
      "<square-dashed>",
      "{Target repository: (Path or URL)}‹No repository›",
      "[<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "<square-dashed>",
      "No repository. The nodes work in work/ under the Run's folder (under the Runs root, else ~/.pdo/runs/<id>/).",
      "No branch, commit, merge-back, Diff nor Review: only the artifacts remain. The Run stays in Shop.",
    ],
    ["(no row)"],
    ["(no row)"],
    ["(no row)"],
    "3 nodes · claude · no repository",
    "on",
  ]);
  await pickProject("No project");
  expect([row("Repo", true), run()]).toEqual([
    [
      "<square-dashed>",
      "{Target repository: ()}‹No repository› No repository",
      "[<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "<square-dashed>",
      "No repository. The nodes work in work/ under the Run's folder (under the Runs root, else ~/.pdo/runs/<id>/).",
      "No branch, commit, merge-back, Diff nor Review: only the artifacts remain.",
      "A Run without repository stays in a Project: choose one.",
    ],
    "off: A Run without repository stays in a Project: choose one.",
  ]);
  await pickProject("Shop");
  // A repository typed takes the Run back to it, with those the Projet includes.
  await typeRepo(SHOP);
  expect([row("Repo"), row("Branch"), row("Also"), footer()]).toEqual([
    ["<folder-git2>", "{Target repository: /home/me/shop} ~ /shop", "primary <circle-check> [<chevron-down> Show the repositories]", "[<folder-search> Browse folders]"],
    ["[<laptop> main <chevron-down>]", "[<laptop> No upstream branch]"],
    ["{on Use /home/me/api as a secondary repository} ~ /api [Read-only <chevron-down>] [<git-branch> main]", "<info>Checked from Shop's defaults (Settings › Projects)."],
    "3 nodes · claude · shop@main +1 repo",
  ]);
  await press("repo-groups-trigger");
  await pick(/^No repository/);
  await press("launch-button");
  expect(posted()).toEqual([{ pipeline: "fix", input: "Write the plan", variables: {  }, pipeline_id: "fix", project_id: "p1", no_repo: true, auto_name: true }]);
  // With a file, the request is a form: the same, said in text.
  await press("repo-groups-trigger");
  await pick(/^No repository/);
  say("Read this");
  await drop([file("brief.md", "text/markdown", 3)]);
  await press("launch-button");
  expect(posted()[1]).toEqual({ "pipeline": "fix", "input": "Read this", "variables": {}, "pipeline_id": "fix", "project_id": "p1", "no_repo": true, "auto_name": true, "files": ["brief.md (text/markdown, 3)"] });
});

it("a repository is found in the recent ones as it is typed, or by its folder", async () => {
  start({ recent: [SHOP, API, "/home/me/old-shop"] });
  await open();
  await press("repo-list-trigger");
  expect(list("Repositories")).toEqual([
    "Recent‹Recent›",
    "[on <check> <history> ~ /shop]‹/home/me/shop›",
    "[<history> ~ /api]‹/home/me/api›",
    "[<history> ~ /old-shop]‹/home/me/old-shop›",
    "---",
    "[<square-dashed> No repository work/ folder, no git]‹No repository: work/ folder, no git›",
  ]);
  await press("repo-list-trigger");
  expect(screen.queryByRole("listbox")).toBeNull();
  await typeRepo("SHOP");
  expect(list("Repositories")).toEqual([
    "Recent‹Recent›",
    "[<history> ~ /shop]‹/home/me/shop›",
    "[<history> ~ /old-shop]‹/home/me/old-shop›",
    "---",
    "[<square-dashed> No repository work/ folder, no git]‹No repository: work/ folder, no git›",
  ]);
  await pick(/old-shop/);
  expect([repo().value, screen.queryByRole("listbox"), run()]).toEqual(["/home/me/old-shop", null, "off: Not a git repository"]);
  await typeRepo("/home/me/zzz");
  expect(screen.queryByRole("listbox")).toBeNull();
  await typeRepo("");
  expect(list("Repositories").length).toEqual(6);
  fireEvent.blur(repo());
  expect(screen.queryByRole("listbox")).toBeNull();
  fireEvent.keyDown(repo(), { key: "ArrowDown" });
  expect(list("Repositories").length).toEqual(6);
  daemon.on("GET /fs/browse", { path: "/home/me", parent: "/home", entries: [{ name: "shop", is_git_repo: true }, { name: "junk", is_git_repo: false }], is_git_repo: false });
  await press("repo-browse-trigger");
  expect(seen(screen.getByTestId("repo-browser-modal"))).toEqual([
    "[<arrow-up> Up one level] /home /me",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand]",
    "[<folder-git2> shop]",
    "[<folder> junk]",
    "[Cancel] [Select this folder]",
  ]);
});

it("repositories added by hand: each with its branch and its mode, all valid before Run", async () => {
  start({ recent: [SHOP, API] });
  await open();
  say("x");
  await press("add-secondary-repo");
  expect([row("+ repo", true), run(), footer()]).toEqual([
    ["<folder-git2>", "{Secondary repository 1: (Path or URL)}", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]", "[<trash2> Remove secondary repository]"],
    "off",
    "3 nodes · claude · shop@main",
  ]);
  const second = () => screen.getByRole("textbox", { name: "Secondary repository 1" });
  const type = async (path: string) => (fireEvent.change(second(), { target: { value: path } }), settled());
  await type("/home/me/nowhere");
  expect([row("+ repo"), run()]).toEqual([
    [
      "<folder-git2>",
      "{bad Secondary repository 1: /home/me/nowhere} ~ /nowhere",
      "[<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "Not a git repository",
      "[<trash2> Remove secondary repository]",
    ],
    "off",
  ]);
  await type(API);
  expect([row("+ repo"), run(), footer()]).toEqual([
    [
      "<folder-git2>",
      "{Secondary repository 1: /home/me/api} ~ /api",
      "<circle-check> [<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "[read-only] [on writable]",
      "[<trash2> Remove secondary repository]",
      "[<laptop> main <chevron-down>]",
      "[<laptop> No upstream branch]",
    ],
    "on",
    "3 nodes · claude · shop@main +1 repo",
  ]);
  fireEvent.click(screen.getByTestId("secondary-branch-0-trigger"));
  fireEvent.mouseDown(screen.getAllByTestId("secondary-branch-0-option").find((o) => o.dataset.branch === "origin/next")!);
  await settled();
  fireEvent.click(screen.getByRole("radio", { name: "read-only" }));
  await press("launch-button");
  expect(posted()).toEqual([
    { pipeline: "fix", input: "x", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/shop", target_repos: [{ repo: "/home/me/shop", base_branch: "main" }, { repo: "/home/me/api", base_branch: "origin/next", read_only: true }], source_branch: "main", auto_name: true },
  ]);
  // Another repository typed: until its branches are read, the Run takes its default one.
  say("x");
  const slow = later({ branches: [local("main"), remote("origin/next")], last_fetch_at: null, fetch_error: null });
  daemon.on("GET /repos/branches", slow.answer);
  daemon.on("POST /repos/fetch", slow.answer);
  await type(BLOG);
  await press("launch-button");
  expect(posted()[1].target_repos).toEqual([{ repo: SHOP, base_branch: "main" }, { repo: BLOG, read_only: true }]);
  slow.release();
  await settled();
  // The branch chosen before comes back when this one has it.
  expect(row("+ repo").at(-2)).toBe("[<cloud> origin/next <chevron-down>]");
  await press("add-secondary-repo");
  await press("remove-secondary-repo-0");
  expect([row("+ repo"), run()]).toEqual([
    ["<folder-git2>", "{Secondary repository 1: (Path or URL)}", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]", "[<trash2> Remove secondary repository]"],
    "off",
  ]);
});

it("the Pipelines offered: the Projet's, the global ones, the test ones on demand; a default follows the Projet, a choice stays while offered", async () => {
  start({
    projects: [project("p1", "Shop", [SHOP]), project("p2", "Blog", [BLOG]), project("p3", "Empty", [DOCS])],
    pipelines: [
      pipeline("all", { name: "For all" }), pipeline("shop", { name: "Shop fix", validation: { kind: "projects", project_ids: ["p1"] } }),
      pipeline("both", { name: "First for Shop", validation: { kind: "all", project_ids: ["p1"] } }),
      pipeline("test", { name: "On trial", validation: { kind: "none" } }), pipeline("blog", { name: "Blog post", validation: { kind: "projects", project_ids: ["p2"] } }),
    ],
  });
  await open();
  const menu = async () => {
    await press("pipeline-select");
    const shown = seen(screen.getByTestId("pipeline-select-menu"));
    await press("pipeline-select");
    return shown;
  };
  expect([row("Project"), row("Pipeline"), await menu()]).toEqual([
    ["[<briefcase> Blog 1 repo <chevron-down>]"],
    ["[<workflow> Blog post 3n <chevron-down>]"],
    ["<search> {Filter pipelines: (Pipelines)}", "Project pipelines · Blog", "[on <check> Blog post 3n]", "Global pipelines", "[For all 3n]", "[First for Shop 3n]", "[<chevron-right> Show test pipelines 1]"],
  ]);
  // A Projet without any of its own says so.
  await pickProject("Empty");
  expect((await menu()).slice(1, 5)).toEqual(["Project pipelines · Empty", "No pipeline", "Global pipelines", "[on <check> For all 3n]"]);
  await pickProject("Shop");
  expect([row("Pipeline"), await menu()]).toEqual([
    ["[<workflow> Shop fix 3n <chevron-down>]"],
    ["<search> {Filter pipelines: (Pipelines)}", "Project pipelines · Shop", "[on <check> Shop fix 3n]", "[First for Shop 3n]", "Global pipelines", "[For all 3n]", "[<chevron-right> Show test pipelines 1]"],
  ]);
  await press("pipeline-select");
  await press("pipeline-select-show-tests");
  expect(seen(screen.getByTestId("pipeline-select-menu"))).toEqual([
    "<search> {Filter pipelines: (Pipelines)}",
    "Project pipelines · Shop",
    "[on <check> Shop fix 3n]",
    "[First for Shop 3n]",
    "Global pipelines",
    "[For all 3n]",
    "[<chevron-down> Hide test pipelines 1]",
    "Test pipelines · not validated",
    "[On trial 3n]",
  ]);
  await press("pipeline-select-option-test");
  expect(row("Pipeline")).toEqual(["[<workflow> On trial 3n <chevron-down>]"]);
  await pickProject("Blog");
  expect([row("Pipeline"), (await menu()).slice(-2)]).toEqual([["[<workflow> On trial 3n <chevron-down>]"], ["Test pipelines · not validated", "[on <check> On trial 3n]"]]);
  await press("pipeline-select");
  await press("pipeline-select-option-blog");
  await pickProject("Shop");
  expect(row("Pipeline")).toEqual(["[<workflow> Shop fix 3n <chevron-down>]"]);
  await pickProject("No project");
  expect([row("Pipeline"), await menu()]).toEqual([
    ["[<workflow> For all 3n <chevron-down>]"],
    ["<search> {Filter pipelines: (Pipelines)}", "Global pipelines", "[on <check> For all 3n]", "[First for Shop 3n]", "[<chevron-right> Show test pipelines 1]"],
  ]);
  // A Pipeline validated while the form is open is offered at once.
  daemon.state.pipelines = [pipeline("only", { name: "The only one" })];
  await act(async () => announceLaunchOfferChanged());
  await settled();
  const only = [["[<workflow> The only one 3n <chevron-down>]"], ["<search> {Filter pipelines: (Pipelines)}", "Global pipelines", "[on <check> The only one 3n]"]];
  expect([row("Pipeline"), await menu()]).toEqual(only);
  // The same for a Trigger, and while the daemon does not answer.
  await press("mode-trigger");
  expect([row("Pipeline"), await menu()]).toEqual(only);
  await press("mode-run");
  daemon.on("GET /pipelines", new Status(500, { error: "boom" }));
  await act(async () => announceLaunchOfferChanged());
  await settled();
  expect([row("Pipeline"), await menu()]).toEqual(only);
  daemon.on("GET /pipelines", () => daemon.state.pipelines);
  daemon.state.pipelines = [];
  await act(async () => announceLaunchOfferChanged());
  await settled();
  expect([row("Pipeline"), footer(), run()]).toEqual([["[off <workflow> No pipeline <chevron-down>]"], "claude · shop@main", "off"]);
});

it("a Pipeline is filtered by name, from the keyboard alone", async () => {
  start({ recent: [SHOP], pipelines: ["Fix a bug", "Write docs", "Fix the build"].map((name) => pipeline(name.toLowerCase().replaceAll(" ", "-"), { name })) });
  await open();
  await press("pipeline-select");
  const menu = () => screen.queryByTestId("pipeline-select-menu");
  const at = () => (document.activeElement as HTMLElement).dataset.testid ?? document.activeElement?.textContent;
  const key = async (key: string) => (fireEvent.keyDown(document.activeElement!, { key }), settled());
  const filter = async (value: string) => {
    act(() => screen.getByTestId("pipeline-select-filter").focus());
    fireEvent.change(document.activeElement!, { target: { value } });
    await settled();
  };
  expect([at(), seen(menu()!)]).toEqual(["pipeline-select-filter", ["<search> {Filter pipelines: (Pipelines)}", "Global pipelines", "[on <check> Fix a bug 3n]", "[Write docs 3n]", "[Fix the build 3n]"]]);
  await filter("  ");
  expect(seen(menu()!).slice(1)).toEqual(["Global pipelines", "[on <check> Fix a bug 3n]", "[Write docs 3n]", "[Fix the build 3n]"]);
  await filter("fIX ");
  expect([seen(menu()!), [...menu()!.querySelectorAll(".ln-pp__hit")].map((el) => el.textContent)]).toEqual([
    ["<search> {Filter pipelines: fIX } Esc", "Global pipelines", "[on <check> Fix a bug 3n]", "[Fix the build 3n]"],
    ["Fix", "Fix"],
  ]);
  const walk = [];
  for (const k of ["ArrowDown", "ArrowDown", "ArrowUp", "ArrowUp"]) walk.push([k, (await key(k), at())]);
  expect(walk).toEqual([
    ["ArrowDown", "pipeline-select-option-fix-the-build"],
    ["ArrowDown", "pipeline-select-option-fix-a-bug"],
    ["ArrowUp", "pipeline-select-filter"],
    ["ArrowUp", "pipeline-select-option-fix-the-build"],
  ]);
  await key("ArrowDown");
  // The letter goes to the field, once: the browser does not write it too.
  const written = fireEvent.keyDown(document.activeElement!, { key: "t" });
  await settled();
  expect(written).toBe(false);
  expect([at(), seen(menu()!)[0], seen(menu()!).slice(1)]).toEqual(["pipeline-select-filter", "<search> {Filter pipelines: fIX t} Esc", ["Global pipelines", "[Fix t he build 3n]"]]);
  await filter("zzz");
  await key("Enter");
  expect([seen(menu()!), row("Pipeline")]).toEqual([["<search> {Filter pipelines: zzz} Esc", "No pipeline matches “zzz”"], ["[<workflow> Fix a bug 3n <chevron-down>]"]]);
  await key("Escape");
  expect(seen(menu()!)[0]).toEqual("<search> {Filter pipelines: (Pipelines)}");
  await key("Escape");
  expect([menu() === null, onClose.mock.calls.length, at()]).toEqual([true, 0, "pipeline-select"]);
  await press("pipeline-select");
  await filter("build");
  await key("Enter");
  expect([row("Pipeline"), menu() === null, at()]).toEqual([["[<workflow> Fix the build 3n <chevron-down>]"], true, "pipeline-select"]);
  // Opened again, it lists them all; a letter that begins a name filters too, the cursor in the field.
  await press("pipeline-select");
  expect(seen(menu()!)).toEqual(["<search> {Filter pipelines: (Pipelines)}", "Global pipelines", "[Fix a bug 3n]", "[Write docs 3n]", "[on <check> Fix the build 3n]"]);
  await key("ArrowDown");
  const from = at();
  await key("f");
  expect([from, at(), seen(menu()!)]).toEqual([
    "pipeline-select-option-write-docs",
    "pipeline-select-filter",
    ["<search> {Filter pipelines: f} Esc", "Global pipelines", "[F ix a bug 3n]", "[on <check> F ix the build 3n]"],
  ]);
});

it("« Start again » opens on the Run's Pipeline, chosen, and stays the draft of the next opening", async () => {
  start({ recent: [SHOP], pipelines: [pipeline("fix", { name: "Fix" }), pipeline("doc", { name: "Docs" })] });
  const { close, reopen } = await open({ openIntent: { kind: "run", pipelineId: "doc", prefill: { repositories: [API], input: "Again" } } });
  expect([row("Pipeline"), repo().value, prompt().value, row("Name"), footer(), run()]).toEqual([
    ["[<workflow> Docs 3n <chevron-down>]"],
    "/home/me/api",
    "Again",
    ["{off Auto-named: (Auto-named)}", "{on }Auto"],
    "3 nodes · claude · api@main",
    "on",
  ]);
  await close();
  await reopen({ openIntent: undefined });
  expect([row("Pipeline"), repo().value, prompt().value]).toEqual([["[<workflow> Docs 3n <chevron-down>]"], "/home/me/api", "Again"]);
});

it("a Run the daemon refuses: said whole over the button, the form kept; the button waits while it asks", async () => {
  start({ recent: [SHOP] });
  await open();
  say("Keep me");
  daemon.on("POST /runs", new Status(409, { error: "no_runner", message: "No Runner takes this repository.\nAdd one in Settings." }));
  await press("launch-button");
  expect([refusal(), prompt().value, onClose.mock.calls.length, run(), daemon.asked(/recent/).length]).toEqual(["No Runner takes this repository.\nAdd one in Settings.", "Keep me", 0, "on", 1]);
  // With a file, the request is another: refused the same.
  await drop([file("notes.txt", "text/plain", 4)]);
  await press("launch-button");
  expect([refusal(), toasts()]).toEqual(["No Runner takes this repository.\nAdd one in Settings.", []]);
  // Any other failure is the app's to say too.
  daemon.on("POST /runs", new Status(500, { error: "boom" }));
  await press("launch-button");
  expect([refusal(), toasts()]).toEqual(["boom", ["boom"]]);
  const slow = later({ run_id: "r-late" });
  daemon.on("POST /runs", slow.answer);
  fireEvent.click(screen.getByRole("button", { name: "Remove notes.txt" }));
  const asked = daemon.asked(/POST .runs/).length;
  fireEvent.keyDown(prompt(), { key: "Enter", ctrlKey: true });
  await settled();
  const button = screen.getByTestId("launch-button");
  expect([refusal(), button.textContent, button.getAttribute("aria-busy")]).toEqual([null, "Launching…", "true"]);
  fireEvent.keyDown(prompt(), { key: "Enter", ctrlKey: true });
  slow.release();
  await settled();
  expect([daemon.asked(/POST .runs/).length - asked, onCreated.mock.calls, onClose.mock.calls.length, toasts()]).toEqual([1, [["r-late"]], 1, ["boom"]]);
});

it("a draft ahead of the last version asks first: save it and run, or run the last version", async () => {
  const listed = pipeline("fix", { name: "Fix", version: { number: 8, title: "external edit" } as never });
  start({ recent: [SHOP], pipelines: [listed] });
  const draft = (changes: number) => ({ status: "live", synced: true, canWrite: true, connection: "1", participants: [], changes, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null, notices: [] });
  const tab = (changes: number) => ({ id: "fix", scope: "instance", pipeline: { name: "Fix", variables: {}, nodes: [], edges: [] }, prompts: {}, diagnostics: [], dirty: changes > 0, externalDirty: false, draft: draft(changes) });
  const save = vi.fn();
  useEditStore.setState({ pipelines: [listed], activeTabId: "fix", openTabs: [tab(3)] as never, save });
  await open();
  say("x");
  await press("launch-button");
  expect([seen(screen.getByTestId("launch-draft-modal")), posted()]).toEqual([
    [
      "Run Fix",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "The draft has 3 changes that are not in a version yet. A Run always launches a saved version.",
      "{on : on} Save as v9 and run Everyone's changes in the draft become v9, then the Run starts on v9.",
      "{: on} Run last version (v8 · external edit) The draft stays as it is.",
      "[Cancel] [<play>Save as v9 and run]",
    ],
    [],
  ]);
  await press("launch-draft-cancel");
  expect(screen.queryByTestId("launch-draft-modal")).toBeNull();
  await press("launch-button");
  fireEvent.click(screen.getByRole("radio", { name: /Run last version/ }));
  expect(screen.getByTestId("launch-draft-confirm").textContent).toEqual("Run last version");
  await press("launch-draft-confirm");
  expect([posted().length, save.mock.calls]).toEqual([1, []]);

  // Saved first; renamed by the save, the Pipeline runs under its new name.
  say("x");
  save.mockResolvedValueOnce(undefined);
  await press("launch-button");
  await press("launch-draft-confirm");
  expect([posted().length, refusal()]).toEqual([1, "The draft could not be saved as v9: nothing was launched."]);
  save.mockResolvedValueOnce({ ok: true, id: "renamed" });
  await press("launch-button");
  await press("launch-draft-confirm");
  expect([posted()[1].pipeline_id, save.mock.calls.at(-1)]).toEqual(["renamed", ["fix", { new_version: true, keep_old: false }]]);
  save.mockClear();
  act(() => useEditStore.setState({ openTabs: [tab(0)] as never }));
  say("x");
  await press("launch-button");
  expect([posted().length, save.mock.calls]).toEqual([3, []]);
});

it("the dialog's keys: Ctrl+Enter launches only what Run would, Escape closes the list before the form, Tab stays inside", async () => {
  localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}artifact`, JSON.stringify({ maximised: true, zoom: 150 }));
  resetModalFrameMemory();
  start({ recent: [SHOP] });
  const { close, reopen } = await open();
  const key = async (key: string, init = {}) => (fireEvent.keyDown(document.activeElement!, { key, ...init }), settled());
  act(() => prompt().focus());
  await key("Enter", { ctrlKey: true });
  expect(posted()).toEqual([]);
  await press("repo-list-trigger");
  await key("Escape");
  expect([screen.queryByRole("listbox"), onClose.mock.calls.length]).toEqual([null, 0]);
  await key("Escape");
  expect(onClose).toHaveBeenCalledTimes(1);
  // jsdom lays nothing out: every control counts as shown.
  vi.spyOn(HTMLElement.prototype, "offsetParent", "get").mockImplementation(function (this: HTMLElement) {
    return this.parentElement;
  });
  const focused = () => (document.activeElement as HTMLElement).getAttribute("aria-label") ?? document.activeElement!.textContent;
  act(() => screen.getByTestId("new-run-cancel").focus());
  await key("Tab");
  expect(focused()).toEqual("Run");
  await key("Tab", { shiftKey: true });
  expect(focused()).toEqual("Cancel");
  // Its size is its own, and kept: an artifact read large leaves it alone.
  const frame = () => seen(document.querySelector(".d-frame__head")!).slice(2);
  expect(frame()).toEqual(["[<minus> Zoom out] [100%] [<plus> Zoom in]", "[<maximize2> Expand] [<x> Close]"]);
  await key("=", { ctrlKey: true });
  await press("modal-expand");
  await close();
  await reopen();
  expect([frame(), document.querySelectorAll("[data-grip]").length]).toEqual([["[<minus> Zoom out] [110%] [<plus> Zoom in]", "[on <minimize2> Expand] [<x> Close]"], 0]);
});
