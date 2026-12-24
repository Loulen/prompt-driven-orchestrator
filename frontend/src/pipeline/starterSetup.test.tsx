import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { UNKNOWN_RIGHTS } from "../run/model/runCreationRights";
import { useRunCreationRightsStore } from "../run/store/runCreationRightsStore";
import type { Project } from "../workspace/model/project";
import { startEditor, stopEditor, store } from "../test/editor";
import { flow, node } from "../test/pipelineDoc";
import { pipelineDaemon, type PipelineDaemon } from "../test/pipelineDaemon";
import { at, click, control, look, press, settle, shown, type, why } from "../test/steps";
import { Refusal, refuse, type Sent } from "../test/workspaceDaemon";
import StarterSetupHost from "./components/starterSetup/StarterSetupHost";
// Loaded with this file: a held clock does not wait for a window that loads when it opens.
import "./components/starterSetup/StarterSetupModal";
import { openStarterSetup, useStarterSetup } from "./store/starterSetup";

/** The window that sets up the starter pipelines: where the agent works, and what it may do. */

let daemon: PipelineDaemon;
let made: string[];
const seen: unknown[] = [];
beforeEach(() => {
  startEditor();
  seen.length = 0;
  made = [];
  useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [] });
});
afterEach(async () => {
  await stopEditor();
  useStarterSetup.setState({ open: false });
});

const SHOP: Project = { id: "shop", name: "Shop", members: ["/code/shop"] };
const BILLING: Project = { id: "bill", name: "Billing", members: ["/code/api", "/code/web"], primary_repo: "/code/web" };
const BARE: Project = { id: "bare", name: "Bare", members: [] };
const DEFAULT = { name: "origin/main", kind: "remote", local: "main", ahead_of_local: 0, last_commit_at: null, last_commit_subject: null };
const branch = (name: string, kind: string) => ({ name, kind, upstream: null, ahead: null, behind: null, last_commit_at: null, last_commit_subject: null, head: name === "main" });
async function open(projects: Project[], before?: (d: PipelineDaemon) => void, pipelines: Record<string, ReturnType<typeof flow>> = {}) {
  daemon = pipelineDaemon(pipelines, {}, { projects });
  for (const read of ["GET /repos/branches", "POST /repos/fetch"]) daemon.on(read, { branches: [branch("main", "local"), branch("origin/main", "remote"), branch("dev", "local")], default_source: DEFAULT, last_fetch_at: null, fetch_error: null });
  daemon.on("POST /starter-pipelines/setup", { run_id: "r9" });
  before?.(daemon);
  render(<StarterSetupHost onCreated={(id) => void made.push(id)} />);
  await act(() => store().loadPipelines());
  await act(async () => openStarterSetup());
  await settle(200);
}
const modal = () => look("starter-setup");
/** Why the window holds its button. */
const held = () => why("starter-setup-submit");
const submit = () => at("starter-setup-submit");

it("sets the starters up in the only Project, on its default branch", async () => {
  await open([SHOP]);
  seen.push(modal());
  let done = () => {};
  daemon.on("POST /starter-pipelines/setup", () => new Promise((resolve) => (done = () => resolve({ run_id: "r9" }))));
  daemon.sent();
  await click(submit());
  await click(submit());
  seen.push(["on its way", look(submit()), daemon.sent()]);
  await press("Escape", {}, at("starter-setup"));
  seen.push(shown("starter-setup"));
  await act(async () => done());
  await settle(100);
  seen.push([shown("starter-setup"), made]);
  expect(seen).toEqual([
    [
      "<layout-template>",
      "Set up starter pipelines‹Set up starter pipelines›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "An agent reads your repository, proposes a value for each blank of five pipelines, and imports the ones you keep, validated for the project. You answer it in the node of the Run it opens.",
      "simple-conversation Talk with an agent in your repository",
      "simple-bugfix Fix a bug: reproduce, fix, test, merge",
      "pr-review Review a pull request",
      "implement-loop Implement a ticket: TDD, review, agentic tests",
      "grill-orchestrate Grill a story, write its spec and tickets, implement them",
      "Project",
      "[<briefcase> Shop 1 repo <chevron-down>]‹Shop · shop› [<folder-plus>New]",
      "Repo‹The repository the agent reads: the project's primary repository›",
      "/code /shop‹/code/shop› primary‹Primary repository of Shop (Settings › Projects)›",
      "Branch‹The branch the Run starts from›",
      "[<globe> origin/main default <chevron-down>]",
      "[<cloud> Remote ref — as of the last fetch]‹Remote ref — as of the last fetch›",
      "Ctrl+Enter to set up",
      "[Cancel] [<layout-template>Set up]",
    ],
    ["on its way", ["[off <loader-circle>Setting up…]"], [`POST /starter-pipelines/setup {"project_id":"shop","source_branch":"origin/main"}`]],
    true,
    [false, ["r9"]],
  ]);



});

it("asks for a Project among several, and reads its own repository", async () => {
  await open([SHOP, BILLING]);
  seen.push(await held(), shown("starter-setup-repo"));
  await click("project-combobox");
  fireEvent.mouseDown(screen.getAllByTestId("project-option").find((o) => o.dataset.projectId === "bill")!);
  await settle(200);
  seen.push(look("starter-setup-repo"), await held(), daemon.sent(/GET \/repos\/branches/));
  // With another window in front, Ctrl+Enter is not for this one.
  await click("starter-setup-new-project");
  await press("Enter", { ctrlKey: true }, screen.getAllByRole("dialog").at(-1)!);
  await settle(100);
  seen.push(["New project in front", screen.getAllByRole("dialog").length, daemon.sent()]);
  await press("Escape", {}, screen.getAllByRole("dialog").at(-1)!);
  await settle(300);
  daemon.on("POST /starter-pipelines/setup", new Refusal(403, { message: "You may not create a pipeline in Billing" }));
  await press("Enter", { ctrlKey: true }, at("starter-setup"));
  await settle(100);
  seen.push(["refused", daemon.sent(), modal()!.filter((l) => /refused|may not/.test(l)), made]);
  expect(seen).toEqual([
    "Pick a project",
    false,
    ["/code /web‹/code/web›"],
    null,
    [`GET /repos/branches {"path":"/code/web"}`],
    ["New project in front", 2, []],
    [
      "refused",
      [`POST /starter-pipelines/setup {"project_id":"bill","source_branch":"origin/main"}`],
      ["<circle-x> Setup refused You may not create a pipeline in Billing"],
      [],
    ],
  ]);



});

it("creates a Project first when there is none, then hands the keyboard to the button", async () => {
  await open([]);
  seen.push(modal()!.slice(-3), document.activeElement === at("starter-setup-new-project"), await held());
  await click("starter-setup-new-project");
  const project = screen.getAllByRole("dialog").at(-1)!;
  daemon.on("POST /projects", BARE);
  daemon.state.projects.push(BARE);
  await press("Enter", { ctrlKey: true }, project);
  seen.push(["Ctrl+Enter goes to the window in front", daemon.sent().filter((l) => l.includes("starter"))]);
  if (screen.queryAllByRole("dialog").length > 1) {
    await type(control("textbox", /Name/, screen.getAllByRole("dialog").at(-1)!), "Bare");
    await press("Enter", { ctrlKey: true }, screen.getAllByRole("dialog").at(-1)!);
  }
  await settle(300);
  seen.push([screen.getAllByRole("dialog").length, look("project-combobox"), document.activeElement === screen.queryByTestId("starter-setup-add-local-folder"), await held(), modal()!.filter((line) => /repository yet/.test(line))]);
  // The repository comes from elsewhere while the window waits.
  daemon.state.projects = [{ ...BARE, members: ["/code/new"] }];
  await act(async () => void window.dispatchEvent(new Event("focus")));
  await settle(200);
  seen.push(look("starter-setup-repo"), await held());
  expect(seen).toEqual([
    ["<briefcase>No project yet [<folder-plus>New project]", "Ctrl+Enter to set up", "[Cancel] [off <layout-template>Set up]"],
    true,
    "Create a project first: the agent reads its repository",
    ["Ctrl+Enter goes to the window in front", []],
    [1, ["[<briefcase> Bare 0 repos <chevron-down>]‹Bare · ›"], true, "This project has no repository: add a local folder", ["<folder-git2>No repository yet [<hard-drive>Add a local folder…]"]],
    ["/code /new‹/code/new›"],
    null,
  ]);
});

it("gives a repository to a Project that has none", async () => {
  await open([BARE], (d) => d.on("GET /fs/browse", ({ query }: Sent) => (query.path === "/home/me/new" ? { path: "/home/me/new", parent: "/home/me", entries: [] } : { path: "/home/me", parent: "/home", entries: [{ name: "new", path: "/home/me/new", kind: "dir", is_repo: true }] })));
  // Nothing was asked: no button takes the keyboard.
  expect(document.activeElement?.closest("button") ?? null).toBe(null);
  const pickFolder = async () => {
    await click("starter-setup-add-local-folder");
    await settle(100);
    const explorer = screen.getAllByRole("dialog").at(-1)!;
    seen.push(look(explorer));
    return explorer;
  };
  daemon.on("GET /repos/validate", ({ query }: Sent) => ({ valid: false, error: `${query.path} is not a git repository` }));
  const add = (explorer: Element) => click(control("button", "Add this repository", explorer)).then(() => settle(200));
  await click(control("button", "new", await pickFolder()));
  await settle(100);
  await add(screen.getAllByRole("dialog").at(-1)!);
  seen.push(modal()!.filter((l) => /repository was not|not a git/.test(l)), daemon.sent());
  daemon.on("GET /repos/validate", { valid: true });
  await add(await pickFolder());
  seen.push(daemon.sent(), look("starter-setup-repo"), await held(), document.activeElement === submit());
  expect(seen).toEqual([
    [
      "Add a local repository to Bare",
      "[<arrow-up> Up one level] /home /me‹/home/me›",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand]",
      "[<folder> new]‹new›",
      "[Cancel] [Add this repository]",
    ],
    ["<circle-x> The repository was not added /home/me/new is not a git repository"],
    [],
    [
      "Add a local repository to Bare",
      "[<arrow-up> Up one level] /home /me‹/home/me›",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand]",
      "[<folder> new]‹new›",
      "[Cancel] [Add this repository]",
    ],
    [`POST /projects/bare/members {"path":"/home/me"}`],
    ["/home /me‹/home/me›"],
    null,
    true,
  ]);



});

it("says what the caller may not do, and why", async () => {
  await open([], (d) => (d.state.denied["project create"] = "Ask an administrator."));
  seen.push(await why("starter-setup-new-project"));
  await stopEditor();
  useStarterSetup.setState({ open: false });
  startEditor();
  await open([BARE], (d) => (d.state.denied["repository read"] = "Ask an administrator."));
  seen.push(await why("starter-setup-add-local-folder"), await held());
  expect(seen).toEqual(["Ask an administrator.", "Ask an administrator.", "This project has no repository: Ask an administrator."]);
});

it("says that the Projects could not be read, rather than that there is none", async () => {
  await open([], (d) => d.on("GET /projects", refuse("the daemon is down", 500)));
  seen.push(modal()!.slice(-3), await held(), shown("starter-setup-new-project"));
  expect(seen).toEqual([
    ["<circle-x> The projects could not be read the daemon is down", "Ctrl+Enter to set up", "[Cancel] [off <layout-template>Set up]"],
    "Reading the projects…",
    true,
  ]);
});

it("warns that some starters are there already", async () => {
  await open([SHOP], undefined, { "pr-review": flow([node("a")], [], { name: "pr-review" }), loop: flow([node("a")], [], { name: "implement-loop (2)" }), mine: flow([node("a")]) });
  seen.push(modal()!.filter((l) => /[Aa]lready|exist/.test(l)));
  await click(control("button", "Cancel", "starter-setup"));
  seen.push([shown("starter-setup"), made]);
  expect(seen).toEqual([
    [
      `<circle-question-mark> Already set up once 2 starter pipelines exist (pr-review, implement-loop). A new setup imports copies "(2)"; the existing ones do not change.`,
    ],
    [false, []],
  ]);
});
