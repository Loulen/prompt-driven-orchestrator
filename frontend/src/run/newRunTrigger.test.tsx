import { fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { later, Status } from "../test/daemon";
import { local, pipeline, profile, project, remote } from "../test/launchDaemon";
import { API, aroundEachForm, asked, BLOG, button, choose, CLONE, cloneJob, daemon, DOCS, footer, onClose, onCreated, onTriggerSaved, open, pickBranch, pickPipeline, press, prompt, refusal, repo, row, run, say, settled, SHOP, shown, start, tick, TOOL, typeRepo } from "../test/newRunForm";
import { seen } from "../test/seen";

/** New Run in its Trigger mode, from its opening to `POST` or `PATCH /triggers`. */
aroundEachForm();
/** Whether the Trigger may be created or saved, and the sentence that says why not. */
const create = () => {
  const button = screen.getByTestId(/^(create|save)-trigger-button$/) as HTMLButtonElement;
  const why = screen.queryByTestId("trigger-reject-reason")?.textContent;
  return `${button.textContent} ${button.disabled ? "off" : "on"}${why ? `: ${why}` : ""}`;
};
const trigger = (over = {}) => ({
  id: "t1", name: "Weekly sweep", pipeline_id: "nightly", pipeline_name: "nightly", target_repo: SHOP, input_template: "Sweep {date}", variables: { depth: 5 }, cron: "30 14 * * *",
  overlap_policy: "allow", max_concurrent: 2, auto_name: false, enabled: true, project_id: "p1", source_branch: "fix/x", guard_command: "test -s inbox", sandbox: "full", harness: "codex",
  target_repos: JSON.stringify([{ repo: SHOP }, { repo: DOCS, base_branch: "trunk", read_only: true }, { repo: API, base_branch: "develop" }]), skills: [{ id: "s1", name: "tdd" }], ...over,
});
const NIGHTLY = pipeline("nightly", { prompt_required: false, variables: { depth: { var_type: "int", default: 2 } } });

it("a Trigger: its name, its schedule, its guard tried as typed, its overlap, then created as filled", async () => {
  start({ projects: [project("p1", "Shop", [SHOP])], recent: [SHOP], pipelines: [pipeline("fix"), NIGHTLY] });
  daemon.state.repos[SHOP] = { branches: [local("main", { upstream: "origin/main" }), remote("origin/release")] };
  daemon.on("POST /triggers", { id: "t-new", name: "Morning", attributes: {} });
  const { close, reopen } = await open();
  // The repository chosen for a Run stays when the form becomes a Trigger's.
  say("Draft");
  await press("mode-trigger");
  // Two tabs to a screen reader, the one on screen said.
  expect(screen.getAllByRole("tab").map((el) => `${el.textContent} ${el.getAttribute("aria-selected")}`)).toEqual(["Run false", "Trigger true"]);
  expect([seen(screen.getByTestId("new-run-modal")), footer()]).toEqual([
    [
      "New Trigger",
      "[<play> Run] [on <calendar-clock> Trigger]",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close]",
      "When",
      "Name",
      "{Untitled trigger: (Untitled trigger)}",
      "{on }Auto",
      "Schedule",
      "[15 min] [Hourly] [on Daily] [Cron]",
      "{Hour: 9} : {Minute: 0} 0 9 * * * UTC",
      "Guard",
      "{Guard command: (gh issue list --label ready | grep .)} [off <flask-conical>Test]",
      "Overlap",
      "[ Allow concurrent fires] max {off Max concurrent runs: (∞)}",
      "Where",
      "Project",
      "[<briefcase> Shop 1 repo <chevron-down>]",
      "Repo",
      "<folder-git2>",
      "{Target repository: /home/me/shop} ~ /shop",
      "primary <circle-check> [<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "Branch",
      "[<laptop> main <chevron-down>]",
      "[<laptop> No upstream branch]",
      "<triangle-alert>",
      "[<plus> Repository outside Shop]",
      "How",
      "Pipeline",
      "[<workflow> fix 3n <chevron-down>]",
      "Sandbox",
      "<box> {sandbox-select: (Default) | Off, on the host | full | minimal} <chevron-down>",
      "Agent",
      "[<icon> Inherit claude · — · — <chevron-down>]",
      "Skills",
      "[<sparkles> Skills No skill <chevron-down>]",
      "What",
      "Input",
      "{Free-text input: Draft}",
      "0 9 * * * UTC · fix",
      "[Cancel] [off <calendar-clock>CreateCtrl ↵]",
    ],
    "0 9 * * * UTC · fix",
  ]);

  // The schedule.
  const schedule = [];
  for (const [id, value] of [["preset-every_15_min"], ["preset-hourly"], ["preset-daily"], ["daily-hour", "31"], ["daily-minute", "-4"], ["daily-hour", ""], ["daily-hour", "7"], ["daily-minute", "75"], ["preset-custom"], ["raw-cron-input", " */5 * * * * "], ["raw-cron-input", "0 9 * * 1"]] as const) {
    if (value === undefined) await press(id);
    else await choose(id, value);
    schedule.push([shown("Schedule").replace(/\[(15 min|Hourly|Daily|Cron)\] /g, ""), footer()]);
  }
  expect(schedule).toEqual([
    ["[on 15 min] */15 * * * *", "*/15 * * * * · fix"],
    ["[on Hourly] 0 * * * *", "0 * * * * · fix"],
    ["[on Daily] {Hour: 9} : {Minute: 0} 0 9 * * * UTC", "0 9 * * * UTC · fix"],
    ["[on Daily] {Hour: 23} : {Minute: 0} 0 23 * * * UTC", "0 23 * * * UTC · fix"],
    ["[on Daily] {Hour: 23} : {Minute: 0} 0 23 * * * UTC", "0 23 * * * UTC · fix"],
    ["[on Daily] {Hour: 0} : {Minute: 0} 0 0 * * * UTC", "0 0 * * * UTC · fix"],
    ["[on Daily] {Hour: 7} : {Minute: 0} 0 7 * * * UTC", "0 7 * * * UTC · fix"],
    ["[on Daily] {Hour: 7} : {Minute: 59} 59 7 * * * UTC", "59 7 * * * UTC · fix"],
    ["[on Cron] {Cron: (*/15 * * * *)}", "no schedule · fix"],
    ["[on Cron] {Cron: */5 * * * * }", "*/5 * * * * · fix"],
    ["[on Cron] {Cron: 0 9 * * 1} UTC", "0 9 * * 1 UTC · fix"],
  ]);

  // The guard, tried in the repository of the Trigger.
  const verdict = async (answer: unknown) => {
    daemon.on("POST /triggers/guard/test", answer);
    await press("guard-test-button");
    return row("Guard").slice(1);
  };
  const guard = (over: object) => ({ outcome: "pass", exit_code: 0, stdout: "", stderr: "", duration_ms: 12, timed_out: false, ...over });
  await choose("guard-command-input", " gh issue list ");
  const slow = later(guard({ stdout: "#1\n#2" }));
  daemon.on("POST /triggers/guard/test", slow.answer);
  await press("guard-test-button");
  expect(row("Guard")).toEqual(["{Guard command: gh issue list } [off <loader-circle>Testing…]"]);
  slow.release();
  await settled();
  expect([row("Guard").slice(1), asked(/guard.test/)]).toEqual([
    ["<circle-check> Would fire exit 0", "stdout #1", "#2"],
    [["POST /triggers/guard/test", { guard_command: "gh issue list", target_repo: "/home/me/shop", project_id: "p1" }]],
  ]);
  await choose("guard-command-input", "gh pr list");
  expect(row("Guard")).toHaveLength(1);
  say("");
  expect(create()).toEqual("CreateCtrl ↵ off"); // What the guard writes is the input.
  expect(await verdict(guard({ outcome: "error", exit_code: null, timed_out: true, stderr: "killed" }))).toEqual(["<circle-x> Guard error", "stderr killed"]);
  expect([await verdict(guard({})), await verdict(guard({ outcome: "skip", exit_code: 1, stderr: "no ready issue" })), await verdict(new Status(500, { error: "no shell here" }))]).toEqual([
    ["<circle-check> Would fire exit 0 Empty input: the fire would be rejected"],
    ["<circle-arrow-right> Would skip exit 1", "stderr no ready issue"],
    ["no shell here"],
  ]);
  // The daemon that could not try it is an alert, not one verdict more.
  expect(screen.getByTestId("guard-test-error").getAttribute("role")).toBe("alert");
  await pickPipeline("nightly");
  expect(await verdict(guard({}))).toEqual(["<circle-check> Would fire exit 0"]);

  // The overlap: a cap only when fires may overlap.
  expect(shown("Overlap")).toEqual("[ Allow concurrent fires] max {off Max concurrent runs: (∞)}");
  expect(screen.getByRole("switch", { name: "Allow concurrent fires" })).not.toBeChecked();
  await press("overlap-allow-checkbox");
  expect((screen.getByTestId("max-concurrent-input") as HTMLInputElement).type).toBe("number");
  await choose("max-concurrent-input", "3");
  expect([shown("Overlap"), footer(), create()]).toEqual(["[on Allow concurrent fires] max {Max concurrent runs: 3}", "0 9 * * 1 UTC · nightly", "CreateCtrl ↵ off"]);
  await choose("trigger-name-input", " Morning ");
  await pickBranch("origin/release");
  expect([row("Branch"), create()]).toEqual([["[<cloud> origin/release <chevron-down>]", "[<cloud> Remote ref — as of the last fetch]"], "CreateCtrl ↵ on"]);
  // Ctrl+Enter creates only what Create would.
  await choose("trigger-name-input", " ");
  fireEvent.keyDown(prompt(), { key: "Enter", ctrlKey: true });
  await settled();
  expect(asked(/POST .triggers /)).toEqual([]);
  await choose("trigger-name-input", " Morning ");
  daemon.on("POST /triggers", new Status(400, { error: "Name already taken" }));
  await press("create-trigger-button");
  expect([refusal(), onClose.mock.calls.length]).toEqual(["Name already taken", 0]);
  daemon.on("POST /triggers", { id: "t-new", name: "Morning", attributes: { by: "me" } });
  await press("create-trigger-button");
  expect([asked(/POST .triggers /).at(-1), onClose.mock.calls.length, onTriggerSaved.mock.calls.length, onCreated.mock.calls.length]).toEqual([
    [
      "POST /triggers",
      {
        "name": "Morning",
        "pipeline_id": "nightly",
        "cron": "0 9 * * 1",
        "guard_command": "gh pr list",
        "target_repo": "/home/me/shop",
        "project_id": "p1",
        "source_branch": "origin/release",
        "overlap_policy": "allow",
        "max_concurrent": 3,
        "sandbox": null,
        "harness": null,
        "agent_choice": null,
        "auto_name": true,
        "variables": {},
      },
    ],
    1,
    1,
    0,
  ]);
  await close();
  await reopen({ openIntent: { kind: "new-trigger" } });
  expect(seen(screen.getByTestId("new-run-modal"))).toEqual([
    "New Trigger",
    "[<play> Run] [on <calendar-clock> Trigger]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "When",
    "Name",
    "{Untitled trigger: (Untitled trigger)}",
    "{on }Auto",
    "Schedule",
    "[15 min] [Hourly] [on Daily] [Cron]",
    "{Hour: 9} : {Minute: 0} 0 9 * * * UTC",
    "Guard",
    "{Guard command: (gh issue list --label ready | grep .)} [off <flask-conical>Test]",
    "Overlap",
    "[ Allow concurrent fires] max {off Max concurrent runs: (∞)}",
    "Where",
    "Project",
    "[<briefcase> Shop 1 repo <chevron-down>]",
    "Repo",
    "<folder-git2>",
    "{Target repository: /home/me/shop} ~ /shop",
    "primary <circle-check> [<chevron-down> Show the repositories]",
    "[<folder-search> Browse folders]",
    "Branch",
    "[<cloud> origin/release <chevron-down>]",
    "[<cloud> Remote ref — as of the last fetch]",
    "[<plus> Repository outside Shop]",
    "How",
    "Pipeline",
    "[<workflow> nightly 3n <chevron-down>]",
    "Sandbox",
    "<box> {sandbox-select: (Default) | Off, on the host | full | minimal} <chevron-down>",
    "Agent",
    "[<icon> Inherit claude · — · — <chevron-down>]",
    "Skills",
    "[<sparkles> Skills No skill <chevron-down>]",
    "What",
    "Input",
    "{Free-text input: (Free-text input)}",
    "Vars",
    "depth {depth: 2} int",
    "0 9 * * * UTC · nightly",
    "[Cancel] [off <calendar-clock>CreateCtrl ↵]",
  ]);
});

it("a Trigger with neither a prompt nor a guard is held as soon as the form makes one", async () => {
  start({ recent: [SHOP], pipelines: [pipeline("fix")] });
  await open();
  await press("mode-trigger");
  await choose("trigger-name-input", "Bad");
  expect(create()).toEqual("CreateCtrl ↵ off: This pipeline requires a prompt. Add a guard command, an input template, or mark the pipeline prompt-not-required.");
});

it("the agent of a Trigger is the one its Runs name: kept, changed, or given back to « Inherit » (CORE-648)", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API])], pipelines: [NIGHTLY], profiles: [profile("pro", "Pro", "codex", "o5"), profile("fast", "Fast", "claude", "haiku")] });
  daemon.on("PATCH /triggers/t1", { id: "t1" });
  daemon.on("POST /triggers", { id: "t2" });
  const pick = async (name: string) => (await press("run-agent-control"), fireEvent.click(within(screen.getByTestId("run-agent-control-popover")).getByText(name)), settled());
  const { close, reopen } = await open();
  const saved: Record<string, [string, unknown]> = {};
  const save = async (what: string) => {
    const agent = row("Agent")[0];
    await press(/^(create|save)-trigger-button$/);
    saved[what] = [agent, (asked(/(POST|PATCH) .triggers( |.t1)/).at(-1)![1] as { agent_choice: unknown }).agent_choice];
    await close();
  };
  await press("mode-trigger");
  await choose("trigger-name-input", "Morning");
  await pick("Fast");
  await save("created with one");
  const edit = (agent_choice?: object) => reopen({ openIntent: { kind: "edit-trigger", trigger: trigger({ target_repos: undefined, agent_choice }) } });
  await edit({ mode: "profile", profile_id: "pro" });
  await save("kept");
  await edit({ mode: "custom", harness: "claude", model: "opus", effort: "high" });
  await save("a combination kept");
  await edit({ mode: "profile", profile_id: "pro" });
  await pick("Fast");
  await save("changed");
  await edit();
  await pick("Pro");
  await save("one where there was none");
  await edit({ mode: "profile", profile_id: "pro" });
  await pick("Inherit");
  await save("given back");
  expect(saved).toEqual({
    "created with one": ["[<icon> Fast claude · haiku · — <chevron-down>]", { mode: "profile", profile_id: "fast" }],
    "kept": ["[C Pro codex · o5 · — <chevron-down>]", { mode: "profile", profile_id: "pro" }],
    "a combination kept": ["[<icon> Custom claude · opus · high <chevron-down>]", { mode: "custom", harness: "claude", model: "opus", effort: "high" }],
    "changed": ["[<icon> Fast claude · haiku · — <chevron-down>]", { mode: "profile", profile_id: "fast" }],
    "one where there was none": ["[C Pro codex · o5 · — <chevron-down>]", { mode: "profile", profile_id: "pro" }],
    "given back": ["[<icon> Inherit claude · — · — <chevron-down>]", null],
  });
});

it("a Trigger edited: opened as it is, saved whole; the next form opens without it", async () => {
  start({
    projects: [project("p1", "Shop", [SHOP, API]), project("p2", "Docs", [DOCS])],
    recent: [BLOG],
    pipelines: [pipeline("fix"), NIGHTLY, pipeline("trial", { validation: { kind: "none" } })],
    settings: { skills: [] },
  });
  daemon.on("GET /settings/skills", { skills: [{ id: "s1", name: "tdd", description: "", folder: "", path: "", source: "local", valid: true, files: [] }], folders: [], root_path: "" });
  daemon.on("PATCH /triggers/t1", { id: "t1", name: "Weekly sweep" });
  const { close, reopen } = await open({ openIntent: { kind: "edit-trigger", trigger: trigger() } });
  await settled();
  expect([seen(screen.getByTestId("new-run-modal")), create()]).toEqual([
    [
      "Edit Trigger",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close]",
      "When",
      "Name",
      "{Untitled trigger: Weekly sweep}",
      "{}Auto",
      "Schedule",
      "[15 min] [Hourly] [on Daily] [Cron]",
      "{Hour: 14} : {Minute: 30} 30 14 * * * UTC",
      "Guard",
      "{Guard command: test -s inbox} [<flask-conical>Test]",
      "Overlap",
      "[on Allow concurrent fires] max {Max concurrent runs: 2}",
      "Where",
      "Project",
      "[<briefcase> Shop 2 repos <chevron-down>]",
      "Repo",
      "<folder-git2>",
      "{Target repository: /home/me/shop} ~ /shop",
      "primary <circle-check> [<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "Branch",
      "[<laptop> fix/x <chevron-down>]",
      "[<laptop> No upstream branch]",
      "<triangle-alert>",
      "Also",
      "{on Use /home/me/api as a secondary repository} ~ /api [Read-write <chevron-down>] [<git-branch> develop]",
      "+ repo",
      "<folder-git2>",
      "{Secondary repository 1: /home/me/docs} ~ /docs",
      "<circle-check> [<chevron-down> Show the repositories]",
      "[<folder-search> Browse folders]",
      "[on read-only] [writable]",
      "[<trash2> Remove secondary repository]",
      "[<laptop> trunk <chevron-down>]",
      "[<laptop> No upstream branch]",
      "[<plus> Repository outside Shop]",
      "How",
      "Pipeline",
      "[<workflow> nightly 3n <chevron-down>]",
      "Sandbox",
      "<box> {sandbox-select: Default | Off, on the host | (full) | minimal} <chevron-down>",
      "Agent",
      "[<icon> Inherit claude · — · — <chevron-down>]",
      "Skills",
      "[<sparkles> Skills 1 active skill <chevron-down>]",
      "What",
      "Input",
      "{Free-text input: Sweep {date}}",
      "Vars",
      "depth {depth: 5} int",
      "30 14 * * * UTC · nightly",
      "[Cancel] [<save>SaveCtrl ↵]",
    ],
    "SaveCtrl ↵ on",
  ]);
  await press("save-trigger-button");
  expect(asked(/PATCH/)).toEqual([
    [
      "PATCH /triggers/t1",
      {
        "name": "Weekly sweep",
        "pipeline_id": "nightly",
        "cron": "30 14 * * *",
        "input_template": "Sweep {date}",
        "guard_command": "test -s inbox",
        "target_repo": "/home/me/shop",
        "project_id": "p1",
        "target_repos": [{ repo: "/home/me/shop", base_branch: "fix/x" }, { repo: "/home/me/docs", base_branch: "trunk", read_only: true }, { repo: "/home/me/api", base_branch: "develop", read_only: false }],
        "source_branch": "fix/x",
        "overlap_policy": "allow",
        "max_concurrent": 2,
        "sandbox": "full",
        "harness": "codex",
        "agent_choice": null,
        "skills": [{ id: "s1", name: "tdd" }],
        "auto_name": false,
        "variables": { depth: 5 },
      },
    ],
  ]);

  // Nothing of it is left in the next New Run, nor in the next New Trigger.
  await close();
  await reopen({ openIntent: { kind: "edit-trigger", trigger: trigger({ cron: "0  * * * *", overlap_policy: "skip", max_concurrent: undefined, sandbox: "gone", project_id: undefined, target_repos: "{broken", guard_command: undefined }) } });
  expect([shown("Schedule"), shown("Guard"), shown("Overlap"), row("Sandbox"), row("Project"), row("+ repo"), create()]).toEqual([
    "[15 min] [on Hourly] [Daily] [Cron] 0 * * * *",
    "{Guard command: (gh issue list --label ready | grep .)} [off <flask-conical>Test]",
    "[ Allow concurrent fires] max {off Max concurrent runs: (∞)}",
    ["<box> {sandbox-select: Default | Off, on the host | full | minimal | (gone — missing)} <chevron-down> Missing profile"],
    ["[<briefcase> No project <chevron-down>]"],
    ["(no row)"],
    "SaveCtrl ↵ off",
  ]);
  await close();
  await reopen({ openIntent: { kind: "new-trigger" } });
  expect(seen(screen.getByTestId("new-run-modal"))).toEqual([
    "New Trigger",
    "[<play> Run] [on <calendar-clock> Trigger]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "When",
    "Name",
    "{Untitled trigger: (Untitled trigger)}",
    "{on }Auto",
    "Schedule",
    "[15 min] [Hourly] [on Daily] [Cron]",
    "{Hour: 9} : {Minute: 0} 0 9 * * * UTC",
    "Guard",
    "{Guard command: (gh issue list --label ready | grep .)} [off <flask-conical>Test]",
    "Overlap",
    "[ Allow concurrent fires] max {off Max concurrent runs: (∞)}",
    "Where",
    "Project",
    "[<briefcase> Docs 1 repo <chevron-down>]",
    "Repo",
    "<folder-git2>",
    "{Target repository: /home/me/docs} ~ /docs",
    "primary <circle-check> [<chevron-down> Show the repositories]",
    "[<folder-search> Browse folders]",
    "Branch",
    "[<laptop> trunk <chevron-down>]",
    "[<laptop> No upstream branch]",
    "<triangle-alert>",
    "[<plus> Repository outside Docs]",
    "How",
    "Pipeline",
    "[<workflow> fix 3n <chevron-down>]",
    "Sandbox",
    "<box> {sandbox-select: (Default) | Off, on the host | full | minimal} <chevron-down>",
    "Agent",
    "[<icon> Inherit claude · — · — <chevron-down>]",
    "Skills",
    "[<sparkles> Skills No skill <chevron-down>]",
    "What",
    "Input",
    "{Free-text input: (Free-text input)}",
    "This pipeline requires a prompt. Add a guard command, an input template, or mark the pipeline prompt-not-required.",
    "0 9 * * * UTC · fix",
    "[Cancel] [off <calendar-clock>CreateCtrl ↵]",
  ]);
  await close();
  await reopen({ openIntent: { kind: "edit-trigger", trigger: trigger({ cron: "0 9 * * 1", target_repo: undefined, target_repos: undefined }) } });
  expect([shown("Schedule"), repo().value, create()]).toEqual(["[15 min] [Hourly] [Daily] [on Cron] {Cron: 0 9 * * 1} UTC", "", "SaveCtrl ↵ off"]);
  // Its Pipeline is kept, were it a test one.
  await close();
  await reopen({ openIntent: { kind: "edit-trigger", trigger: trigger({ pipeline_id: "trial", variables: {} }) } });
  await settled();
  expect([row("Pipeline"), create()]).toEqual([["[<workflow> trial 3n <chevron-down>]"], "SaveCtrl ↵ on"]);
  await close();
  await reopen({ openIntent: { kind: "run" } });
  expect([row("Pipeline"), repo().value, prompt().value, row("Branch"), row("+ repo"), run()]).toEqual([
    ["[<workflow> fix 3n <chevron-down>]"],
    "/home/me/docs",
    "",
    ["[<laptop> trunk <chevron-down>]", "[<laptop> No upstream branch]"],
    ["(no row)"],
    "off",
  ]);

  // Emptied, the fields are cleared, not left as they were.
  await close();
  await reopen({ openIntent: { kind: "edit-trigger", trigger: trigger({ harness: undefined }) } });
  await settled();
  await choose("guard-command-input", " ");
  await press("overlap-allow-checkbox");
  await choose("sandbox-select", "__inherit__");
  await press("auto-name-checkbox");
  await pickPipeline("fix");
  say("");
  expect(create()).toEqual("SaveCtrl ↵ off: This pipeline requires a prompt. Add a guard command, an input template, or mark the pipeline prompt-not-required.");
  say("Fix");
  await tick(`Use ${API} as a secondary repository`);
  fireEvent.click(button("Remove secondary repository"));
  await settled();
  expect([row("Also"), row("+ repo")]).toEqual([["{Use /home/me/api as a secondary repository} ~ /api"], ["(no row)"]]);
  await press("save-trigger-button");
  expect(asked(/PATCH/).at(-1)).toEqual([
    "PATCH /triggers/t1",
    {
      "name": "Weekly sweep",
      "pipeline_id": "fix",
      "cron": "30 14 * * *",
      "input_template": "Fix",
      "guard_command": null,
      "target_repo": "/home/me/shop",
      "project_id": "p1",
      "target_repos": null,
      "source_branch": "fix/x",
      "overlap_policy": "skip",
      "max_concurrent": null,
      "sandbox": null,
      "harness": null,
      "agent_choice": null,
      "skills": [{ id: "s1", name: "tdd" }],
      "auto_name": true,
      "variables": {},
    },
  ]);
});

it("a Trigger on a URL: the repository is cloned first, and nothing is launched; a local branch is warned about there only", async () => {
  start({ recent: [SHOP], pipelines: [NIGHTLY] });
  daemon.state.repos[SHOP] = { branches: [local("main", { upstream: "origin/main", behind: 2, ahead: 0 })] };
  daemon.on("GET /repos/clone-target", { path: CLONE, cloned: false });
  await open({ openIntent: { kind: "new-trigger" }, repoExplorerStartPath: "/home/me/code" });
  const warned = () => screen.queryByTestId("source-branch-trigger-warning")?.textContent ?? row("Branch");
  expect([warned(), row("Branch", true)]).toEqual([
    ["[<laptop> main <chevron-down>]", "[<refresh-cw> 2↓]", "<triangle-alert>"],
    ["[<laptop> main <chevron-down>]", "[<refresh-cw> 2↓]‹2↓ vs origin/main›", "<triangle-alert>‹Local branch — each fire cuts from its local state, which the pre-fire fetch does not move. Prefer origin/main.›"],
  ]);
  await press("mode-run");
  expect(row("Branch")).toEqual(["[<laptop> main <chevron-down>]", "[<refresh-cw> 2↓]"]);
  await press("mode-trigger");
  await choose("trigger-name-input", "Nightly");
  // The guard is tried in a repository: not before there is one.
  await choose("guard-command-input", "true");
  await typeRepo("/home/me/nowhere");
  expect([row("Guard", true), create()]).toEqual([["{Guard command: true} [off <flask-conical>Test]‹Choose a repository first›"], "CreateCtrl ↵ off"]);
  await typeRepo(TOOL);
  const action = () => screen.getByTestId("clone-launch-button").textContent;
  expect([action(), row("Pipeline"), row("Vars"), row("Provisioning")]).toEqual(["Clone", ["[off <workflow> After the clone <chevron-down>]"], ["(no row)"], ["(no row)"]]);
  daemon.on("POST /repos/clones", cloneJob("done"));
  daemon.state.repos[CLONE] = { branches: [remote("origin/main")] };
  await press("clone-launch-button");
  await settled();
  expect([repo().value, row("Branch"), row("Pipeline"), create(), asked(/POST .triggers/)]).toEqual([
    "/home/me/pdo/repos/tool",
    ["[<cloud> origin/main <chevron-down>]", "[<cloud> Remote ref — as of the last fetch]"],
    ["[<workflow> nightly 3n <chevron-down>]"],
    "CreateCtrl ↵ on",
    [],
  ]);
  daemon.on("GET /repos/clone-target", { path: CLONE, cloned: true });
  await typeRepo(TOOL);
  expect(action()).toBe("Use the clone");

  // The folder explorer opens where the host says.
  daemon.on("GET /fs/browse", { path: "/home/me/code", parent: "/home/me", entries: [] });
  fireEvent.click(button("Browse folders"));
  await settled();
  expect(daemon.asked(/GET .(fs|repos.browse|browse)/)).toEqual(["GET /fs/browse?path=/home/me/code"]);
});

it("after a Trigger edited, the form makes a new one, with nothing left of it; its guard goes without its spaces", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API])], recent: [SHOP], pipelines: [pipeline("fix"), NIGHTLY] });
  daemon.on("POST /triggers", { id: "t2", name: "New" });
  const { close, reopen } = await open({ openIntent: { kind: "edit-trigger", trigger: trigger({ sandbox: "minimal" }) } });
  const sandbox = () => (screen.getByTestId("sandbox-select") as HTMLSelectElement).value;
  const kept = [sandbox()];
  daemon.on("POST /triggers/guard/test", new Status(500, { error: "no shell here" }));
  await press("guard-test-button");
  const failed = row("Guard").at(-1);
  await close();
  await reopen({ openIntent: { kind: "edit-trigger", trigger: trigger({ sandbox: null }) } } as never);
  kept.push(sandbox());
  expect([failed, row("Guard"), kept]).toEqual(["no shell here", ["{Guard command: test -s inbox} [<flask-conical>Test]"], ["minimal", ""]]);
  await close();
  await reopen({ openIntent: { kind: "run" } });
  await press("mode-trigger");
  await choose("trigger-name-input", "New");
  await pickPipeline("fix");
  await choose("guard-command-input", "  ./check.sh ");
  await press("create-trigger-button");
  expect(asked(/(POST|PATCH) .triggers/).filter((line) => !String(line).includes("guard/test"))).toEqual([
    [
      "POST /triggers",
      {
        "name": "New",
        "pipeline_id": "fix",
        "cron": "0 9 * * *",
        "guard_command": "./check.sh",
        "target_repo": "/home/me/shop",
        "project_id": "p1",
        "source_branch": "main",
        "overlap_policy": "skip",
        "sandbox": null,
        "harness": null,
        "agent_choice": null,
        "auto_name": true,
        "variables": {},
      },
    ],
  ]);
});

it("a Trigger kept without any skill is saved without any", async () => {
  start({ projects: [project("p1", "Shop", [SHOP, API]), project("p2", "Docs", [DOCS])], pipelines: [NIGHTLY] });
  daemon.on("PATCH /triggers/t1", { id: "t1", name: "Weekly sweep" });
  await open({ openIntent: { kind: "edit-trigger", trigger: trigger({ skills: undefined }) } });
  await settled();
  await press("save-trigger-button");
  expect((asked(/PATCH/).at(-1) as [string, { skills: unknown }])[1].skills).toEqual([]);
});

it("a Trigger closed unsaved leaves nothing in the next Run, not even its repository; saved while its branches are read, it keeps its own", async () => {
  start({ pipelines: [NIGHTLY] });
  daemon.on("PATCH /triggers/t1", { id: "t1", name: "Weekly sweep" });
  const slow = later({ branches: [local("main"), local("fix/x")], last_fetch_at: null, fetch_error: null });
  const edit = { openIntent: { kind: "edit-trigger" as const, trigger: trigger({ project_id: undefined }) } };
  const { close, reopen } = await open(edit);
  const opened = repo().value;
  await close();
  await reopen({ openIntent: { kind: "run" } });
  const next = [repo().value, prompt().value];
  await close();
  daemon.on("GET /repos/branches", slow.answer);
  daemon.on("POST /repos/fetch", slow.answer);
  await reopen(edit);
  await press("save-trigger-button");
  slow.release();
  await settled();
  expect([opened, next, asked(/PATCH/).map((line) => (line as [string, { source_branch: unknown }])[1].source_branch)]).toEqual(["/home/me/shop", ["", ""], ["fix/x"]]);
});
