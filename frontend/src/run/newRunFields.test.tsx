import { act, cleanup, fireEvent, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { NOW, setClock } from "../test/clock";
import { later, Status } from "../test/daemon";
import { API, aroundEachForm, asked, BLOG, choose, daemon, DOCS, drop, file, footer, onClose, open, pick, pickBranch, pickPipeline, pickProject, posted, press, refusal, repo, REPOS, row, run, say, serveSections, settled, SHOP, start, typeRepo } from "../test/newRunForm";
import { local, pipeline, project, remote, SETTINGS } from "../test/launchDaemon";
import { seen } from "../test/seen";
import { useRunCreationRightsStore } from "./store/runCreationRightsStore";
import { announceLaunchOfferChanged } from "./store/useLaunchTargets";

/** The fields of the New Run form, one by one: what each is called, that the last one changed counts, how fresh the branches are. */
aroundEachForm();

const VARS = pipeline("vars", { variables: { depth: { var_type: "int", default: 2 } } as never });
/** What changed from one request to the next, what left it as `gone`. */
const change = (before: Record<string, unknown>, body: Record<string, unknown>) =>
  Object.fromEntries([...new Set([...Object.keys(before), ...Object.keys(body)])].filter((key) => JSON.stringify(before[key]) !== JSON.stringify(body[key])).map((key) => [key, body[key] ?? "gone"]));

/** Choose `option` in the list `name` of the design system. */
const choice = async (name: string, option: string) => {
  fireEvent.click(screen.getByLabelText(name));
  await settled();
  fireEvent.click(screen.getByRole("option", { name: option }));
  await settled();
};

it("each label names its field and says what it is for", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API])], recent: [SHOP], pipelines: [VARS] });
  await open();
  const labels = () => [...document.querySelectorAll<HTMLLabelElement>("label.ln-row__label, .ln-row__label")].map((el) => `${el.textContent}${el.title ? ` ‹${el.title.replace(/\n/g, "⏎")}›` : ""} -> ${(el as HTMLLabelElement).control?.id ?? "-"}`);
  expect(labels()).toEqual([
    "Name -> run-name",
    "Project -> launch-project",
    "Repo ‹Target repository› -> target-repo",
    "Branch ‹Source branch› -> source-branch",
    "Also ‹Other repositories of Shop› -> -",
    " -> -",
    "Pipeline -> pipeline-select",
    "Sandbox -> sandbox-select",
    "Agent ‹Every free node of the Run› -> -",
    "Skills ‹Added to every node, on top of the instance and project tiers› -> -",
    "Env ‹Environment variables of this Run's sessions, on top of the instance and project layers› -> -",
    "Prompt ‹Free text, an issue link, or both; / completes a skill› -> new-run-input",
    "Files ‹Passed to the entry node as images and files; paste or drop to add, 50.0 MB per run› -> -",
    "Vars ‹Pipeline variables: a value other than the default overrides it› -> -",
    "Provisioning ‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.› -> -",
  ]);
  await press("mode-trigger");
  expect(labels()).toEqual([
    "Name -> trigger-name",
    "Schedule ‹Fires while the daemon runs› -> -",
    "Guard ‹Exit 0 fires, its stdout is the input; non-zero skips. Timeout: Settings › General.› -> -",
    "Overlap ‹Off: a tick is skipped while the previous run is live› -> -",
    "Project -> launch-project",
    "Repo ‹Target repository› -> target-repo",
    "Branch ‹Each fire cuts from this branch› -> source-branch",
    "Also ‹Other repositories of Shop› -> -",
    " -> -",
    "Pipeline -> pipeline-select",
    "Sandbox -> sandbox-select",
    "Agent ‹Every fired Run, free nodes only› -> -",
    "Skills ‹Added to every node, on top of the instance and project tiers› -> -",
    "Input ‹The Run's input when there is no guard, or when the guard prints nothing› -> new-run-input",
    "Vars ‹Pipeline variables: a value other than the default overrides it› -> -",
  ]);
});

it("the last field changed before Run counts, whichever it is", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API]), project("p2", "Blog", [API])], recent: [SHOP], pipelines: [VARS, pipeline("other")] });
  daemon.on("POST /runs", new Status(400, { error: "Not now" }));
  await open();
  await pickProject("Shop");
  say("First");
  const sent: Record<string, unknown> = {};
  let before: Record<string, unknown> = {};
  const last = async (name: string, gesture: () => unknown) => {
    await gesture();
    await settled();
    expect([name, run()]).toEqual([name, "on"]);
    await press("launch-button");
    expect([name, refusal()]).toEqual([name, "Not now"]);
    const body = (asked(/POST .runs /).at(-1) as [string, Record<string, unknown>])[1];
    sent[name] = change(before, body);
    before = body;
  };
  await last("the prompt", () => say("Second"));
  await last("the variable", () => fireEvent.change(screen.getByRole("textbox", { name: "depth" }), { target: { value: "5" } }));
  await last("the branch", () => pickBranch("origin/dev"));
  await last("Auto off", () => press("auto-name-checkbox"));
  await last("the name", () => choose("run-name-input", "Mine"));
  await last("the sandbox", () => choose("sandbox-select", "full"));
  await last("the Pipeline", () => pickPipeline("other"));
  await last("the repository", () => typeRepo(API));
  await last("the Projet", () => pickProject("Blog"));
  expect(sent).toEqual({
    "the prompt": { "pipeline": "vars", "input": "Second", "variables": {}, "pipeline_id": "vars", "target_repo": "/home/me/shop", "project_id": "p1", "source_branch": "main", "auto_name": true },
    "the variable": { variables: { depth: 5 } },
    "the branch": { source_branch: "origin/dev" },
    "Auto off": { auto_name: false },
    "the name": { name: "Mine" },
    "the sandbox": { sandbox: "full" },
    "the Pipeline": { pipeline: "other", variables: {}, pipeline_id: "other" },
    "the repository": { target_repo: "/home/me/api", source_branch: "main" },
    "the Projet": { project_id: "p2" },
  });

});

it("the last field changed before Create counts, whichever it is", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API])], recent: [SHOP], pipelines: [VARS, pipeline("other")] });
  daemon.on("POST /triggers", new Status(400, { error: "Not now" }));
  await open({ openIntent: { kind: "new-trigger" } });
  await choose("trigger-name-input", "Morning");
  say("First");
  const sent: Record<string, unknown> = {};
  let before: Record<string, unknown> = {};
  const last = async (name: string, gesture: () => unknown) => {
    await gesture();
    await settled();
    await press("create-trigger-button");
    expect([name, refusal()]).toEqual([name, "Not now"]);
    const body = (asked(/POST .triggers /).at(-1) as [string, Record<string, unknown>])[1];
    sent[name] = change(before, body);
    before = body;
  };
  await last("the input", () => say("Second"));
  await last("the name", () => choose("trigger-name-input", "Evening"));
  await last("the guard", () => choose("guard-command-input", "true"));
  await last("overlap", () => press("overlap-allow-checkbox"));
  await last("the cap", () => choose("max-concurrent-input", "4"));
  await last("the hour", () => choose("daily-hour", "7"));
  await last("the variable", () => fireEvent.change(screen.getByRole("textbox", { name: "depth" }), { target: { value: "5" } }));
  await last("the branch", () => pickBranch("fix/x"));
  await last("Auto off", () => press("auto-name-checkbox"));
  await last("the sandbox", () => choose("sandbox-select", "off"));
  await last("the Pipeline", () => pickPipeline("other"));
  await last("the Projet", () => pickProject("No project"));
  expect(sent).toEqual({
    "the input": {
      "name": "Morning",
      "pipeline_id": "vars",
      "cron": "0 9 * * *",
      "input_template": "Second",
      "target_repo": "/home/me/shop",
      "project_id": "p1",
      "source_branch": "main",
      "overlap_policy": "skip",
      "sandbox": "gone",
      "harness": "gone",
      "agent_choice": "gone",
      "auto_name": true,
      "variables": {},
    },
    "the name": { name: "Evening" },
    "the guard": { guard_command: "true" },
    "overlap": { overlap_policy: "allow" },
    "the cap": { max_concurrent: 4 },
    "the hour": { cron: "0 7 * * *" },
    "the variable": { variables: { depth: 5 } },
    "the branch": { source_branch: "fix/x" },
    "Auto off": { auto_name: false },
    "the sandbox": { sandbox: "off" },
    "the Pipeline": { pipeline_id: "other", variables: {} },
    "the Projet": { project_id: "gone" },
  });

});

it("the sections of the extensions hear of the Projet chosen, on the same repository", async () => {
  start({ projects: [project("p1", "Shop", [SHOP]), project("p2", "Blog", [SHOP])], recent: [SHOP] });
  const { handed } = serveSections();
  await open();
  await pickProject("Shop");
  const heard = [handed("other").targetProject?.id];
  await pickProject("Blog");
  heard.push(handed("other").targetProject?.id);
  expect(heard).toEqual(["p1", "p2"]);
});

it("the branches say how fresh they are: fetched when the form opens, again on demand, brought up to date in place (#802, #803)", async () => {
  start({ recent: [SHOP] });
  setClock();
  const at = (hours: number) => new Date(NOW.getTime() - hours * 3_600_000).toISOString();
  const behind = { branches: [local("main", { head: true, upstream: "origin/main", ahead: 0, behind: 2, last_commit_at: at(48) }), remote("origin/main")], last_fetch_at: at(3) };
  daemon.state.repos[SHOP] = behind;
  const slow = later({ default_source: null, ...behind, last_fetch_at: at(0), fetch_error: null });
  daemon.on("POST /repos/fetch", slow.answer);
  await open();
  const branch = () => row("Branch", true);
  const pop = () => [...document.querySelectorAll(".d-pop")].flatMap((el) => seen(el));
  const first = branch();
  slow.release();
  await settled();
  expect([first, branch(), asked(/repos\/(fetch|branches)/)]).toEqual([
    ["[<laptop> main Sun <chevron-down>]", "[<refresh-cw> Fetching all remotes…]‹Fetching all remotes…›"],
    ["[<laptop> main Sun <chevron-down>]", "[<refresh-cw> 2↓]‹2↓ vs origin/main›"],
    ["POST /repos/fetch?path=/home/me/shop", "GET /repos/branches?path=/home/me/shop"],
  ]);
  daemon.on("POST /repos/fast-forward", { fast_forward: { branch: "main", upstream: "origin/main", from: "aaaaaaa", to: "bbbbbbb", commits: 2, checkout: null }, ...behind, branches: [local("main", { head: true, upstream: "origin/main", ahead: 0, behind: 0, last_commit_at: at(1) }), remote("origin/main")], default_source: null, fetch_error: null });
  await press("source-branch-sync");
  expect([pop(), asked(/repos\/branches/).length]).toEqual([
    [
      "<triangle-alert> main is 2 commits behind origin/main",
      "Fetched 3 h ago. Fast-forward moves main onto origin/main — no merge, no rebase, no push. Or launch from the upstream ref and leave it alone.",
      "[<chevrons-right>Fast-forward main] [<cloud>Launch from origin/main] [<refresh-cw>Fetch again]",
      "fetch on open · on repo change · here never merges, rebases or pushes",
    ],
    2,
  ]);
  fireEvent.click(screen.getByRole("button", { name: /Fast-forward/ }));
  await settled();
  expect([branch(), pop(), asked(/fast-forward/)]).toEqual([
    ["[<laptop> main 1h <chevron-down>]", "[<check> Up to date with origin/main]‹Up to date with origin/main›"],
    [
      "<check> main fast-forwarded to origin/main",
      "2 commits. No file changed: the branch was checked out nowhere, so only the ref moved.",
      "aaaaaaa → bbbbbbb",
      "[<refresh-cw>Fetch again]",
      "fetch on open · on repo change · here never merges, rebases or pushes",
    ],
    [["POST /repos/fast-forward?path=/home/me/shop", { branch: "main" }]],
  ]);
  daemon.on("POST /repos/fetch", { default_source: null, ...behind, fetch_error: { kind: "network", message: "no route to host" } });
  fireEvent.click(screen.getByRole("button", { name: /Fetch/ }));
  await settled();
  expect([branch(), pop()]).toEqual([
    ["[<laptop> main Sun <chevron-down>]", "[<cloud-off> Gap unknown — the last fetch failed]‹Gap unknown — the last fetch failed›"],
    [
      "<cloud-off> Gap unknown — fetch failed",
      "Last successful fetch 3 h ago. Launching is still possible: the run will cut from main as it is on disk.",
      "no route to host",
      "[<refresh-cw>Fetch again] [<cloud>Launch from origin/main]",
      "fetch on open · on repo change · here never merges, rebases or pushes",
    ],
  ]);
});

it("without the right to read the disk nor a repository used lately, a repository is picked under its Projet, which it takes along", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, DOCS], { included: [{ path: DOCS, read_only: true }] }), project("p2", "Blog", [API, BLOG])] });
  Object.assign(daemon.state.denied, { "repository read": "No disk for you.", "run create": "Not outside a Project." });
  await act(async () => void (await useRunCreationRightsStore.getState().refresh(daemon.state.projects)));
  await open();
  say("x");
  const form = () => [row("Project").join(), repo().value, row("Also"), run(), localStorage.getItem("pdo.newRun.lastProject")];
  const steps: unknown[] = [form()];
  await press("repo-groups-trigger");
  steps.push(seen(screen.getByRole("listbox", { name: "Repositories" })));
  await pick(/shop/);
  await settled();
  steps.push(form());
  expect(steps).toEqual([
    ["[<briefcase> Pick a project… <chevron-down>]", "", ["(no row)"], "off", null],
    ["Blog", "[<history> ~ /api]", "[<history> ~ /blog]", "Shop", "[<history> ~ /shop]", "[<history> ~ /docs]", "---", "[<square-dashed> No repository work/ folder, no git]"],
    [
      "[<briefcase> Shop set from the repo <chevron-down>]",
      "/home/me/shop",
      ["{on Use /home/me/docs as a secondary repository} ~ /docs [Read-only <chevron-down>] [<git-branch> trunk]", "<info>Checked from Shop's defaults (Settings › Projects)."],
      "on",
      "p1",
    ],
  ]);
  await press("launch-button");
  expect(posted().at(-1)).toEqual({
    "pipeline": "fix",
    "input": "x",
    "variables": {},
    "pipeline_id": "fix",
    "target_repo": "/home/me/shop",
    "project_id": "p1",
    "target_repos": [{ repo: "/home/me/shop", base_branch: "main" }, { repo: "/home/me/docs", base_branch: "trunk", read_only: true }],
    "source_branch": "main",
    "auto_name": true,
  });
});

it("one attachment alone is counted as one, and its weight drawn", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:x" }));
  start({ recent: [SHOP], settings: { max_attachments_mb: { ...SETTINGS.max_attachments_mb, effective: 1 } } });
  await open();
  const meter = () => screen.queryByTestId("attachments-meter")?.querySelector("span")?.style.width ?? null;
  const before = [meter(), screen.queryByTestId("attachments-counter")];
  await drop([file("a.png", "image/png", 512 * 1024)]);
  await press("new-run-cancel");
  const alone = [meter(), screen.getByTestId("attachments-counter").textContent, screen.getByTestId("attachments-close-warning").textContent];
  await drop([file("notes.txt", "text/plain", 1024)]);
  const both = screen.getByTestId("attachments-counter").textContent;
  // A file of a single byte, of a type nobody knows, is a file.
  await drop([file("LICENSE", "", 1)]);
  expect(screen.getByTestId("attachments-counter").textContent).toContain("2 files");
  expect([before, alone, both]).toEqual([[null, null], ["50%", "1 image · 512 KB / 1.0 MB", "1 attachment lost on close"], "1 image, 1 file · 513 KB / 1.0 MB"]);
});

it("the repositories of a Projet may each be written or only read; one added by hand stays when the Projet changes", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API], { included: [{ path: API, read_only: false }] }), project("p2", "Blog", [BLOG])], recent: [SHOP] });
  await open();
  await pickProject("Shop");
  say("x");
  await choice(`Access of ${API} in this Run`, "Read-only");
  await press("add-secondary-repo");
  fireEvent.change(screen.getByRole("textbox", { name: "Secondary repository 2" }), { target: { value: DOCS } });
  await settled();
  await press("launch-button");
  expect(posted().at(-1)!.target_repos).toEqual([
    { repo: "/home/me/shop", base_branch: "main" },
    { repo: "/home/me/api", base_branch: "main", read_only: true },
    { repo: "/home/me/docs", base_branch: "trunk", read_only: false },
  ]);
  await pickProject("Blog");
  expect([row("Also"), row("+ repo").slice(0, 2)]).toEqual([["(no row)"], ["<folder-git2>", "{Secondary repository 1: /home/me/docs} ~ /docs"]]);
});

it("a branch picked comes back in each repository that has it, whatever happens while it is read; without a list the daemon picks", async () => {
  start({ recent: [SHOP], repos: { ...REPOS, [BLOG]: { branches: [local("trunk"), local("fix/x")] } } });
  await open();
  say("x");
  await pickBranch("fix/x");
  const slow = later({ branches: [local("trunk"), local("fix/x")], last_fetch_at: null, fetch_error: null });
  daemon.on("GET /repos/branches", slow.answer);
  daemon.on("POST /repos/fetch", slow.answer);
  const previews = asked(/preview/).length;
  await typeRepo(BLOG);
  // The lists are read again before the first one came.
  await act(async () => announceLaunchOfferChanged());
  await settled();
  const waiting = [footer(), asked(/preview/).length - previews];
  slow.release();
  await settled();
  const steps: unknown[] = [waiting, footer()];
  daemon.on("GET /repos/branches", { branches: [], last_fetch_at: null, fetch_error: null });
  daemon.on("POST /repos/fetch", { branches: [], last_fetch_at: null, fetch_error: null });
  await typeRepo(DOCS);
  steps.push(footer(), run());
  daemon.on("GET /repos/branches", new Status(500, { error: "disk" }));
  daemon.on("POST /repos/fetch", new Status(500, { error: "disk" }));
  await typeRepo(API);
  await press("launch-button");
  steps.push(footer(), posted().at(-1)!.source_branch ?? "the daemon's");
  expect(steps).toEqual([
    ["3 nodes · claude · blog@default branch", 0],
    "3 nodes · claude · blog@fix/x",
    "3 nodes · claude · docs@default branch",
    "off: /home/me/docs has no commit yet",
    "3 nodes · claude · api@default branch",
    "the daemon's",
  ]);
});

it("a branch picked is still there when the Projets come late, and have the branches read again", async () => {
  const branches = { branches: [local("trunk"), local("fix/x"), local("next")], last_fetch_at: null, fetch_error: null };
  start({ recent: [SHOP], repos: { ...REPOS, [BLOG]: { branches: branches.branches } } });
  const projects = later([project("p2", "Blog", [BLOG], { source_branches: [{ path: BLOG, branch: "next" }] })]);
  daemon.on("GET /projects", projects.answer);
  await open();
  say("x");
  await pickBranch("fix/x");
  const slow = later(branches);
  daemon.on("GET /repos/branches", slow.answer);
  daemon.on("POST /repos/fetch", slow.answer);
  await typeRepo(BLOG);
  const [read, before] = [asked(/ \/repos/).length, row("Project")];
  projects.release();
  await settled();
  const again = asked(/ \/repos/).slice(read);
  slow.release();
  await settled();
  expect([before, again, row("Project"), footer(), run()]).toEqual([
    ["(no row)"],
    ["POST /repos/fetch?path=/home/me/blog&fixed=next", "GET /repos/branches?path=/home/me/blog&fixed=next"],
    ["[<briefcase> Blog 1 repo <chevron-down>]"],
    "3 nodes · claude · blog@fix/x",
    "on",
  ]);
});

it("a key typed in the filter of the Pipelines goes to the filter; Escape closes the list of Projets, not the form", async () => {
  start({ projects: [project("p1", "Shop", [SHOP])], pipelines: ["Fix a bug", "Write docs"].map((name) => pipeline(name.toLowerCase().replaceAll(" ", "-"), { name })) });
  await open();
  expect(row("Pipeline", true)).toEqual(["[<workflow> Fix a bug 3n <chevron-down>]‹Fix a bug · /home/me/.pdo/pipelines/fix-a-bug.yaml›"]);
  await press("pipeline-select");
  const field = screen.getByTestId("pipeline-select-filter") as HTMLInputElement;
  act(() => field.focus());
  fireEvent.change(field, { target: { value: "i" } });
  const typed = fireEvent.keyDown(field, { key: "w" });
  await settled();
  expect([typed, field.value, document.activeElement === field]).toEqual([true, "i", true]);
  fireEvent.keyDown(field, { key: "Escape" });
  fireEvent.keyDown(field, { key: "Escape" });
  await settled();
  await press("project-combobox");
  const opened = screen.queryByTestId("project-combobox-menu") !== null;
  fireEvent.keyDown(screen.getByTestId("project-combobox"), { key: "Escape" });
  await settled();
  expect([opened, screen.queryByTestId("project-combobox-menu"), onClose.mock.calls.length]).toEqual([true, null, 0]);
});

it("an extension opens the form in a Projet alone; no Projet is offered when none is allowed", async () => {
  start({ projects: [project("p1", "Shop", [SHOP]), project("p2", "Blog", [BLOG])], recent: [SHOP] });
  localStorage.setItem("pdo.newRun.lastProject", "p1");
  await open({ openIntent: { kind: "run", prefill: { extension: "shop", project: "p2" } } as never });
  expect([row("Project"), repo().value]).toEqual([["[<briefcase> Blog 1 repo <chevron-down>]"], BLOG]);
  cleanup();
  Object.assign(daemon.state.denied, { "run create": "Not here.", "run create p1": "Not here.", "run create p2": "Not here." });
  await act(async () => void (await useRunCreationRightsStore.getState().refresh(daemon.state.projects)));
  await open();
  expect([row("Project"), row("Repo"), run()]).toEqual([["(no row)"], ["<folder-git2>", "{Target repository: (Path or URL)}", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]"], "off"]);
});

it("a Run without a name is saved without one, and one named with its name", async () => {
  start({ recent: [SHOP] });
  const { heard } = serveSections();
  await open();
  say("x");
  await press("launch-button");
  await choose("run-name-input", " Fix ");
  say("x");
  await press("launch-button");
  expect(heard).toEqual(["saved {\"kind\":\"run\",\"id\":\"r-new\",\"attributes\":{}}", "saved {\"kind\":\"run\",\"id\":\"r-new\",\"attributes\":{},\"name\":\"Fix\"}"]);
});

it("while the Pipelines are read, none is offered", async () => {
  start({ recent: [SHOP] });
  const slow = later([pipeline("fix", { name: "Fix a bug" })]);
  daemon.on("GET /pipelines", slow.answer);
  await open();
  // Pale while nothing is chosen, then written as a choice.
  const style = () => screen.getByTestId("pipeline-select").querySelector(".d-sel__val")?.className;
  const waiting = [row("Pipeline"), footer(), style()];
  slow.release();
  await settled();
  expect([waiting, row("Pipeline"), style()]).toEqual([
    [["[off <workflow> No pipeline <chevron-down>]"], "claude · shop@main", "d-sel__val d-sel__val--ph"],
    ["[<workflow> Fix a bug 3n <chevron-down>]"],
    "d-sel__val ln-pp__val",
  ]);
});
