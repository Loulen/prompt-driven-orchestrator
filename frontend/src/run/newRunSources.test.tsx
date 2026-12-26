import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { type Asked, later, settle, Status } from "../test/daemon";
import { local, project } from "../test/launchDaemon";
import { API, aroundEachForm, BLOG, button, choose, CLONE, cloneJob, daemon, DOCS, footer, list, onClose, onCreated, open, pick, pickProject, posted, press, prompt, refusal, repo, row, run, say, serveSections, settled, SHOP, start, TOOL, typeRepo } from "../test/newRunForm";
import { seen } from "../test/seen";
import { NO_PROJECT } from "./model/launchProject";
import { useRunCreationRightsStore } from "./store/runCreationRightsStore";

/** New Run on a URL to clone, under restricted rights, without a Project, or opened by an extension. */
aroundEachForm();
const cloneRow = () => [row("Repo").at(-1), screen.getByTestId("clone-launch-button").textContent];
const askAsTheApp = async () => act(async () => void useRunCreationRightsStore.getState().refresh(daemon.state.projects));
const FULL = { project: "p2", repositories: [DOCS, "/home/me/elsewhere"], name: "Fix the login", input: "Fix the login page", extension: "shop", data: { ticket: "T-1" }, origin: "From the shop · T-1" };

it("a URL as the repository: cloned where the form says, then launched on, or left", async () => {
  const URL_ = "https://example.com/acme/tool.git";
  const CLONE = "/home/me/pdo/repos/tool";
  const job = (state: string, over = {}) => ({ id: "c1", url: URL_, path: CLONE, project_ids: [], state, reused: false, progress: null, error: null, ...over });
  start({ projects: [project("p1", "Shop", [SHOP])] });
  daemon.on("GET /repos/clone-target", { path: CLONE, cloned: false });
  daemon.on("POST /repos/clones", job("running"));
  daemon.on("GET /repos/clones/c1", job("running", { progress: { phase: "receiving", percent: 40, received_bytes: 2048 } }));
  await open();
  say("x");
  await typeRepo(URL_);
  expect([row("Repo", true), row("Branch"), row("Pipeline"), row("Vars"), footer === undefined, screen.getByTestId("clone-launch-note").textContent, screen.getByTestId("clone-launch-button").textContent]).toEqual([
    [
      "<globe>",
      "{Target repository: https://example.com/acme/tool.git}‹https://example.com/acme/tool.git› https://example.com/acme /tool.git",
      "[<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "<globe> Clone into‹Full clone› ~/pdo/repos /tool‹~/pdo/repos/tool› [change]",
    ],
    ["(no row)"],
    ["[off <workflow> After the clone <chevron-down>]"],
    ["(no row)"],
    false,
    "Clones first",
    "Clone and launch",
  ]);
  await press("clone-launch-button");
  expect([row("Repo"), screen.getByTestId("clone-launch-button").textContent, daemon.asked(/POST .repos.clones/)]).toEqual([
    [
      "<globe>",
      "{Target repository: https://example.com/acme/tool.git} https://example.com/acme /tool.git",
      "[<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "<loader-circle> Cloning ~/pdo/repos /tool receiving · 40 % [Cancel]",
    ],
    "Cloning…",
    ["POST /repos/clones {\"url\":\"https://example.com/acme/tool.git\",\"project_id\":\"p1\"}"],
  ]);
  daemon.state.projects = [project("p1", "Shop", [SHOP, CLONE])];
  daemon.state.repos[CLONE] = { branches: [local("main")] };
  daemon.on("GET /repos/clones/c1", job("done"));
  await settle(500);
  await settled();
  expect([posted(), onCreated.mock.calls]).toEqual([
    [{ pipeline: "fix", input: "x", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/pdo/repos/tool", project_id: "p1", source_branch: "main", auto_name: true }],
    [["r-new"]],
  ]);
});

it("a clone refused, cancelled, already there or into another folder; a launch is dropped once the field moves on", async () => {
  start({ recent: [] });
  daemon.on("GET /repos/clone-target", new Status(400, { error: "Not a URL Git can clone" }));
  await open();
  say("x");
  await typeRepo("https://example.com/acme");
  expect(cloneRow()).toEqual(["Not a URL Git can clone", "Clone and launch"]);
  daemon.on("GET /repos/clone-target", { path: CLONE, cloned: false });
  await typeRepo(TOOL);
  await press("remote-repo-change");
  await choose("remote-repo-path", " /srv/tool ");
  fireEvent.keyDown(screen.getByTestId("remote-repo-path"), { key: "Enter" });
  await settled();
  expect(cloneRow()).toEqual(["<globe> Clone into /srv /tool [change]", "Clone and launch"]);
  daemon.on("POST /repos/clones", new Status(409, { error: "/srv/tool is not empty" }));
  await press("clone-launch-button");
  expect([cloneRow(), daemon.asked(/POST .repos.clones/)]).toEqual([["/srv/tool is not empty", "Clone and launch"], ["POST /repos/clones {\"url\":\"https://example.com/acme/tool.git\",\"path\":\"/srv/tool\"}"]]);
  expect(screen.getByText("/srv/tool is not empty")).toHaveClass("ln-err");
  daemon.on("POST /repos/clones", cloneJob("running"));
  daemon.on("GET /repos/clones/c1", cloneJob("running"));
  daemon.on("DELETE /repos/clones/c1", cloneJob("cancelled"));
  await press("clone-launch-button");
  // Asked again while it clones, by the keyboard: one clone.
  const clones = daemon.asked(/POST .repos.clones/).length;
  fireEvent.keyDown(prompt(), { key: "Enter", ctrlKey: true });
  await settled();
  expect([daemon.asked(/POST .repos.clones/).length - clones, screen.getByTestId("clone-launch-button").textContent]).toEqual([0, "Cloning…"]);
  daemon.on("GET /repos/clones/c1", cloneJob("cancelled"));
  await press("remote-repo-cancel");
  expect([cloneRow(), daemon.asked(/DELETE/)]).toEqual([["<globe> Clone into /srv /tool [change]", "Clone and launch"], ["DELETE /repos/clones/c1"]]);
  daemon.on("POST /repos/clones", cloneJob("failed", { error: "Repository not found" }));
  await press("clone-launch-button");
  expect(cloneRow()).toEqual(["Repository not found", "Clone and launch"]);

  // Another repository typed while it clones: the clone ends, nothing is launched on it.
  daemon.on("POST /repos/clones", cloneJob("running"));
  daemon.on("GET /repos/clones/c1", cloneJob("running"));
  await press("clone-launch-button");
  await typeRepo(SHOP);
  daemon.on("GET /repos/clones/c1", cloneJob("done"));
  await settle(1000);
  expect([posted(), repo().value, run()]).toEqual([[], "/home/me/shop", "on"]);
  // Back to the URL, the clone is taken as it is, without the launch asked then.
  daemon.state.repos[CLONE] = { branches: [local("main")] };
  await typeRepo(TOOL);
  await settle(500);
  expect([posted(), repo().value, run()]).toEqual([[], "/home/me/pdo/repos/tool", "on"]);

  // Already cloned: launched on it at once.
  daemon.on("GET /repos/clone-target", { path: CLONE, cloned: true });
  daemon.on("POST /repos/clones", cloneJob("done", { reused: true }));
  await typeRepo("git@example.com:acme/tool.git");
  expect([cloneRow(), screen.getByTestId("clone-launch-note").textContent]).toEqual([["<globe> Already cloned · ~/pdo/repos /tool", "Launch"], "Existing clone"]);
  // Its branches are still being read: the Run takes the default one.
  const slow = later({ branches: [local("main")], last_fetch_at: null, fetch_error: null });
  daemon.on("GET /repos/branches", slow.answer);
  daemon.on("POST /repos/fetch", slow.answer);
  await press("clone-launch-button");
  slow.release();
  await settled();
  expect([posted().map((body) => [body.target_repo, body.source_branch ?? "default branch"]), daemon.asked(/POST .repos.clones/).at(-1)]).toEqual([
    [["/home/me/pdo/repos/tool", "default branch"]],
    "POST /repos/clones {\"url\":\"git@example.com:acme/tool.git\"}",
  ]);
});

it("without the right to read the disk, only the repositories of the Projects where a Run may be created", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, DOCS]), project("p2", "Blog", [BLOG, DOCS]), project("p3", "Secret", ["/home/me/secret"])], recent: ["/home/me/secret", DOCS, BLOG] });
  Object.assign(daemon.state.denied, { "repository read": "No disk for you.", "run create": "Not outside a Project.", "run create p3": "Not a Developer there." });
  await askAsTheApp();
  const { close, reopen } = await open();
  say("x");
  // The most recent one of a single Project, which sets the Project.
  expect([row("Project", true), row("Repo", true), run()]).toEqual([
    ["[<briefcase> Blog set from the repo <chevron-down>]‹Blog · blog · docs›"],
    [
      "<folder-git2>",
      "{Target repository: /home/me/blog}‹/home/me/blog› ~ /blog",
      "primary‹Primary repository of Blog (Settings › Projects)› <circle-check>‹Valid git repository› [<chevron-down> Show the repositories]",
      "[off <folder-search> Browse folders]",
    ],
    "on",
  ]);
  // One outside the Project is read from the disk: none is offered.
  expect(screen.queryByTestId("add-secondary-repo")).toBeNull();
  await press("project-combobox");
  expect(seen(screen.getByTestId("project-combobox-menu"))).toEqual(["Your projects", "[on <check> <briefcase> Blog blog · docs]", "[<briefcase> Shop shop · docs]", "1 Project(s) hidden: you can't create Runs there."]);
  await press("project-combobox");
  await press("repo-groups-trigger");
  expect(list("Repositories")).toEqual([
    "Blog‹Blog›",
    "[on <check> <history> ~ /blog primary‹Primary repository of Blog (Settings › Projects)›]‹/home/me/blog›",
    "[<history> ~ /docs +1‹Also in Shop›]‹/home/me/docs›",
    "---",
    "[<square-dashed> No repository work/ folder, no git]‹No repository: work/ folder, no git›",
  ]);
  await pick(/docs/);
  expect([row("Project"), repo().value, run()]).toEqual([["[<briefcase> Blog set from the repo <chevron-down>]"], "/home/me/docs", "on"]);
  // Chosen, the Project keeps a repository it holds, empties one it does not.
  await pickProject("Shop");
  expect([row("Project"), repo().value, footer()]).toEqual([["[<briefcase> Shop 2 repos <chevron-down>]"], "/home/me/docs", "3 nodes · claude · docs@trunk"]);
  fireEvent.change(repo(), { target: { value: "SHO" } });
  await settled();
  expect(list("Repositories")).toEqual([
    "Shop‹Shop›",
    "[<history> ~ /shop primary‹Primary repository of Shop (Settings › Projects)›]‹/home/me/shop›",
    "---",
    "[<square-dashed> No repository work/ folder, no git]‹No repository: work/ folder, no git›",
  ]);
  fireEvent.keyDown(repo(), { key: "Enter" });
  await settled();
  expect([repo().value, run()]).toEqual(["/home/me/shop", "on"]);
  await pickProject("Blog");
  expect([row("Project"), repo().value, run()]).toEqual([["[<briefcase> Blog 2 repos <chevron-down>]"], "", "off"]);
  fireEvent.focus(repo());
  fireEvent.change(repo(), { target: { value: "/tmp/mine" } });
  await settled();
  expect(list("Repositories")).toEqual(["No repository matches.", "---", "[<square-dashed> No repository work/ folder, no git]‹No repository: work/ folder, no git›"]);
  fireEvent.keyDown(repo(), { key: "Enter" });
  fireEvent.blur(repo());
  await settled();
  expect([repo().value, screen.queryByRole("listbox"), run()]).toEqual(["", null, "off"]);
  await close();
  // Opened again: the Project chosen is the one asked, not the first of the list.
  await reopen();
  const held = repo().value;
  await pickProject("Shop");
  expect([held, row("Project"), repo().value]).toEqual(["/home/me/blog", ["[<briefcase> Shop 2 repos <chevron-down>]"], ""]);
  await pickProject("Blog");
  await close();

  // The rights given back elsewhere: the next opening asks again.
  daemon.state.denied = {};
  await reopen();
  await press("project-combobox");
  expect(seen(screen.getByTestId("project-combobox-menu"))).toEqual(["Your projects", "[on <check> <briefcase> Blog blog · docs]", "[<briefcase> Secret secret]", "[<briefcase> Shop shop · docs]", "[No project]"]);
});

it("a repository refused after the form opened on it is taken back, never one the person typed", async () => {
  start({ projects: [project("p1", "Shop", [SHOP]), project("p3", "Secret", ["/home/me/secret"])], recent: ["/home/me/secret"] });
  Object.assign(daemon.state.denied, { "run create p3": "Not a Developer there." });
  await open();
  expect([row("Project"), repo().value]).toEqual([["[<briefcase> Secret 1 repo <chevron-down>]"], "/home/me/secret"]);
  await askAsTheApp();
  await settled();
  expect([row("Project"), repo().value]).toEqual([["[<briefcase> Shop 1 repo <chevron-down>]"], "/home/me/shop"]);
  cleanup();

  useRunCreationRightsStore.setState(useRunCreationRightsStore.getInitialState());
  localStorage.setItem("pdo.newRun.lastProject", "p1");
  daemon.state.recent = [];
  await open();
  await typeRepo("/home/me/secret");
  await askAsTheApp();
  await settled();
  expect([row("Project"), repo().value, run()]).toEqual([["[<briefcase> Shop 1 repo <chevron-down>]"], "/home/me/secret", "off: Not a git repository"]);
});

it("a recent repository refused once the rights are known gives way to the next one allowed, else to an empty field", async () => {
  const limited = async (recent: string[], last?: string) => {
    localStorage.clear();
    if (last !== undefined) localStorage.setItem("pdo.newRun.lastProject", last);
    useRunCreationRightsStore.setState(useRunCreationRightsStore.getInitialState());
    start({ projects: [project("p1", "Shop", [SHOP]), project("p2", "Blog", [BLOG]), project("p3", "Attic", ["/home/me/secret"])], recent });
    await open();
    const first = repo().value;
    Object.assign(daemon.state.denied, { "repository read": "No disk for you.", "run create": "Not outside a Project.", "run create p3": "Not a Developer there." });
    await askAsTheApp();
    await settled();
    const then = [first, repo().value, row("Project")];
    cleanup();
    return then;
  };
  // The last one: opened in no Projet, on a repository that none of those left holds.
  expect([await limited(["/home/me/secret", BLOG]), await limited(["/home/me/secret"]), await limited(["/home/me/secret"], NO_PROJECT)]).toEqual([
    ["/home/me/secret", "/home/me/blog", ["[<briefcase> Blog set from the repo <chevron-down>]"]],
    ["/home/me/secret", "", ["[<briefcase> Pick a project… <chevron-down>]"]],
    ["/home/me/secret", "", ["[<briefcase> Pick a project… <chevron-down>]"]],
  ]);
});

it("the repositories say how many Projets are hidden while none is chosen, to whom may still go outside them", async () => {
  start({ projects: [project("p1", "Shop", [SHOP]), project("p3", "Secret", ["/home/me/secret"])], recent: [SHOP] });
  Object.assign(daemon.state.denied, { "run create p3": "Not a Developer there." });
  await askAsTheApp();
  await open();
  const shown = async () => {
    await press("repo-groups-trigger");
    const lines = list("Repositories");
    await press("repo-groups-trigger");
    return lines;
  };
  const inShop = await shown();
  await pickProject("No project");
  const offered = ["Shop‹Shop›", "[on <check> <history> ~ /shop]‹/home/me/shop›", "---", "[<square-dashed> No repository work/ folder, no git]‹No repository: work/ folder, no git›"];
  expect([inShop, await shown()]).toEqual([offered, [...offered, "1 Project(s) hidden: you can't create Runs there."]]);
});

it("restricted to two Projets, the form leaves the repository they share for one that names its Projet", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, DOCS]), project("p2", "Blog", [BLOG, DOCS])], recent: [DOCS, BLOG] });
  Object.assign(daemon.state.denied, { "repository read": "No disk for you.", "run create": "Not outside a Project." });
  await open();
  expect([row("Project"), repo().value, screen.queryByTestId("primary-ambiguous")]).toEqual([["[<briefcase> Blog 2 repos <chevron-down>]"], "/home/me/blog", null]);
});

it("without any Project, one is made over the form, on the repository typed, and the Run goes in it", async () => {
  start({ recent: [SHOP] });
  // Its folders come from the disk only for whoever may read it.
  const addFolder = () => screen.getByRole("button", { name: /Add a local folder/ });
  daemon.state.denied["repository read"] = "No disk for you.";
  await askAsTheApp();
  await open();
  fireEvent.click(button("New project"));
  await settled();
  expect(seen(addFolder().parentElement!, { titles: true })).toEqual(["[off <hard-drive>Add a local folder…]"]);
  fireEvent.click(within(screen.getAllByRole("dialog").at(-1)!).getByRole("button", { name: "Cancel" }));
  daemon.state.denied = {};
  await askAsTheApp();
  await typeRepo(SHOP);
  say("x");
  fireEvent.click(button("New project"));
  await settled();
  const dialog = within(screen.getAllByRole("dialog").at(-1)!);
  expect(dialog.getAllByRole("checkbox").map((box) => [box.getAttribute("aria-label"), (box as HTMLInputElement).checked])).toEqual([["/home/me/shop", true]]);
  daemon.on("POST /projects", ({ body }: Asked) => {
    daemon.state.projects = [project("p9", (body as { name: string }).name, [SHOP])];
    return daemon.state.projects[0];
  });
  fireEvent.change(dialog.getByPlaceholderText("Project name"), { target: { value: "Shop" } });
  fireEvent.click(dialog.getByRole("button", { name: /^Save/ }));
  await settled();
  expect([daemon.asked(/POST .projects/), screen.getAllByRole("dialog").length, row("Project"), repo().value, prompt().value]).toEqual([
    ["POST /projects {\"name\":\"Shop\",\"members\":[\"/home/me/shop\"]}"],
    1,
    ["[<briefcase> Shop 1 repo <chevron-down>]"],
    "/home/me/shop",
    "x",
  ]);
  await press("launch-button");
  expect(posted()[0].project_id).toEqual("p9");
});

it("opened by an extension on a repository, a Projet brings neither its own nor those it includes; without a repository, the form keeps the last one", async () => {
  start({ projects: [project("p2", "Blog", [BLOG, DOCS, API], { included: [{ path: API, read_only: true }] })], recent: [SHOP] });
  const { close, reopen } = await open({ openIntent: { kind: "run", prefill: { project: "p2", repositories: [DOCS] } } });
  const focused = () => (document.activeElement as HTMLElement).dataset.testid;
  expect([row("Project"), repo().value, row("Also"), row("Pipeline"), focused()]).toEqual([
    ["[<briefcase> Blog 3 repos <chevron-down>]"],
    "/home/me/docs",
    ["{Use /home/me/blog as a secondary repository} ~ /blog", "{Use /home/me/api as a secondary repository} ~ /api"],
    ["[<workflow> Choose a pipeline <chevron-down>]"],
    "pipeline-select",
  ]);
  await close();
  await reopen({ openIntent: { kind: "run", prefill: { input: "Only words" } } });
  expect([row("Project"), repo().value, row("Prompt"), focused()]).toEqual([["[<briefcase> Blog 3 repos <chevron-down>]"], "/home/me/docs", ["{Free-text prompt or issue URL: Only words}"], "pipeline-select"]);
});

it("opened by an extension: what it gives is filled and marked, the Pipeline is left to choose, its section alone gets its data", async () => {
  start({ projects: [project("p1", "Shop", [SHOP]), project("p2", "Blog", [BLOG, DOCS], { included: [{ path: BLOG, read_only: true }] })], recent: [SHOP] });
  const { handed, heard } = serveSections();
  // The form was a Trigger's before: the data are there from the sections' first render.
  const { close, reopen } = await open({ openIntent: { kind: "new-trigger" } });
  await close();
  await reopen({ openIntent: { kind: "run", prefill: FULL } });
  const marked = () => [...document.querySelectorAll("[data-prefilled]")].map((el) => el.id || (el as HTMLElement).dataset.testid || el.className);
  expect([row("Name"), row("Project", true), row("Repo"), row("Also"), row("+ repo"), row("Pipeline"), row("Prompt"), run()]).toEqual([
    ["{Untitled run: Fix the login}", "{}Auto"],
    ["[<briefcase> Blog 2 repos <chevron-down>]‹Blog · blog · docs› <link2> From the shop · T-1‹From the shop · T-1⏎Shown only; not recorded on the Run›"],
    ["<folder-git2>", "{Target repository: /home/me/docs} ~ /docs", "<circle-check> [<chevron-down> Show the repositories]", "[<folder-search> Browse folders]"],
    ["{Use /home/me/blog as a secondary repository} ~ /blog"],
    ["<folder-git2>", "{Secondary repository 1: /home/me/elsewhere} ~ /elsewhere", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]", "[<trash2> Remove secondary repository]"],
    ["[<workflow> Choose a pipeline <chevron-down>]"],
    ["{Free-text prompt or issue URL: Fix the login page}"],
    "off",
  ]);
  expect([marked(), { ...(document.activeElement as HTMLElement).dataset }]).toEqual([
    ["run-name", "launch-project", "ln-grow ln-prefilled-field", "new-run-input"],
    { slot: "dropdown-menu-trigger", testid: "pipeline-select", autofocus: "", awaiting: "true" },
  ]);
  expect([handed("shop"), "prefill" in handed("other")]).toEqual([
    {
      "run": null,
      "project": null,
      "location": "run/new",
      "mode": "run",
      "pipeline": null,
      "repository": "/home/me/docs",
      "input": "Fix the login page",
      "name": "Fix the login",
      "targetProject": { id: "p2", name: "Blog", attributes: {} },
      "trigger": null,
      "agent": null,
      "prefill": { ticket: "T-1" },
    },
    false,
  ]);
  fireEvent.blur(screen.getByTestId("pipeline-select"));
  expect(screen.getByTestId("pipeline-select").dataset.awaiting ?? "no longer awaited").toEqual("no longer awaited");
  // A mark goes at the first change, for good.
  await choose("run-name-input", "Another");
  await choose("run-name-input", "Fix the login");
  say("Fix it");
  expect(marked()).toEqual(["launch-project", "ln-grow ln-prefilled-field"]);
  await typeRepo(BLOG);
  await pickProject("Shop");
  expect([marked(), heard]).toEqual([[], []]);
  await press("new-run-cancel");
  expect(heard).toEqual(["cancelled"]);
  // What it does not give has no mark, the repository of the Projet neither.
  await close();
  await reopen({ openIntent: { kind: "run", prefill: { project: "p2", input: "Fix the login page" } } });
  expect([marked(), repo().value]).toEqual([["launch-project", "new-run-input"], "/home/me/blog"]);
});

it("a Run created with what a section provides; one that cannot provide holds it, and says why", async () => {
  start({ projects: [project("p0", "Another", [BLOG]), project("p1", "Shop", [SHOP], { attributes: { team: "web" } } as never)] });
  const { handed, heard } = serveSections();
  daemon.on("GET /runs/r-new", { run_id: "r-new", name: "Login loop", attributes: { ticket: "T-2" } });
  const { close, reopen } = await open({ openIntent: { kind: "run", prefill: { extension: "shop", data: { ticket: "broken" }, repositories: [SHOP] } } });
  await press("pipeline-select");
  await press("pipeline-select-option-fix");
  say("x");
  expect(handed("other")).toEqual({
    "run": null,
    "project": null,
    "location": "run/new",
    "mode": "run",
    "pipeline": "fix",
    "repository": "/home/me/shop",
    "input": "x",
    "name": "",
    "targetProject": { id: "p1", name: "Shop", attributes: { team: "web" } },
    "trigger": null,
    "agent": null,
  });
  await press("launch-button");
  expect([posted(), refusal(), onClose.mock.calls.length]).toEqual([[], "Pick a ticket first", 0]);
  await close();
  await reopen({ openIntent: { kind: "run", prefill: { extension: "shop", data: { ticket: "T-2" }, project: "nowhere" } } });
  // No such Project: the first one is taken. The Pipeline waits for its choice again.
  expect([refusal(), row("Project"), row("Pipeline"), (document.activeElement as HTMLElement).dataset.testid, prompt().value]).toEqual([
    null,
    ["[<briefcase> Another 1 repo <chevron-down>]"],
    ["[<workflow> Choose a pipeline <chevron-down>]"],
    "pipeline-select",
    "x",
  ]);
  await press("pipeline-select");
  await press("pipeline-select-option-fix");
  await press("launch-button");
  expect([posted(), heard]).toEqual([
    [
      {
        "pipeline": "fix",
        "input": "x",
        "variables": {},
        "pipeline_id": "fix",
        "target_repo": "/home/me/blog",
        "project_id": "p0",
        "source_branch": "trunk",
        "auto_name": true,
        "extensions": { shop: { ticket: "T-2" } },
      },
    ],
    ["saved {\"kind\":\"run\",\"id\":\"r-new\",\"attributes\":{\"ticket\":\"T-2\"},\"name\":\"Login loop\"}"],
  ]);
});
